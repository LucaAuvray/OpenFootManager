//! The thread that owns the simulation, for the window or for a host without one; or that speaks for him to the one of
//! another machine. Whoever asks never holds the world.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use ofm_content::{Pack, Plugins, assemble, installed};
use ofm_sim::Simulation;
use ofm_view::matches::person_name;
use ofm_view::view::View;
use ofm_world::{GenParams, WorldSize, load, save};

use crate::game::{Game, clean_name, same};
use crate::guest::{Guest, Heard};
use crate::host::{self, Door, Event, Line};
use crate::places::{LINK, Link, Place, Places};
use crate::wire::{Invite, Key, Welcome};
use crate::{Answer, Ask, Head, Said, bad, good};

/// The folder of the contents, beside the games.
pub const CONTENTS: &str = "contenus";
/// Mistakes of a content told at once.
const MISTAKES: usize = 8;
/// A shared game is written once nobody has asked for anything for this long.
const QUIET: Duration = Duration::from_secs(10);
/// Listened on unless told otherwise.
pub const PORT: u16 = 7707;
/// Players of a game.
const SEATS: usize = 32;

/// What the window asks for. Each order gets one answer that says `done`.
pub enum Order {
    New {
        size: WorldSize,
        seed: u64,
        file: PathBuf,
        /// In the order they are laid over the game.
        contents: Vec<Pack>,
    },
    /// A game of this machine, or the link to one of another.
    Load(PathBuf),
    /// Opens a game for others only.
    Host(PathBuf, Sharing),
    /// Joins a game under this name; the link to it is kept in the file.
    Join {
        invite: Invite,
        name: String,
        file: PathBuf,
    },
    Ask(Ask),
    /// Lets others in; the name counts for whoever has none yet.
    Share(String, Sharing),
    /// The others are out, and the invitation is void.
    Unshare,
    /// Nobody waits for the player of this name any more, until he comes back.
    Excuse(String),
    /// Whoever is invited may take the place of the player of this name, who has lost his key.
    Free(String),
    Save,
    /// Back to the start.
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sharing {
    /// That of the last time, or `PORT`, when it is not given.
    pub port: Option<u16>,
    /// How long the others wait for someone before his assistant leads.
    pub patience: Duration,
}

impl Default for Sharing {
    fn default() -> Sharing {
        Sharing {
            port: None,
            patience: Duration::from_secs(24 * 3600),
        }
    }
}

enum Mail {
    Order(Order),
    /// By the door of this number.
    Door(u64, Event),
    Heard(u64, Heard),
    Close,
}

/// The window's end of the thread.
pub struct Desk {
    mail: Sender<Mail>,
    pub answers: Receiver<Answer>,
    thread: Option<JoinHandle<()>>,
}

impl Desk {
    /// `data` holds the rules; `wake` is called each time an answer is ready.
    pub fn open(data: PathBuf, wake: impl Fn() + Send + 'static) -> Desk {
        let (mail, inbox) = channel();
        let (outbox, answers) = channel();
        let own = mail.clone();
        let thread = thread::Builder::new()
            .name("simulation".into())
            .spawn(move || {
                let mut clerk = Clerk {
                    data,
                    mail: own,
                    inbox,
                    outbox,
                    wake: Box::new(wake),
                    table: Table::None,
                };
                clerk.work();
            })
            .expect("the system can start a thread");
        Desk {
            mail,
            answers,
            thread: Some(thread),
        }
    }

    /// False once the simulation has stopped for good.
    pub fn send(&self, order: Order) -> bool {
        self.mail.send(Mail::Order(order)).is_ok()
    }

