//! The thread that owns the simulation. The window sends it orders and gets back what to show: it
//! never holds the world.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};

use ofm_content::{Pack, Plugins, assemble, find};
use ofm_core::Date;
use ofm_rules::Call;
use ofm_sim::{Intent, Refusal, Simulation, next_fixture, stops};
use ofm_view::life::{own_club, reaction_lines};
use ofm_view::market::club_name;
use ofm_view::news::{news_text, news_tone};
use ofm_view::view::{Screen, Tone, View};
use ofm_view::{day_cell, menu, openings, team_name};
use ofm_world::{ClubId, FixtureId, GenParams, WorldSize, load, save};

/// Days that go by at once without a club.
const IDLE: i32 = 7;
/// News told at once when the days stop: the others are in the feed.
const TOLD: usize = 3;
/// Mistakes of a content told at once.
const MISTAKES: usize = 8;

/// What the window asks for. Each order gets one last answer, `Answer::done`.
pub enum Order {
    New {
        size: WorldSize,
        seed: u64,
        file: PathBuf,
        /// In the order they are laid over the game.
        contents: Vec<Pack>,
    },
    Load(PathBuf),
    Look(Screen),
    Send(Box<Intent>),
    /// Takes a club; the name counts the first time.
    Take(ClubId, String),
    /// Until something happens to him.
    Continue,
    /// Stops at the end of the day.
    Halt,
    Save,
}

/// What stays on screen whatever is looked at.
#[derive(Clone, Debug, Default)]
pub struct Head {
    pub date: String,
    pub club: String,
    pub colors: Option<[[u8; 3]; 2]>,
    pub menu: Vec<(&'static str, Screen)>,
    /// The screens of the contents.
    pub scripts: Vec<(String, Screen)>,
    /// His next match, and whether it is today.
    pub next: String,
    pub match_day: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub good: bool,
    pub text: String,
}

#[derive(Default)]
pub struct Answer {
    pub head: Option<Head>,
    pub view: Option<Box<View>>,
    pub said: Vec<Said>,
    /// The order is carried out.
    pub done: bool,
    /// No game is open: back to the start.
    pub closed: bool,
}

/// The window's end of the thread.
pub struct Desk {
    orders: Option<Sender<Order>>,
    pub answers: Receiver<Answer>,
    thread: Option<JoinHandle<()>>,
}

impl Desk {
    /// `wake` is called each time an answer is ready. The scripts are those of the folder `contents`.
    pub fn open(data: PathBuf, contents: PathBuf, wake: impl Fn() + Send + 'static) -> Desk {
        let (orders, inbox) = channel();
        let (outbox, answers) = channel();
        let thread = thread::Builder::new()
            .name("simulation".into())
            .spawn(move || {
                let mut clerk = Clerk {
                    data,
                    contents,
                    inbox,
                    outbox,
                    wake: Box::new(wake),
                    game: None,
                };
                clerk.work();
            })
            .expect("the system can start a thread");
        Desk {
            orders: Some(orders),
            answers,
            thread: Some(thread),
        }
    }

    /// False once the simulation has stopped for good.
    pub fn send(&self, order: Order) -> bool {
        self.orders.as_ref().is_some_and(|o| o.send(order).is_ok())
    }

