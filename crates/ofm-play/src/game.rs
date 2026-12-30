//! The seats around a world, and the days: they go by once everyone is done, and stop for whoever something happens to.

use std::time::{Duration, Instant};

use ofm_content::Plugins;
use ofm_core::Date;
use ofm_rules::Call;
use ofm_sim::{Intent, Refusal, Simulation, next_fixture, stops};
use ofm_view::life::{own_club, reaction_lines};
use ofm_view::market::club_name;
use ofm_view::matches::person_name;
use ofm_view::news::{news_text, news_tone};
use ofm_view::view::{Screen, Tone, View};
use ofm_view::{day_cell, menu, openings, takeable, team_name};
use ofm_world::{ClubId, FixtureId};

use crate::{Ask, Head, Other, Said, State, bad, good};

/// Days that go by at once when nobody has a club.
const IDLE: i32 = 7;
/// News told at once when the days stop: the others are in the feed.
const TOLD: usize = 3;

/// Someone who plays.
pub struct Seat {
    pub name: String,
    pub manager: Option<usize>,
    /// He is done: the days may go by until something happens to him.
    pub going: bool,
    /// His assistant leads: nobody waits for him.
    pub away: bool,
    /// His window is open.
    pub here: bool,
    /// When he last asked for something, or was last told that it is his turn.
    since: Instant,
    screen: Screen,
    /// The match whose line-up he was shown last.
    announced: Option<FixtureId>,
    /// How far he has seen his match of today, in half-seconds.
    watched: u16,
}

/// A world and those who play in it.
pub struct Game {
    pub sim: Simulation,
    pub seats: Vec<Seat>,
    /// Since when someone is done, and waits for the others.
    waited: Instant,
    plugins: Plugins,
    /// Changed since it was written.
    pub dirty: bool,
}

/// What a day may change for him.
struct Eve {
    club: Option<ClubId>,
    next: Option<(FixtureId, Date)>,
    openings: Vec<ClubId>,
}

impl Game {
    pub fn new(sim: Simulation, plugins: Plugins) -> Game {
        Game {
            sim,
            seats: Vec::new(),
            waited: Instant::now(),
            plugins,
            dirty: false,
        }
    }

    /// Someone sits down, as the manager of this name if there is one.
    pub fn sit(&mut self, name: &str) -> usize {
        let w = self.sim.world();
        let mut managers = w.managers.iter();
        let manager = managers.position(|m| same(&person_name(w, m.person), name));
        self.seats.push(Seat {
            name: name.to_owned(),
            manager,
            going: false,
            away: false,
            here: false,
            since: Instant::now(),
            screen: Screen::News(None),
            announced: None,
            watched: 0,
        });
        let seat = self.seats.len() - 1;
        if self.club(seat).is_none() {
            self.seats[seat].screen = Screen::Clubs(None);
        }
        seat
    }

    /// Everyone is done, or away: a day may go by. Somebody must be there to see it.
    pub fn ready(&self) -> bool {
        self.seats.iter().all(|s| s.going || s.away) && self.seats.iter().any(|s| !s.away)
    }

    fn club(&self, seat: usize) -> Option<ClubId> {
        let manager = self.seats[seat].manager?;
        own_club(self.sim.world(), manager)
    }

    pub fn look(&mut self, seat: usize) -> View {
        let Seat {
            manager, screen, ..
        } = &self.seats[seat];
        let mut view = self.plugins.view(&mut self.sim, *manager, screen);
        self.plugins.comment(&mut self.sim, *manager, &mut view);
        view
    }

    /// His next match, and its day.
    fn next(&self, seat: usize) -> Option<(FixtureId, Date)> {
        let w = self.sim.world();
        let f = next_fixture(w, w.senior_team(self.club(seat)?))?;
        Some((f, w.fixtures[f.index()].date))
    }

    fn fixture_text(&self, f: FixtureId) -> String {
        let w = self.sim.world();
        let f = &w.fixtures[f.index()];
        format!("{} – {}", team_name(w, f.home), team_name(w, f.away))
    }

    fn club_text(&self, seat: usize) -> String {
        let club = self.club(seat);
        club.map_or("Sans club".into(), |c| {
            club_name(self.sim.world(), c).to_owned()
        })
    }