    /// Finishes what is under way and saves.
    pub fn close(&mut self) {
        let _ = self.mail.send(Mail::Close); // it may have stopped already
        if let Some(thread) = self.thread.take() {
            let _ = thread.join(); // a panic has already been reported
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.close();
    }
}

struct Clerk {
    data: PathBuf,
    mail: Sender<Mail>,
    inbox: Receiver<Mail>,
    outbox: Sender<Answer>,
    wake: Box<dyn Fn() + Send>,
    table: Table,
}

/// Where the game is.
enum Table {
    None,
    Here(Box<Here>),
    There(There),
}

struct Here {
    game: Game,
    file: PathBuf,
    /// The first seat is the one of this machine.
    own: bool,
    /// One per seat.
    chairs: Vec<Chair>,
    share: Option<Share>,
}

/// How to reach the player of a seat, and what he has been shown.
#[derive(Default)]
struct Chair {
    key: Option<Key>,
    line: Option<Arc<Line>>,
    head: Option<Head>,
    view: Option<View>,
}

struct Share {
    key: Key,
    port: u16,
    patience: Duration,
    address: String,
    door: Option<(u64, Door)>,
}

struct There {
    guest: Guest,
    file: PathBuf,
    link: Link,
    /// Not let in yet.
    joining: bool,
    /// Asked for, without an answer yet; to join is the first thing he asks for.
    asked: usize,
}

impl Clerk {
    fn work(&mut self) {
        loop {
            self.wait_no_more();
            let playing = matches!(&self.table, Table::Here(h) if h.game.ready());
            let mail = if playing {
                match self.inbox.try_recv() {
                    Ok(mail) => Some(mail),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => break,
                }
            } else {
                match self.inbox.recv_timeout(QUIET) {
                    Ok(mail) => Some(mail),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            };
            match mail {
                Some(Mail::Close) => break,
                Some(Mail::Order(order)) => self.carry_out(order),
                Some(Mail::Door(door, event)) => self.come_in(door, event),
                Some(Mail::Heard(id, heard)) => self.hear(id, heard),
                None if playing => self.day(),
                None => self.rest(),
            }
        }
        for said in self.leave().err().unwrap_or_default() {
            eprintln!("{}", said.text);
        }
    }

    fn send(&self, answer: Answer) {
        let _ = self.outbox.send(answer); // the window is gone: the loop ends next
        (self.wake)();
    }

    /// Without a game to show.
    fn blank(&self, said: Vec<Said>) {
        self.send(Answer {
            said,
            done: true,
            closed: matches!(self.table, Table::None),
            ..Answer::default()
        });
    }

    /// Tells everyone what has changed for him; `told` is for the seat it goes with, and `done` for the first of them.
    fn show(&mut self, mut told: Vec<(usize, Vec<Said>)>, done: Option<usize>) {
        let Table::Here(here) = &mut self.table else {
            return;
        };
        let invite = here.invite();
        for seat in 0..here.chairs.len() {
            let own = here.own && seat == 0;
            let chair = &here.chairs[seat];
            if !own && chair.line.is_none() {
                continue;
            }
            let mut head = here.game.head(seat);
            if own {
                (head.own, head.invite) = (true, invite.clone());
            }
            let view = here.game.look(seat);
            let chair = &mut here.chairs[seat];
            let mut answer = Answer {
                done: done == Some(seat),
                ..Answer::default()
            };
            if chair.head.as_ref() != Some(&head) {
                chair.head = Some(head.clone());
                answer.head = Some(head);
            }
            if chair.view.as_ref() != Some(&view) {
                chair.view = Some(view.clone());
                answer.view = Some(Box::new(view));
            }
            for (_, said) in told.iter_mut().filter(|(s, _)| *s == seat) {
                answer.said.append(said);
            }
            if answer == Answer::default() {
                continue;
            }
            match &chair.line {
                Some(line) if !own => line.post(answer),
                _ => {
                    let _ = self.outbox.send(answer); // the window is gone: the loop ends next
                    (self.wake)();
                }
            }
        }
    }

    /// Something for whoever looks after the machine, with or without a window.
    fn tell(&mut self, said: Vec<Said>) {
        if said.is_empty() {
            return;
        }
        self.send(Answer {
            said,
            ..Answer::default()
        });
    }

    fn carry_out(&mut self, order: Order) {
        let stays = matches!(
            order,
            Order::Ask(_)
                | Order::Share(..)
                | Order::Unshare
                | Order::Excuse(_)
                | Order::Free(_)
                | Order::Save
        );
        if !stays && let Err(said) = self.leave() {
            return self.reply(said); // it would be lost
        }
        let said = match order {
            Order::New {
                size,
                seed,
                file,
                contents,
            } => self.create(size, seed, file, &contents),
            Order::Load(file) if file.extension().is_some_and(|e| e == LINK) => {
                match Link::read(&file) {
                    Ok(link) => return self.call(link, file),
                    Err(e) => vec![bad(e)],
                }
            }
            Order::Load(file) => self.load(file, None),
            Order::Host(file, sharing) => self.load(file, Some(sharing)),
            Order::Join { invite, name, file } => match clean_name(&name) {
                Some(name) => return self.call(Link::new(invite, name), file),
                None => vec![bad("Donnez votre nom")],
            },
            Order::Leave => Vec::new(),
            order => match &mut self.table {
                Table::None => Vec::new(),
                Table::There(there) => {
                    let Order::Ask(ask) = order else {
                        return self.blank(Vec::new()); // the rest is for the host
                    };
                    if there.guest.ask(ask) {
                        there.asked += 1;
                        return;
                    }
                    vec![bad("L'hôte ne répond pas : nouvel essai en cours")]
                }
                Table::Here(here) => {
                    let said = match order {
                        Order::Ask(ask) if here.own => here.game.obey(0, ask),
                        Order::Share(name, sharing) => here.share(&name, sharing, &self.mail),
                        Order::Unshare => here.unshare(),
                        Order::Excuse(name) => here.excuse(&name),
                        Order::Free(name) => here.free(&name),
                        Order::Save => here.save(),
                        _ => Vec::new(),
                    };
                    if !here.own {
                        self.show(Vec::new(), None);
                    }
                    said
                }
            },
        };
        self.reply(said);
    }

    /// To whoever sits here.
    fn reply(&mut self, said: Vec<Said>) {
        match &self.table {
            Table::Here(here) if here.own => self.show(vec![(0, said)], Some(0)),
            _ => self.blank(said),
        }
    }

    fn create(&mut self, size: WorldSize, seed: u64, file: PathBuf, packs: &[Pack]) -> Vec<Said> {
        let setup = match assemble(&self.data, packs) {
            Ok(setup) => setup,
            Err(problems) => {
                let told = problems.iter().take(MISTAKES);
                return told.map(|p| bad(p.to_string())).collect();
            }
        };
        match setup.new_game(&GenParams::preset(size), seed) {
            Ok(sim) => {
                let mut here = Here::new(sim, file, true);
                here.sit("", None);
                here.game.seats[0].here = true;
                let said = here.save();
                self.table = Table::Here(Box::new(here));
                said
            }
            Err(e) => vec![bad(e.to_string())],
        }
    }

    /// Opens a game of this machine: for the one who sits at it, or for others only.
    fn load(&mut self, file: PathBuf, sharing: Option<Sharing>) -> Vec<Said> {
        let read = |file: &Path| {
            let places = Places::read(file)?;
            let world = load(file).map_err(|e| format!("{} : {e}", file.display()))?;
            Ok::<_, String>((places, world))
        };
        let (places, world) = match read(&file) {
            Ok(read) => read,
            Err(e) => return vec![bad(e)],
        };
        let mut said = Vec::new();
        let own = sharing.is_none();
        let first = world
            .managers
            .first()
            .map(|m| person_name(&world, m.person));
        let mut here = Here::new(Simulation::new(world), file, own);
        let last = places.as_ref().map(|p| p.port);
        let key = places.as_ref().map(|p| p.key);
        for place in places.map_or(Vec::new(), |p| p.managers) {
            here.sit(&place.name, place.key);
            let seat = here.game.seats.last_mut().expect("just seated");
            (seat.going, seat.away) = (place.going, place.away);
        }
        if here.chairs.is_empty() && (own || first.is_some()) {
            here.sit(first.unwrap_or_default().trim(), None);
        }
        if own {
            let seat = &mut here.game.seats[0];
            (seat.here, seat.going) = (true, false);
            here.game.back(0);
        }
        if let Some(sharing) = sharing.or(last.map(|_| Sharing::default())) {
            let port = sharing.port.or(last).unwrap_or(PORT);
            said.extend(here.listen(key, port, sharing.patience, &self.mail));
            let saved = last.zip(key).filter(|_| here.invite().is_none());
            if saved.is_some_and(|(port, key)| host::hosted(port, key)) {
                // one would write over the other
                let text = "Cette partie est déjà ouverte sur cette machine : rejoignez-la avec son invitation";
                return vec![bad(text)];
            }
            // a window shows it otherwise
            let invite = here.invite().filter(|_| !own);
            said.extend(invite.map(|i| good(format!("Invitation : {i}"))));
        }
        self.table = Table::Here(Box::new(here));
        said
    }

    /// Saves the game and closes it; it stays open when it cannot be saved.
    fn leave(&mut self) -> Result<(), Vec<Said>> {
        if let Table::Here(here) = &mut self.table
            && here.game.dirty
        {
            let failed: Vec<Said> = here.save().into_iter().filter(|s| !s.good).collect();
            if !failed.is_empty() {
                return Err(failed);
            }
        }
        self.table = Table::None;
        Ok(())
    }

    fn call(&mut self, link: Link, file: PathBuf) {
        let mail = self.mail.clone();
        let tell = move |id, heard| {
            let _ = mail.send(Mail::Heard(id, heard)); // the desk is closed
        };
        match Guest::call(link.clone(), tell) {
            Ok(guest) => {
                self.table = Table::There(There {
                    guest,
                    file,
                    link,
                    joining: true,
                    asked: 1,
                });
            }
            Err(e) => self.blank(vec![bad(e.to_string())]),
        }
    }

    /// Something from the host of the game he plays in.
    fn hear(&mut self, id: u64, heard: Heard) {
        let Table::There(there) = &mut self.table else {
            return;
        };
        if there.guest.id != id {
            return; // he has left it
        }
        match heard {
            Heard::In(seat) => {
                if there.link.seat != Some(seat) || !there.file.exists() {
                    there.link.seat = Some(seat);
                    if let Err(e) = there.link.write(&there.file) {
                        let text = format!("{} : {e}", there.file.display());
                        return self.tell(vec![bad(text)]);
                    }
                }
                if !there.joining {
                    self.tell(vec![good("Connexion rétablie")]);
                }
            }
            Heard::Answer(mut answer) => {
                if answer.closed {
                    return self.dismissed(answer.said);
                }
                answer.done |= std::mem::take(&mut there.joining);
                if answer.done {
                    there.asked = there.asked.saturating_sub(1);
                }
                self.send(*answer);
            }
            Heard::No(why) => self.dismissed(vec![bad(why)]),
            Heard::Lost(why) if there.joining => {
                self.dismissed(vec![bad(format!("L'hôte ne répond pas : {why}"))]);
            }
            Heard::Lost(_) => {
                // what he had asked for is lost with it
                for _ in 0..std::mem::take(&mut there.asked) {
                    self.blank(Vec::new());
                }
                self.tell(vec![bad("L'hôte ne répond plus : nouvel essai en cours")]);
            }
        }
    }

    /// The game of the host is closed to him.
    fn dismissed(&mut self, said: Vec<Said>) {
        let Table::There(there) = std::mem::replace(&mut self.table, Table::None) else {
            return;
        };
        self.send(Answer {
            said,
            closed: true,
            ..Answer::default()
        });
        for _ in 0..there.asked {
            self.blank(Vec::new()); // each thing asked for gets its answer
        }
    }

    /// Someone at the door, or on a line.
    fn come_in(&mut self, door: u64, event: Event) {
        let Table::Here(here) = &mut self.table else {
            return refuse(event);
        };
        let current = (here.share.as_ref()).and_then(|s| Some(s.door.as_ref()?.0));
        if current != Some(door) {
            return refuse(event);
        }
        let of = |here: &Here, id| {
            let on = |c: &Chair| c.line.as_ref().is_some_and(|l| l.id == id);
            here.chairs.iter().position(on)
        };
        match event {
            Event::Hello(hello, line) => {
                let (seat, key) = match here.welcome(&hello.name, hello.seat) {
                    Ok(found) => found,
                    Err(why) => {
                        line.welcome(Welcome::No(why));
                        return line.close();
                    }
                };
                let chair = &mut here.chairs[seat];
                if let Some(old) = chair.line.replace(line.clone()) {
                    dismiss(&old, "Vous jouez depuis une autre fenêtre");
                }
                (chair.head, chair.view) = (None, None);
                here.game.seats[seat].here = true;
                let text = format!("{} est là", here.game.seats[seat].name);
                // without his key on the disk he could not come back
                let mut said = here.write_places();
                line.welcome(Welcome::In(key));
                said.push(good(text));
                self.show(Vec::new(), None);
                self.tell(said);
            }
            Event::Ask(id, ask) => {
                if let Some(seat) = of(here, id) {
                    let said = here.game.obey(seat, ask);
                    self.show(vec![(seat, said)], Some(seat));
                }
            }
            Event::Gone(id) => {
                if let Some(seat) = of(here, id) {
                    here.chairs[seat].line = None;
                    let seat = &mut here.game.seats[seat];
                    seat.here = false;
                    let text = format!("{} est parti", seat.name);
                    self.show(Vec::new(), None);
                    self.tell(vec![good(text)]);
                }
            }
        }
    }

    fn day(&mut self) {
        let Table::Here(here) = &mut self.table else {
            return;
        };
        let mut told = here.game.day();
        if here.game.sim.world().meta.today.ymd().2 == 1 {
            // told only when it fails
            let failed = here.save().into_iter().filter(|s| !s.good).collect();
            if here.own {
                told.push((0, failed));
            } else {
                self.tell(failed);
            }
        }
        self.show(told, None);
    }

    /// Nobody has asked for anything for a while.
    fn rest(&mut self) {
        if let Table::Here(here) = &mut self.table
            && here.share.is_some()
            && here.game.dirty
        {
            let failed = here.save().into_iter().filter(|s| !s.good).collect();
            self.tell(failed);
        }
    }

    /// The assistants of those who do not come take over.
    fn wait_no_more(&mut self) {
        let Table::Here(here) = &mut self.table else {
            return;
        };
        let Some(share) = &here.share else {
            return;
        };
        let late = here.game.excuse_late(share.patience);
        if late.is_empty() {
            return;
        }
        let name = |i: usize| &here.game.seats[i].name;
        let said = late.into_iter().map(|i| {
            let text = format!("La partie n'attend plus {} : son adjoint dirige", name(i));
            good(text)
        });
        let said = said.collect();
        self.show(Vec::new(), None);
        self.tell(said);
    }
}

fn refuse(event: Event) {
    match event {
        Event::Hello(_, line) => {
            line.welcome(Welcome::No("La partie est fermée".into()));
            line.close();
        }
        Event::Ask(..) | Event::Gone(_) => {}
    }
}

/// He is not to come back by himself.
fn dismiss(line: &Line, why: &str) {
    line.post(Answer {
        said: vec![bad(why)],
        closed: true,
        ..Answer::default()
    });
    line.close();
}

impl Here {
    fn new(sim: Simulation, file: PathBuf, own: bool) -> Here {
        let scripts = file.parent().map(|folder| scripts(&folder.join(CONTENTS)));
        Here {
            game: Game::new(sim, scripts.unwrap_or_else(|| Plugins::load(&[]))),
            file,
            own,
            chairs: Vec::new(),
            share: None,
        }
    }