    /// Finishes the day under way and saves; whatever was still asked for is dropped.
    pub fn close(&mut self) {
        self.orders = None;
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

struct Game {
    sim: Simulation,
    file: PathBuf,
    manager: Option<usize>,
    screen: Screen,
    /// The match whose line-up he was shown last.
    announced: Option<FixtureId>,
    /// How far he has seen his match of today, in half-seconds.
    watched: u16,
    /// Changed since it was written.
    dirty: bool,
    plugins: Plugins,
}

struct Clerk {
    data: PathBuf,
    contents: PathBuf,
    inbox: Receiver<Order>,
    outbox: Sender<Answer>,
    wake: Box<dyn Fn() + Send>,
    game: Option<Game>,
}

fn good(text: impl Into<String>) -> Said {
    Said {
        good: true,
        text: text.into(),
    }
}

fn bad(text: impl Into<String>) -> Said {
    Said {
        good: false,
        text: text.into(),
    }
}

impl Clerk {
    fn work(&mut self) {
        while let Ok(order) = self.inbox.recv() {
            let said = self.carry_out(order);
            self.reply(said, true);
        }
        if let Some(game) = self.game.as_mut().filter(|g| g.dirty)
            && let Err(e) = save(game.sim.world(), &game.file)
        {
            eprintln!("partie non enregistrée : {e}");
        }
    }

    fn reply(&mut self, said: Vec<Said>, done: bool) {
        let answer = Answer {
            head: self.game.as_ref().map(Game::head),
            view: self.game.as_mut().map(|g| Box::new(g.look())),
            said,
            done,
            closed: self.game.is_none(),
        };
        let _ = self.outbox.send(answer); // the window is gone: the loop ends next
        (self.wake)();
    }

    fn carry_out(&mut self, order: Order) -> Vec<Said> {
        let contents = self.contents.clone();
        let open = |sim: Simulation, file: PathBuf| {
            let manager = (!sim.world().managers.is_empty()).then_some(0);
            let club = manager.and_then(|m| own_club(sim.world(), m));
            Game {
                screen: club.map_or(Screen::Clubs(None), |_| Screen::News(None)),
                sim,
                file,
                manager,
                announced: None,
                watched: 0,
                dirty: false,
                plugins: installed(&contents),
            }
        };
        match order {
            Order::New {
                size,
                seed,
                file,
                contents,
            } => {
                let setup = match assemble(&self.data, &contents) {
                    Ok(setup) => setup,
                    Err(problems) => {
                        let told = problems.iter().take(MISTAKES);
                        return told.map(|p| bad(p.to_string())).collect();
                    }
                };
                match setup.new_game(&GenParams::preset(size), seed) {
                    Ok(sim) => {
                        self.game = Some(open(sim, file));
                        self.save()
                    }
                    Err(e) => vec![bad(e.to_string())],
                }
            }
            Order::Load(file) => match load(&file) {
                Ok(world) => {
                    self.game = Some(open(Simulation::new(world), file));
                    Vec::new()
                }
                Err(e) => vec![bad(format!("{} : {e}", file.display()))],
            },
            Order::Save => self.save(),
            Order::Continue => self.go_on(),
            Order::Halt => Vec::new(), // nothing runs
            order => match &mut self.game {
                Some(game) => game.obey(order),
                None => Vec::new(),
            },
        }
    }

    fn save(&mut self) -> Vec<Said> {
        let Some(game) = &mut self.game else {
            return Vec::new();
        };
        if let Some(folder) = game.file.parent()
            && let Err(e) = std::fs::create_dir_all(folder)
        {
            return vec![bad(format!("{} : {e}", folder.display()))];
        }
        match save(game.sim.world(), &game.file) {
            Ok(()) => {
                game.dirty = false;
                vec![good("Partie enregistrée")]
            }
            Err(e) => vec![bad(format!("Partie non enregistrée : {e}"))],
        }
    }

    /// Lets days go by until something waits for him. Between two days, the screens he asks for are
    /// shown and he can stop.
    fn go_on(&mut self) -> Vec<Said> {
        loop {
            let Some(game) = &mut self.game else {
                return Vec::new();
            };
            if let Some(said) = game.kick_off() {
                return said;
            }
            let mut said = game.day();
            let today = game.sim.world().meta.today;
            if today.ymd().2 == 1 {
                // told only when it fails
                said.extend(self.save().into_iter().filter(|s| !s.good));
            }
            if !said.is_empty() {
                return said;
            }
            let mut halt = false;
            loop {
                match self.inbox.try_recv() {
                    Ok(Order::Halt) => {
                        halt = true;
                        self.reply(Vec::new(), true);
                    }
                    Ok(Order::Continue) => self.reply(Vec::new(), true), // it already runs
                    Ok(order) => {
                        let said = self.carry_out(order);
                        self.reply(said, true);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Vec::new(),
                }
            }
            if halt {
                return Vec::new();
            }
            self.reply(Vec::new(), false);
        }
    }
}

impl Game {
    fn club(&self) -> Option<ClubId> {
        self.manager.and_then(|m| own_club(self.sim.world(), m))
    }

    fn look(&mut self) -> View {
        let (sim, manager) = (&mut self.sim, self.manager);
        let mut view = self.plugins.view(sim, manager, &self.screen);
        self.plugins.comment(sim, manager, &mut view);
        view
    }

    /// His next match, and its day.
    fn next(&self) -> Option<(FixtureId, Date)> {
        let w = self.sim.world();
        let f = next_fixture(w, w.senior_team(self.club()?))?;
        Some((f, w.fixtures[f.index()].date))
    }

    fn fixture_text(&self, f: FixtureId) -> String {
        let w = self.sim.world();
        let f = &w.fixtures[f.index()];
        format!("{} – {}", team_name(w, f.home), team_name(w, f.away))
    }

    fn head(&self) -> Head {
        let w = self.sim.world();
        let club = self.club();
        let next = self.next();
        let match_day = next.is_some_and(|(_, day)| day == w.meta.today);
        Head {
            date: day_cell(w.meta.today).text,
            club: club.map_or("Sans club".into(), |c| club_name(w, c).to_owned()),
            colors: club.map(|c| w.clubs[c.index()].colors),
            menu: menu(w, self.manager),
            scripts: self.plugins.menu(),
            next: next.map_or(String::new(), |(f, day)| {
                format!("{}, {}", self.fixture_text(f), day_cell(day).text)
            }),
            match_day,
        }
    }

    fn obey(&mut self, order: Order) -> Vec<Said> {
        match order {
            Order::Look(screen) => {
                if let Screen::Live(clock) = screen {
                    self.watched = clock;
                }
                self.screen = screen;
                Vec::new()
            }
            Order::Send(intent) => {
                let sent = self.manager.ok_or(Refusal::NoClub);
                match sent.and_then(|m| self.sim.submit(m, *intent)) {
                    Ok(reaction) => {
                        self.dirty = true;
                        let lines = reaction_lines(self.sim.world(), *intent, reaction);
                        let told = lines.into_iter().map(capital);
                        // what he sees change does not need to be said
                        let quiet = matches!(
                            *intent,
                            Intent::Line(_)
                                | Intent::Train(_)
                                | Intent::Focus { .. }
                                | Intent::Decide { .. }
                        );
                        if quiet {
                            Vec::new()
                        } else {
                            told.map(good).collect()
                        }
                    }
                    Err(Refusal::NoClub) if self.club().is_some() => {
                        vec![bad(
                            "Vous prenez vos fonctions demain : continuez d'un jour",
                        )]
                    }
                    Err(refusal) => vec![bad(capital(refusal.to_string()))],
                }
            }
            Order::Take(club, name) => {
                let name = name.trim();
                let (first, last) = name.split_once(' ').unwrap_or(("", name));
                match self
                    .sim
                    .take_charge(club, (first, last.trim()), self.manager)
                {
                    Ok(manager) => {
                        self.manager = Some(manager);
                        self.dirty = true;
                        self.screen = Screen::News(None);
                        let club = club_name(self.sim.world(), club);
                        vec![good(format!("Vous dirigez {club} à partir de demain"))]
                    }
                    Err(refusal) => vec![bad(capital(refusal.to_string()))],
                }
            }
            _ => Vec::new(),
        }
    }

    /// On the day of a match, shows the line-up, then the match itself, before the day is played.
    fn kick_off(&mut self) -> Option<Vec<Said>> {
        let (f, day) = self.next()?;
        let w = self.sim.world();
        if day != w.meta.today || matches!(self.screen, Screen::Live(_)) {
            return None;
        }
        if let Some((_, last)) = w.decisions_of(f).last() {
            // it is under way: he had left the bench, or the game
            self.watched = self.watched.max(last.clock);
        } else if self.announced == Some(f) {
            let kick_off = Intent::Decide {
                clock: 0,
                call: Call::Assistant(true),
            };
            self.sim.submit(self.manager?, kick_off).ok()?;
            self.dirty = true;
            self.watched = 0;
        } else {
            self.announced = Some(f);
            self.screen = Screen::Tactics;
            return Some(vec![good(format!(
                "Jour de match : {}",
                self.fixture_text(f)
            ))]);
        }
        self.screen = Screen::Live(self.watched);
        Some(Vec::new())
    }

    /// The clubs that would have him, as long as he has none.
    fn openings(&self) -> Vec<ClubId> {
        let free = self.manager.filter(|_| self.club().is_none());
        free.map_or(Vec::new(), |m| openings(self.sim.world(), m))
    }

    /// Plays a day; says what should stop him.
    fn day(&mut self) -> Vec<Said> {
        let (had, coming) = (self.club(), self.next());
        let known = self.openings();
        self.sim.advance_day();
        self.dirty = true;
        let comments = self.plugins.stops(&mut self.sim, self.manager);
        let w = self.sim.world();
        if let Some(club) = had.filter(|_| self.club().is_none()) {
            self.screen = Screen::News(None);
            return vec![bad(format!(
                "Vous n'êtes plus l'entraîneur de {}",
                club_name(w, club)
            ))];
        }
        let played = coming.filter(|(f, _)| w.fixtures[f.index()].score.is_some());
        let told = self.club().map_or(Vec::new(), |club| stops(w, club));
        let mut said: Vec<Said> = (told.iter().take(TOLD))
            .map(|n| Said {
                good: news_tone(n) != Tone::Bad,
                text: news_text(w, n),
            })
            .collect();
        let comments = comments.into_iter().take(TOLD).map(|c| Said {
            good: c.tone != Tone::Bad,
            text: c.text,
        });
        said.extend(comments);
        if let Some((f, _)) = played {
            let score = w.fixtures[f.index()].score.as_ref();
            let score = score.map_or(String::new(), ofm_view::score_text);
            said.insert(0, good(format!("{} : {score}", self.fixture_text(f))));
            self.screen = Screen::Match(f);
        } else if !said.is_empty() {
            self.screen = Screen::News(None);
        } else if let Some(&club) = self.openings().iter().find(|c| !known.contains(c)) {
            self.screen = Screen::Club(club);
            said.push(good(format!(
                "{} cherche un entraîneur",
                club_name(w, club)
            )));
        } else if had.is_none() && w.meta.today.days().rem_euclid(IDLE) == 0 {
            said.push(good("Une semaine passe"));
        }
        said
    }
}

/// The scripts of the contents of a folder; of two with the same name, the first.
fn installed(folder: &Path) -> Plugins {
    let mut packs: Vec<Pack> = find(folder)
        .into_iter()
        .filter_map(|f| f.pack.ok())
        .collect();
    let mut known = BTreeSet::new();
    packs.retain(|p| known.insert(p.manifest.id.clone()));
    Plugins::load(&packs)
}

fn capital(text: String) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => text,
    }
}

/// Where the games of this computer's user are.
pub fn saves() -> PathBuf {
    let set = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        set("APPDATA").unwrap_or_default().join("OpenFootManager")
    } else {
        let home = || set("HOME").unwrap_or_default().join(".local/share");
        set("XDG_DATA_HOME")
            .unwrap_or_else(home)
            .join("openfootmanager")
    }
}

/// The rules shipped beside the program, or those of the folder it is started from.
pub fn data() -> PathBuf {
    let beside = std::env::current_exe().ok();
    let beside = beside.and_then(|p| Some(p.parent()?.join("data")));
    beside
        .filter(|p| p.join("defaults.toml").is_file())
        .unwrap_or("data".into())
}

#[cfg(test)]
mod tests {
    use ofm_rules::{RuleSet, Story};
    use ofm_sim::new_game;