    pub fn head(&self, seat: usize) -> Head {
        let w = self.sim.world();
        let next = self.next(seat);
        let menu = menu(w, self.seats[seat].manager).into_iter();
        let others = self.seats.iter().enumerate().filter(|(i, _)| *i != seat);
        Head {
            date: day_cell(w.meta.today).text,
            club: self.club_text(seat),
            colors: self.club(seat).map(|c| w.clubs[c.index()].colors),
            menu: menu.map(|(name, s)| (name.to_owned(), s)).collect(),
            scripts: self.plugins.menu(),
            next: next.map_or(String::new(), |(f, day)| {
                format!("{}, {}", self.fixture_text(f), day_cell(day).text)
            }),
            match_day: next.is_some_and(|(_, day)| day == w.meta.today),
            going: self.seats[seat].going,
            away: self.seats[seat].away,
            others: others.map(|(i, s)| self.other(i, s)).collect(),
            ..Head::default()
        }
    }

    fn other(&self, i: usize, s: &Seat) -> Other {
        Other {
            name: s.name.clone(),
            club: self.club_text(i),
            state: match (s.away, s.going) {
                (true, _) => State::Away,
                (false, true) => State::Done,
                (false, false) => State::Playing,
            },
            here: s.here,
        }
    }

    /// He is there again: his assistant hands over.
    pub fn back(&mut self, seat: usize) {
        let s = &mut self.seats[seat];
        s.since = Instant::now();
        if std::mem::take(&mut s.away) {
            s.going = false;
            s.screen = Screen::News(None);
            self.dirty = true;
        }
    }

    /// His assistant leads from now on.
    pub fn excuse(&mut self, seat: usize) {
        let s = &mut self.seats[seat];
        (s.away, s.going) = (true, false);
        self.dirty = true;
    }

    /// Those the others have waited for longer than `patience` are away from now on; returns them.
    /// shortcut: a host stopped every day starts counting again each time, keep the hours in the file of the places then
    pub fn excuse_late(&mut self, patience: Duration) -> Vec<usize> {
        if !self.seats.iter().any(|s| s.going) {
            return Vec::new();
        }
        let waited = self.waited.elapsed();
        let late = |s: &Seat| !s.going && !s.away && s.since.elapsed().min(waited) >= patience;
        let late = (0..self.seats.len()).filter(|&i| late(&self.seats[i]));
        let late: Vec<usize> = late.collect();
        late.iter().for_each(|&i| self.excuse(i));
        late
    }

    pub fn obey(&mut self, seat: usize, ask: Ask) -> Vec<Said> {
        self.back(seat);
        match ask {
            Ask::Look(screen) => {
                let s = &mut self.seats[seat];
                if let Screen::Live(clock) = screen {
                    s.watched = s.watched.max(clock);
                }
                s.screen = screen;
                Vec::new()
            }
            Ask::Send(intent) => self.send(seat, *intent),
            Ask::Take(club, name) => self.take(seat, club, &name),
            Ask::Continue => {
                if self.seats[seat].going {
                    return Vec::new();
                }
                let said = self.kick_off(seat);
                if !self.seats.iter().any(|s| s.going) {
                    self.waited = Instant::now();
                }
                self.seats[seat].going = said.is_none();
                self.dirty = true;
                said.unwrap_or_default()
            }
            Ask::Halt => {
                self.seats[seat].going = false;
                self.dirty = true;
                Vec::new()
            }
        }
    }

    fn send(&mut self, seat: usize, intent: Intent) -> Vec<Said> {
        let s = &self.seats[seat];
        let sent = match intent {
            // he does not go back to change what he has seen
            Intent::Decide { clock, .. } if clock < s.watched => Err(Refusal::TooLate),
            _ => s.manager.ok_or(Refusal::NoClub),
        };
        match sent.and_then(|m| self.sim.submit(m, intent)) {
            Ok(reaction) => {
                self.dirty = true;
                // what he sees change does not need to be said
                let quiet = matches!(
                    intent,
                    Intent::Line(_)
                        | Intent::Train(_)
                        | Intent::Focus { .. }
                        | Intent::Decide { .. }
                );
                if quiet {
                    return Vec::new();
                }
                let lines = reaction_lines(self.sim.world(), intent, reaction);
                lines.into_iter().map(|l| good(capital(l))).collect()
            }
            Err(Refusal::NoClub) if self.club(seat).is_some() => {
                vec![bad(
                    "Vous prenez vos fonctions demain : continuez d'un jour",
                )]
            }
            Err(refusal) => vec![bad(capital(refusal.to_string()))],
        }
    }