    fn sit(&mut self, name: &str, key: Option<Key>) -> usize {
        self.chairs.push(Chair {
            key,
            ..Chair::default()
        });
        self.game.sit(name)
    }

    /// The seat of whoever knocks, and its key.
    fn welcome(&mut self, name: &str, key: Option<Key>) -> Result<(usize, Key), String> {
        let named = clean_name(name).ok_or("Donnez votre nom")?;
        let by_key = |c: &Chair| c.key.is_some() && c.key == key;
        let by_name = || self.game.seats.iter().position(|s| same(&s.name, &named));
        let seat = match self.chairs.iter().position(by_key) {
            Some(seat) => Some(seat),
            None => by_name(),
        };
        if self.own && seat == Some(0) {
            return Err(format!("{named} joue sur la machine de l'hôte"));
        }
        if let Some(seat) = seat
            && let Some(own) = self.chairs[seat].key
        {
            return if key == Some(own) {
                Ok((seat, own))
            } else {
                Err(format!("{named} joue déjà dans cette partie"))
            };
        }
        if seat.is_none() && self.chairs.len() >= SEATS {
            return Err("La partie est complète".into());
        }
        let new = Key::random().map_err(|e| e.to_string())?;
        let seat = seat.unwrap_or_else(|| self.sit(&named, None));
        self.chairs[seat].key = Some(new);
        Ok((seat, new))
    }