    use super::*;

    /// Days never go by over something that should stop them, and stop for nothing else.
    #[test]
    fn days_stop_for_what_the_rules_say() {
        let data = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"));
        let rules = RuleSet::load_dir(&data).unwrap();
        let sim = new_game(&GenParams::preset(WorldSize::Demo), rules, 7).unwrap();
        let mut game = Game {
            sim,
            file: PathBuf::new(),
            manager: None,
            screen: Screen::Clubs(None),
            announced: None,
            watched: 0,
            dirty: false,
            plugins: Plugins::load(&[]),
        };
        let club = ClubId(3);
        let taken = game.obey(Order::Take(club, "Ada Lune".into()));
        assert!(taken[0].good, "{taken:?}");
        let (mut matches, mut others, mut quiet) = (0, 0, 0);
        for _ in 0..200 {
            let today = game.sim.world().meta.today;
            let said = game.day();
            if game.club().is_none() {
                assert!(!said[0].good && game.screen == Screen::News(None));
                break;
            }
            let w = game.sim.world();
            let expected = stops(w, club);
            let played = (w.fixtures_of_team(w.senior_team(club)).iter())
                .any(|f| w.fixtures[f.index()].date == today);
            assert_eq!(said.is_empty(), !played && expected.is_empty(), "{today}");
            assert!(
                !played || matches!(game.screen, Screen::Match(_)),
                "{today}"
            );
            matches += u32::from(played);
            others += u32::from(!expected.is_empty());
            quiet += u32::from(said.is_empty());
            assert!(expected.iter().all(|n| n.story != Story::Win));
        }
        assert!(
            matches > 8 && others > 0 && quiet > 60,
            "{matches} {others} {quiet}"
        );
    }