    fn take(&mut self, seat: usize, club: ClubId, name: &str) -> Vec<Said> {
        let manager = self.seats[seat].manager;
        if let Err(why) = takeable(self.sim.world(), manager, club) {
            return vec![bad(why)];
        }
        let s = &mut self.seats[seat];
        if s.name.is_empty() {
            s.name = clean_name(name).unwrap_or("Entraîneur".into());
        }
        let (first, last) = s.name.split_once(' ').unwrap_or(("", &s.name));
        match self.sim.take_charge(club, (first, last), manager) {
            Ok(manager) => {
                s.manager = Some(manager);
                s.screen = Screen::News(None);
                self.dirty = true;
                let club = club_name(self.sim.world(), club);
                vec![good(format!("Vous dirigez {club} à partir de demain"))]
            }
            Err(refusal) => vec![bad(capital(refusal.to_string()))],
        }
    }

    /// On the day of a match, shows the line-up, then the match itself, before the day is played. None once he is done
    /// with it.
    fn kick_off(&mut self, seat: usize) -> Option<Vec<Said>> {
        let (f, day) = self.next(seat)?;
        let w = self.sim.world();
        let s = &mut self.seats[seat];
        if day != w.meta.today || matches!(s.screen, Screen::Live(_)) {
            return None;
        }
        if let Some((_, last)) = w.decisions_of(f).last() {
            // it is under way: he had left the bench, or the game
            s.watched = s.watched.max(last.clock);
        } else if s.announced == Some(f) {
            let kick_off = Intent::Decide {
                clock: 0,
                call: Call::Assistant(true),
            };
            // refused against another human, who is not there: the match is played as it was prepared
            self.sim.submit(s.manager?, kick_off).ok()?;
            self.dirty = true;
            s.watched = 0;
        } else {
            s.announced = Some(f);
            s.screen = Screen::Tactics;
            let text = format!("Jour de match : {}", self.fixture_text(f));
            return Some(vec![good(text)]);
        }
        s.screen = Screen::Live(s.watched);
        Some(Vec::new())
    }

    /// The clubs that would have him, as long as he has none.
    fn openings(&self, seat: usize) -> Vec<ClubId> {
        let free = self.seats[seat].manager;
        let free = free.filter(|_| self.club(seat).is_none());
        free.map_or(Vec::new(), |m| openings(self.sim.world(), m))
    }

    fn eve(&self, seat: usize) -> Eve {
        Eve {
            club: self.club(seat),
            next: self.next(seat),
            openings: self.openings(seat),
        }
    }

    /// Plays a day; returns those it stops for, and what they are told.
    pub fn day(&mut self) -> Vec<(usize, Vec<Said>)> {
        let there = (0..self.seats.len()).filter(|&i| !self.seats[i].away);
        let eves: Vec<(usize, Eve)> = there.map(|i| (i, self.eve(i))).collect();
        self.sim.advance_day();
        self.dirty = true;
        let mut stopped = Vec::new();
        for (seat, eve) in eves {
            let mut said = self.told(seat, eve);
            // his next match may be today
            let waits = !said.is_empty() || {
                let kick_off = self.kick_off(seat);
                let waits = kick_off.is_some();
                said = kick_off.unwrap_or_default();
                waits
            };
            if waits {
                let s = &mut self.seats[seat];
                (s.going, s.since) = (false, Instant::now());
                stopped.push((seat, said));
            }
        }
        stopped
    }