    fn invite(&self) -> Option<Invite> {
        let share = self.share.as_ref()?;
        let (_, door) = share.door.as_ref()?;
        Some(Invite {
            address: format!("{}:{}", share.address, door.port),
            key: share.key,
        })
    }

    fn share(&mut self, name: &str, sharing: Sharing, mail: &Sender<Mail>) -> Vec<Said> {
        let last = self.share.as_ref().map(|s| (s.key, s.port));
        if self.invite().is_some() {
            return Vec::new();
        }
        if self.own && self.game.seats[0].name.is_empty() {
            match clean_name(name) {
                Some(name) => self.game.seats[0].name = name,
                None => return vec![bad("Prenez d'abord un club")],
            }
        }
        let (key, port) = last.unzip();
        let first = sharing.port.or(port).unwrap_or(PORT);
        let said = self.listen(key, first, sharing.patience, mail);
        if self.invite().is_some() || sharing.port.or(port).is_some() {
            return said;
        }
        // nobody was invited by this port yet: another will do
        let key = self.share.as_ref().map(|s| s.key);
        self.listen(key, 0, sharing.patience, mail)
    }

    /// Opens the door. A key that already went out in invitations stays.
    fn listen(
        &mut self,
        key: Option<Key>,
        port: u16,
        patience: Duration,
        mail: &Sender<Mail>,
    ) -> Vec<Said> {
        let key = match key.map_or_else(Key::random, Ok) {
            Ok(key) => key,
            Err(e) => return vec![bad(e.to_string())],
        };
        let (id, mail) = (host::fresh(), mail.clone());
        let tell = move |event| {
            let _ = mail.send(Mail::Door(id, event)); // the desk is closed
        };
        let door = Door::open(port, key, Arc::new(tell));
        let mut said = Vec::new();
        let port = match &door {
            Ok(door) => door.port,
            Err(e) => {
                let text = format!("Les autres ne peuvent pas venir : port {port}, {e}");
                said.push(bad(text));
                port
            }
        };
        self.share = Some(Share {
            key,
            port,
            patience,
            address: host::address().unwrap_or("127.0.0.1".into()),
            door: door.ok().map(|door| (id, door)),
        });
        if self.invite().is_some() {
            said.extend(self.write_places());
        }
        said
    }