    /// A script may stop the days on news that would let them go by.
    #[test]
    fn days_stop_for_a_script_that_asks_for_it() {
        let data = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"));
        let script = "fn on_event(e) { #{ text: `Vu : ${e.kind}`, stop: true, tone: \"bad\" } }";
        let manifest = "format = 1\nid = \"vu\"\nname = \"Vu\"\nversion = \"1\"\napi = 1\n";
        let files = [("pack.toml", manifest), ("scripts/vu.rhai", script)];
        let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
        let pack = Pack::parse(&files.into()).unwrap();
        let sim = assemble(&data, &[]).unwrap();
        let sim = sim
            .new_game(&GenParams::preset(WorldSize::Demo), 7)
            .unwrap();
        let mut game = Game {
            sim,
            file: PathBuf::new(),
            manager: None,
            screen: Screen::Clubs(None),
            announced: None,
            watched: 0,
            dirty: false,
            plugins: Plugins::load(&[pack]),
        };
        let club = ClubId(3);
        assert!(game.obey(Order::Take(club, "Ada Lune".into()))[0].good);
        let mut alone = 0;
        for _ in 0..60 {
            let said = game.day();
            let by_script = said.iter().filter(|s| s.text.starts_with("Vu : ")).count();
            assert!(by_script <= TOLD, "{said:?}");
            if by_script > 0 && stops(game.sim.world(), club).is_empty() {
                assert!(!said.last().unwrap().good);
                alone += 1;
            }
        }
        assert!(alone > 0, "the days would have gone by");
    }