    /// What should stop him in the day just gone.
    fn told(&mut self, seat: usize, eve: Eve) -> Vec<Said> {
        let comments = (self.plugins).stops(&mut self.sim, self.seats[seat].manager);
        let w = self.sim.world();
        if let Some(club) = eve.club.filter(|_| self.club(seat).is_none()) {
            let text = format!("Vous n'êtes plus l'entraîneur de {}", club_name(w, club));
            self.seats[seat].screen = Screen::News(None);
            return vec![bad(text)];
        }
        let played = (eve.next).filter(|(f, _)| w.fixtures[f.index()].score.is_some());
        let told = self.club(seat).map_or(Vec::new(), |club| stops(w, club));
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
        let mut screen = Screen::News(None);
        if let Some((f, _)) = played {
            let score = w.fixtures[f.index()].score.as_ref();
            let score = score.map_or(String::new(), ofm_view::score_text);
            said.insert(0, good(format!("{} : {score}", self.fixture_text(f))));
            screen = Screen::Match(f);
        } else if said.is_empty() {
            let open = self.openings(seat);
            if let Some(&club) = open.iter().find(|c| !eve.openings.contains(c)) {
                screen = Screen::Club(club);
                let text = format!("{} cherche un entraîneur", club_name(w, club));
                said.push(good(text));
            } else if eve.club.is_none()
                && (0..self.seats.len()).all(|i| self.club(i).is_none())
                && w.meta.today.days().rem_euclid(IDLE) == 0
            {
                said.push(good("Une semaine passe"));
                return said;
            }
        }
        if !said.is_empty() {
            self.seats[seat].screen = screen;
        }
        said
    }
}