    fn unshare(&mut self) -> Vec<Said> {
        self.share = None;
        let keep = usize::from(self.own);
        for chair in self.chairs.drain(keep..) {
            if let Some(line) = chair.line {
                dismiss(&line, "L'hôte ne partage plus la partie");
            }
        }
        self.game.seats.truncate(keep);
        match Places::remove(&self.file) {
            Ok(()) => vec![good("La partie n'est plus partagée")],
            Err(e) => vec![bad(e.to_string())],
        }
    }

    /// Another player than the one of this machine.
    fn other(&self, name: &str) -> Option<usize> {
        let mut seats = self.game.seats.iter();
        (seats.position(|s| same(&s.name, name))).filter(|&i| i > 0 || !self.own)
    }

    fn excuse(&mut self, name: &str) -> Vec<Said> {
        if let Some(seat) = self.other(name) {
            self.game.excuse(seat);
        }
        Vec::new()
    }

    fn free(&mut self, name: &str) -> Vec<Said> {
        let Some(seat) = self.other(name) else {
            return Vec::new();
        };
        self.game.excuse(seat);
        self.game.seats[seat].here = false;
        let chair = &mut self.chairs[seat];
        chair.key = None;
        if let Some(line) = chair.line.take() {
            dismiss(&line, "L'hôte a libéré votre place");
        }
        let mut said = self.write_places();
        said.push(good(format!("{name} peut revenir avec l'invitation")));
        said
    }