    /// Without a club, the days stop when one that would have him loses its coach.
    #[test]
    fn a_coach_without_a_club_hears_of_the_clubs_that_look_for_one() {
        let data = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"));
        let rules = RuleSet::load_dir(&data).unwrap();
        let sim = new_game(&GenParams::preset(WorldSize::Demo), rules, 7).unwrap();
        let mut game = Game {
            sim,
            file: PathBuf::new(),
            manager: None,
            screen: Screen::Clubs(None),
            announced: None,
            watched: 0,
            dirty: false,
            plugins: Plugins::load(&[]),
        };
        let first = ClubId(3);
        assert!(game.obey(Order::Take(first, "Ada Lune".into()))[0].good);
        game.day();
        game.obey(Order::Send(Box::new(Intent::Resign)));
        game.day();
        assert_eq!(game.club(), None);
        let mut told = 0;
        for _ in 0..300 {
            let before = openings(game.sim.world(), 0);
            let said = game.day();
            let after = openings(game.sim.world(), 0);
            assert!(!after.contains(&first), "the club he left");
            if let Some(new) = after.iter().find(|c| !before.contains(c)) {
                assert!(said[0].text.contains("cherche un entraîneur"), "{said:?}");
                assert_eq!(game.screen, Screen::Club(*new));
                told += 1;
            }
        }
        assert!(told > 2, "{told}");
        while openings(game.sim.world(), 0).is_empty() {
            game.day();
        }
        let club = openings(game.sim.world(), 0)[0];
        let taken = game.obey(Order::Take(club, "Ada Lune".into()));
        assert!(taken[0].good, "{taken:?}");
    }
}