/// Two names that would be taken for each other.
pub(crate) fn same(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Longest name of a player.
const NAME: usize = 40;

/// A name as it is written everywhere: no blank to spare, nothing that would not print.
pub(crate) fn clean_name(name: &str) -> Option<String> {
    let plain = |c: char| if c.is_control() { ' ' } else { c };
    let name: String = name.chars().map(plain).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(NAME).collect();
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

fn capital(text: String) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use ofm_content::{Pack, assemble};
    use ofm_rules::Story;
    use ofm_world::{GenParams, WorldSize};

    use super::*;

    const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");

    fn game(packs: &[Pack]) -> Game {
        let setup = assemble(DATA.as_ref(), &[]).unwrap();
        let sim = setup.new_game(&GenParams::preset(WorldSize::Demo), 7);
        Game::new(sim.unwrap(), Plugins::load(packs))
    }

    fn sit(game: &mut Game, name: &str, club: ClubId) -> usize {
        let seat = game.sit(name);
        let taken = game.obey(seat, Ask::Take(club, String::new()));
        assert!(taken[0].good, "{taken:?}");
        seat
    }

    /// A day gone by, whatever he does.
    fn alone(game: &mut Game) -> Vec<Said> {
        let eve = game.eve(0);
        game.sim.advance_day();
        game.told(0, eve)
    }

    /// Days never go by over something that should stop them, and stop for nothing else.
    #[test]
    fn days_stop_for_what_the_rules_say() {
        let mut game = game(&[]);
        let club = ClubId(3);
        sit(&mut game, "Ada Lune", club);
        let (mut matches, mut others, mut quiet) = (0, 0, 0);
        for _ in 0..200 {
            let today = game.sim.world().meta.today;
            let said = alone(&mut game);
            let screen = &game.seats[0].screen;
            if game.club(0).is_none() {
                assert!(!said[0].good && *screen == Screen::News(None));
                break;
            }
            let w = game.sim.world();
            let expected = stops(w, club);
            let played = (w.fixtures_of_team(w.senior_team(club)).iter())
                .any(|f| w.fixtures[f.index()].date == today);
            assert_eq!(said.is_empty(), !played && expected.is_empty(), "{today}");
            assert!(!played || matches!(screen, Screen::Match(_)), "{today}");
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
        let script = "fn on_event(e) { #{ text: `Vu : ${e.kind}`, stop: true, tone: \"bad\" } }";
        let manifest = "format = 1\nid = \"vu\"\nname = \"Vu\"\nversion = \"1\"\napi = 1\n";
        let files = [("pack.toml", manifest), ("scripts/vu.rhai", script)];
        let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
        let mut game = game(&[Pack::parse(&files.into()).unwrap()]);
        let club = ClubId(3);
        sit(&mut game, "Ada Lune", club);
        let mut by_it = 0;
        for _ in 0..60 {
            let said = alone(&mut game);
            let by_script = said.iter().filter(|s| s.text.starts_with("Vu : ")).count();
            assert!(by_script <= TOLD, "{said:?}");
            if by_script > 0 && stops(game.sim.world(), club).is_empty() {
                assert!(!said.last().unwrap().good);
                by_it += 1;
            }
        }
        assert!(by_it > 0, "the days would have gone by");
    }

    /// Without a club, the days stop when one that would have him loses its coach.
    #[test]
    fn a_coach_without_a_club_hears_of_the_clubs_that_look_for_one() {
        let mut game = game(&[]);
        let first = ClubId(3);
        sit(&mut game, "Ada Lune", first);
        alone(&mut game);
        game.obey(0, Ask::Send(Box::new(Intent::Resign)));
        alone(&mut game);
        assert_eq!(game.club(0), None);
        let mut told = 0;
        for _ in 0..300 {
            let before = openings(game.sim.world(), 0);
            let said = alone(&mut game);
            let after = openings(game.sim.world(), 0);
            assert!(!after.contains(&first), "the club he left");
            if let Some(new) = after.iter().find(|c| !before.contains(c)) {
                assert!(said[0].text.contains("cherche un entraîneur"), "{said:?}");
                assert_eq!(game.seats[0].screen, Screen::Club(*new));
                told += 1;
            }
        }
        assert!(told > 2, "{told}");
        while openings(game.sim.world(), 0).is_empty() {
            alone(&mut game);
        }
        let club = openings(game.sim.world(), 0)[0];
        let taken = game.obey(0, Ask::Take(club, String::new()));
        assert!(taken[0].good, "{taken:?}");
    }

    /// Each has his matches and his news; the days wait for whoever has something to do.
    #[test]
    fn the_days_wait_for_everyone_and_stop_for_each() {
        let mut game = game(&[]);
        let w = game.sim.world();
        let first = next_fixture(w, w.senior_team(ClubId(3))).unwrap();
        let fx = &w.fixtures[first.index()];
        // they meet on the first day
        let clubs = [fx.home, fx.away].map(|t| w.teams[t.index()].club());
        for (name, club) in ["Ada Lune", "Bob Vent"].into_iter().zip(clubs) {
            sit(&mut game, name, club);
        }
        assert!(!game.ready());
        game.obey(0, Ask::Continue);
        assert!(!game.ready(), "Bob is not done");
        assert_eq!(game.head(0).others[0].state, State::Playing);
        assert_eq!(game.head(1).others[0].state, State::Done);
        let (mut line_ups, mut benches, mut played) = ([0; 2], [0; 2], [0; 2]);
        let (mut turns, mut met) = (0, false);
        while game.sim.world().meta.today < Date::from_ymd(2026, 10, 1).unwrap() {
            turns += 1;
            assert!(turns < 5_000, "nobody goes on");
            if !game.ready() {
                let seat = (0..2).find(|&i| !game.seats[i].going).unwrap();
                game.obey(seat, Ask::Continue);
                let s = &game.seats[seat];
                // done with it once he goes on from there
                benches[seat] += u32::from(!s.going && matches!(s.screen, Screen::Live(0)));
                continue;
            }
            for (seat, said) in game.day() {
                assert!(!game.seats[seat].going);
                match game.seats[seat].screen {
                    Screen::Tactics => line_ups[seat] += 1,
                    Screen::Match(f) => {
                        played[seat] += 1;
                        met |= f == first;
                    }
                    _ => assert!(!said.is_empty()),
                }
            }
        }
        let w = game.sim.world();
        for (seat, club) in clubs.into_iter().enumerate() {
            let of = w.fixtures_of_team(w.senior_team(club)).iter();
            let of = of.filter(|f| w.fixtures[f.index()].score.is_some()).count();
            assert_eq!(played[seat], of as u32);
            assert!(line_ups[seat] >= played[seat]);
            assert!(benches[seat] < line_ups[seat], "no bench against the other");
            assert!(benches[seat] >= played[seat] - 2);
        }
        assert!(
            met && played[0] > 4,
            "{met} {played:?} {line_ups:?} {benches:?}"
        );
    }

    #[test]
    fn who_does_not_come_back_holds_nobody() {
        let mut game = game(&[]);
        sit(&mut game, "Ada Lune", ClubId(3));
        sit(&mut game, "Bob Vent", ClubId(8));
        let now = Duration::ZERO;
        assert!(game.excuse_late(now).is_empty(), "nobody waits yet");
        // he has not come for long, but nobody waited for him until now
        let while_ago = Duration::from_millis(200);
        std::thread::sleep(while_ago);
        game.obey(0, Ask::Continue);
        assert!(game.excuse_late(while_ago).is_empty());
        std::thread::sleep(while_ago);
        assert!(game.excuse_late(Duration::from_secs(60)).is_empty());
        assert_eq!(game.excuse_late(while_ago), [1]);
        assert!(game.ready());
        assert_eq!(game.head(0).others[0].state, State::Away);
        let start = game.sim.world().meta.today;
        // not as long as it takes a board to dismiss someone
        while game.sim.world().meta.today.days() - start.days() < 90 {
            if game.ready() {
                assert!(game.day().iter().all(|(seat, _)| *seat == 0));
            } else {
                game.obey(0, Ask::Continue);
            }
        }
        // his club played on without him, and he takes it back
        game.obey(1, Ask::Look(Screen::Room));
        assert!(!game.seats[1].away && !game.ready());
        assert!(game.club(1).is_some());
        game.excuse(0);
        game.excuse(1);
        assert!(!game.ready(), "no day goes by without anyone");
    }

    #[test]
    fn the_days_do_not_run_away_when_nobody_has_a_club() {
        let mut game = game(&[]);
        for name in ["Ada Lune", "Bob Vent"] {
            let seat = game.sit(name);
            game.obey(seat, Ask::Continue);
        }
        let start = game.sim.world().meta.today;
        while game.ready() {
            game.day();
            let days = game.sim.world().meta.today.days() - start.days();
            assert!(days <= IDLE, "{days} days");
        }
    }

    #[test]
    fn he_does_not_go_back_in_his_match() {
        let mut game = game(&[]);
        sit(&mut game, "Ada Lune", ClubId(3));
        while !matches!(game.seats[0].screen, Screen::Live(_)) {
            if game.ready() {
                game.day();
            } else {
                game.obey(0, Ask::Continue);
            }
        }
        game.obey(0, Ask::Look(Screen::Live(3000)));
        game.obey(0, Ask::Look(Screen::Live(0)));
        let decide = |clock| {
            let call = Call::Assistant(false);
            Ask::Send(Box::new(Intent::Decide { clock, call }))
        };
        assert!(!game.obey(0, decide(2999))[0].good);
        assert!(game.obey(0, decide(3000)).is_empty());
    }

    /// Whatever bytes a guest sends, what they stand for is carried out or refused.
    #[test]
    fn nothing_that_can_be_asked_for_breaks_the_game() {
        let mut game = game(&[]);
        sit(&mut game, "Ada Lune", ClubId(0));
        let mut rng = ofm_core::Rng::from_seed(8);
        let mut kinds = [0; 5];
        let mut accepted = 0;
        for i in 0..20_000 {
            let bytes: Vec<u8> = (0..80)
                .map(|_| match rng.below(10) {
                    0..5 => rng.below(2) as u8,
                    5..9 => rng.below(30) as u8,
                    _ => rng.below(256) as u8,
                })
                .collect();
            let Ok((ask, _)) = postcard::take_from_bytes::<Ask>(&bytes) else {
                continue;
            };
            let kind = match &ask {
                Ask::Look(_) => 0,
                Ask::Send(intent) if **intent == Intent::Resign => continue,
                Ask::Send(_) => 1,
                Ask::Take(..) => 2,
                Ask::Continue => 3,
                Ask::Halt => 4,
            };
            kinds[kind] += 1;
            let said = game.obey(0, ask);
            accepted += u32::from(kind == 1 && said.iter().all(|s| s.good));
            game.head(0);
            if kind == 0 {
                game.look(0);
            }
            if i % 100 == 0 {
                game.seats[0].going = true;
                game.day();
            }
        }
        assert!(kinds.iter().all(|k| *k > 100), "{kinds:?}");
        assert!(accepted > 100, "{accepted} {kinds:?}");
        assert_eq!(game.sim.world().validate(), Ok(()));
    }

    #[test]
    fn a_name_is_written_on_one_line() {
        assert_eq!(clean_name("  Ada \n\t Lune "), Some("Ada Lune".into()));
        assert_eq!(clean_name("\u{7}  "), None);
        assert_eq!(clean_name(&"é".repeat(500)).unwrap().chars().count(), NAME);
        assert!(same(" ada LUNE", "Ada Lune ") && !same("", " "));
    }
}