    fn save(&mut self) -> Vec<Said> {
        if let Some(folder) = self.file.parent()
            && let Err(e) = std::fs::create_dir_all(folder)
        {
            return vec![bad(format!("{} : {e}", folder.display()))];
        }
        match save(self.game.sim.world(), &self.file) {
            Ok(()) => {
                self.game.dirty = false;
                let mut said = self.write_places();
                said.push(good("Partie enregistrée"));
                said
            }
            Err(e) => vec![bad(format!("Partie non enregistrée : {e}"))],
        }
    }

    /// Told only when it fails.
    fn write_places(&self) -> Vec<Said> {
        let Some(share) = &self.share else {
            return Vec::new();
        };
        let managers = self.game.seats.iter().zip(&self.chairs);
        let places = Places {
            key: share.key,
            port: share.port,
            managers: managers
                .map(|(seat, chair)| Place {
                    name: seat.name.clone(),
                    key: chair.key,
                    going: seat.going,
                    away: seat.away,
                })
                .collect(),
        };
        match places.write(&self.file) {
            Ok(()) => Vec::new(),
            Err(e) => vec![bad(format!("Managers non enregistrés : {e}"))],
        }
    }
}

impl Drop for Here {
    /// The others keep trying until it opens again.
    fn drop(&mut self) {
        self.chairs
            .iter()
            .filter_map(|c| c.line.as_ref())
            .for_each(|l| l.close());
    }
}

/// The scripts of the contents of a folder.
fn scripts(folder: &Path) -> Plugins {
    let packs = installed(folder).into_iter().filter_map(|f| f.pack.ok());
    Plugins::load(&packs.collect::<Vec<_>>())
}
