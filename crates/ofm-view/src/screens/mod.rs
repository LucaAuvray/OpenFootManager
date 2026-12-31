//! The screens: each a pure function of the world.

mod club;
mod home;
mod live;
mod market;
mod nation;
mod play;
mod player;
mod scouts;
mod team;

pub use club::{openings, takeable};
use ofm_core::Date;
use ofm_sim::Judge;
use ofm_world::{ClubId, NationId, PersonId, Report, World};

use crate::life::own_club;
use crate::market::club_name;
use crate::matches::person_name;
use crate::view::{Act, Block, Cell, Screen, Tone, View};
use crate::{name_of, weekday_text};

/// Who looks, and at what world.
pub(crate) struct Eye<'a> {
    pub w: &'a World,
    /// What he knows of the players of the others.
    pub judge: Judge<'a>,
    pub manager: Option<usize>,
    /// The club he coaches, from tomorrow at the latest.
    pub club: Option<ClubId>,
    pub today: Date,
}

impl<'a> Eye<'a> {
    fn new(w: &'a World, manager: Option<usize>) -> Eye<'a> {
        let club = manager.and_then(|m| own_club(w, m));
        Eye {
            w,
            judge: Judge::new(w, club),
            manager,
            club,
            today: w.meta.today,
        }
    }

    pub fn owns(&self, club: ClubId) -> bool {
        self.club == Some(club)
    }

    /// Of his scouts, by player.
    fn reports(&self) -> &'a [Report] {
        self.manager.map_or(&[], |m| &self.w.managers[m].reports)
    }

    fn who(&self, person: PersonId) -> Cell {
        Cell::new(person_name(self.w, person)).open(Screen::Player(person))
    }

    fn club(&self, club: ClubId) -> Cell {
        let tone = if self.owns(club) {
            Tone::Accent
        } else {
            Tone::Plain
        };
        Cell::new(club_name(self.w, club))
            .tone(tone)
            .open(Screen::Club(club))
    }

    fn nation(&self, nation: NationId) -> Cell {
        Cell::new(self.nation_name(nation)).open(Screen::Nation(nation))
    }

    fn nation_of(&self, club: ClubId) -> NationId {
        self.w.nation_of_team(self.w.senior_team(club))
    }

    fn nation_name(&self, nation: NationId) -> &str {
        name_of(self.w, self.w.nations[nation.index()].name)
    }
}

/// A date that sorts: "sam. 12/09/2026".
pub fn day_cell(day: Date) -> Cell {
    Cell::num(
        day.days(),
        format!("{} {}", weekday_text(day.weekday()), short(day)),
    )
}

/// "12/09/2026".
pub fn short(day: Date) -> String {
    let (y, m, d) = day.ymd();
    format!("{d:02}/{m:02}/{y}")
}

/// How good a figure is between two marks.
fn grade(value: i32, low: i32, high: i32) -> Tone {
    match value {
        v if v >= high => Tone::Good,
        v if v < low => Tone::Bad,
        _ => Tone::Fair,
    }
}

fn heading(text: impl Into<String>) -> Block {
    Block::Heading(text.into())
}

fn lines(text: impl IntoIterator<Item = String>) -> Block {
    Block::Lines(text.into_iter().map(|l| Cell::new(l.trim())).collect())
}

/// Title, note under it, screens beside it and content.
struct Page {
    title: String,
    note: String,
    tabs: Vec<Act>,
    blocks: Vec<Block>,
}

impl Page {
    fn new(title: impl Into<String>, note: impl Into<String>, blocks: Vec<Block>) -> Page {
        Page {
            title: title.into(),
            note: note.into(),
            tabs: Vec::new(),
            blocks,
        }
    }

    fn tabs(mut self, tabs: Vec<Act>) -> Page {
        self.tabs = tabs;
        self
    }
}

/// The screens of the side menu, in order.
pub fn menu(w: &World, manager: Option<usize>) -> Vec<(&'static str, Screen)> {
    let mut all = vec![("Actualités", Screen::News(None))];
    if let Some(club) = manager.and_then(|m| own_club(w, m)) {
        all.extend([
            ("Effectif", Screen::Squad(club)),
            ("Tactique", Screen::Tactics),
            ("Entraînement", Screen::Training),
            ("Vestiaire", Screen::Room),
            ("Calendrier", Screen::Fixtures(club)),
        ]);
    }
    all.push(("Compétitions", Screen::Competitions));
    if let Some(club) = manager.and_then(|m| own_club(w, m)) {
        all.extend([
            ("Transferts", Screen::Market),
            ("Recruteurs", Screen::Scouts(None)),
            ("Finances", Screen::Finances(club)),
            ("Club", Screen::Club(club)),
            ("Staff", Screen::Staff(club)),
            ("Presse", Screen::Press),
            ("Direction", Screen::Board),
        ]);
    } else {
        all.push(("Trouver un club", Screen::Clubs(None)));
    }
    all.push(("Recherche", Screen::Search(Default::default())));
    all
}

/// What a screen is about is in this world: it may have been asked for from another machine, or be
/// remembered from another game.
fn exists(w: &World, screen: &Screen) -> bool {
    match screen {
        Screen::Squad(c)
        | Screen::Academy(c)
        | Screen::Fixtures(c)
        | Screen::Finances(c)
        | Screen::Club(c)
        | Screen::Staff(c) => c.index() < w.clubs.len(),
        Screen::Player(p) => p.index() < w.persons.len(),
        Screen::Match(f) => f.index() < w.fixtures.len(),
        Screen::Edition(e) => e.index() < w.editions.len(),
        Screen::Clubs(Some(n)) | Screen::Nation(n) => n.index() < w.nations.len(),
        Screen::Scouts(Some(b)) => b.competition.index() < w.competitions.len(),
        _ => true,
    }
}

/// What `manager` sees on a screen; without a club, the screens of his team lead him to find one.
pub fn view(w: &World, manager: Option<usize>, screen: &Screen) -> View {
    let eye = Eye::new(w, manager);
    let page = match (screen, eye.club, manager) {
        _ if !exists(w, screen) => Page::new(
            "Introuvable",
            "",
            vec![lines(["Rien à cette adresse.".to_owned()])],
        ),
        (Screen::News(group), ..) => home::news(&eye, *group),
        (Screen::Squad(club), ..) => team::squad(&eye, *club),
        (Screen::Academy(club), ..) => team::academy(&eye, *club),
        (Screen::Player(person), ..) => player::player(&eye, *person),
        (Screen::Fixtures(club), ..) => play::fixtures(&eye, *club),
        (Screen::Match(fixture), ..) => play::one_match(&eye, *fixture),
        (Screen::Competitions, ..) => play::competitions(&eye),
        (Screen::Edition(edition), ..) => play::edition(&eye, *edition),
        (Screen::Search(search), ..) => market::search(&eye, search),
        (Screen::Finances(club), ..) => club::finances(&eye, *club),
        (Screen::Club(club), ..) => club::club(&eye, *club),
        (Screen::Staff(club), ..) => club::staff(&eye, *club),
        (Screen::Clubs(nation), ..) => club::clubs(&eye, *nation),
        (Screen::Nation(nation), ..) => nation::nation(&eye, *nation),
        (Screen::Plugin { pack, id, .. }, ..) => {
            let say = format!("Le greffon {pack}/{id} n'est pas installé.");
            Page::new("Greffon", "", vec![lines([say])])
        }
        (Screen::Live(clock), Some(_), Some(m)) => live::live(&eye, m, *clock),
        (Screen::Tactics, Some(club), Some(m)) => team::tactics(&eye, m, club),
        (Screen::Training, Some(club), Some(m)) => team::training(&eye, m, club),
        (Screen::Room, Some(club), Some(_)) => team::room(&eye, club),
        (Screen::Market, Some(club), Some(m)) => market::market(&eye, m, club),
        (Screen::Scouts(brief), Some(club), Some(m)) => scouts::scouts(&eye, m, club, *brief),
        (Screen::Press, Some(club), Some(m)) => club::press(&eye, m, club),
        (Screen::Board, Some(club), Some(_)) => club::board(&eye, club),
        (
            Screen::Live(_)
            | Screen::Tactics
            | Screen::Training
            | Screen::Room
            | Screen::Market
            | Screen::Scouts(_)
            | Screen::Press
            | Screen::Board,
            ..,
        ) => club::clubs(&eye, None),
    };
    View {
        screen: screen.clone(),
        date: w.meta.today,
        title: page.title,
        note: page.note,
        tabs: page.tabs,
        blocks: page.blocks,
    }
}

#[cfg(test)]
mod tests {
    use ofm_rules::Call;
    use ofm_sim::{Intent, Judge, Simulation, new_game};
    use ofm_world::{EditionId, FixtureId, GenParams, WorldSize};

    use super::*;
    use crate::tests::rules;
    use crate::view::{Choice, Do, Film, Search, Which};

    fn texts(v: &View) -> Vec<String> {
        let mut out = vec![v.title.clone(), v.note.clone()];
        for b in v.each() {
            match b {
                Block::Heading(t) => out.push(t.clone()),
                Block::Lines(cells) => out.extend(cells.iter().map(|c| c.text.clone())),
                Block::Listing(lines) => out.extend(lines.iter().cloned()),
                Block::Facts(f) => out.extend(f.iter().map(|(l, c)| format!("{l} : {}", c.text))),
                Block::Table(t) => out.extend(t.rows.iter().flatten().map(|c| c.text.clone())),
                Block::Acts(acts) => out.extend(acts.iter().map(|a| a.label.clone())),
                Block::Form(f) => out.push(f.title.clone()),
                Block::Pitch(spots) => out.extend(spots.iter().map(|s| s.player.text.clone())),
                Block::Film(f) => out.extend(f.frames.iter().filter_map(|f| f.text.clone())),
                _ => {}
            }
        }
        out
    }

    fn choices(v: &View) -> Vec<&Choice> {
        let mut out = Vec::new();
        for b in v.each() {
            if let Block::Choices(all) = b {
                out.extend(all);
            }
        }
        out
    }

    fn sound(v: &View) {
        let at = format!("{:?}", v.screen);
        assert!(!v.title.is_empty() && !v.blocks.is_empty(), "{at}");
        for t in texts(v) {
            assert!(!t.contains('{') && !t.contains("??"), "{at} : {t}");
        }
        for b in v.each() {
            if let Block::Table(t) = b {
                assert!(
                    t.rows.iter().all(|r| r.len() == t.columns.len()),
                    "{at} {}",
                    t.name
                );
                assert!(
                    t.marked.iter().all(|m| *m < t.rows.len()),
                    "{at} {}",
                    t.name
                );
            }
            if let Block::Form(f) = b {
                let inside = |f: &crate::view::Field| (f.min..=f.max).contains(&f.value);
                assert!(f.fields.iter().all(inside), "{at} {f:?}");
            }
        }
        let spots = v.each().into_iter().filter_map(|b| match b {
            Block::Pitch(spots) => Some(spots.iter().flat_map(|s| &s.choices)),
            _ => None,
        });
        for c in choices(v).into_iter().chain(spots.flatten()) {
            assert!(c.chosen < c.options.len(), "{at} {}", c.label);
        }
    }

    fn game() -> (Simulation, usize) {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let me = sim.take_charge(ClubId(3), ("Ada", "Lune"), None).unwrap();
        sim.advance_day();
        sim.submit(me, Intent::Recruit(true)).unwrap();
        (sim, me)
    }

    #[test]
    fn the_formation_a_club_is_built_for_is_told() {
        let (sim, me) = game();
        let mut w = sim.into_world();
        let club = ClubId(3);
        let name = |w: &World| {
            let system = w.system_of(club, w.meta.today);
            w.rules.tactics.formations[system].name.clone()
        };
        let told = crate::life::coach_text(&w, club);
        assert!(told.ends_with(&format!("système {}", name(&w))), "{told}");
        // the one he asks for from now on
        let other = (w.system_of(club, w.meta.today) as u8 + 1) % 6;
        w.managers[me].plan = Some(ofm_world::Plan {
            formation: other,
            ..Default::default()
        });
        let now = crate::life::coach_text(&w, club);
        assert!(now != told && now.ends_with(&name(&w)), "{now}");
    }

    /// Two humans, one of them after a player of the other.
    #[test]
    fn an_offer_between_humans_shows_on_both_sides() {
        let (mut sim, me) = game();
        let bob = sim.take_charge(ClubId(8), ("Bob", "Vent"), None).unwrap();
        sim.advance_day();
        sim.submit(bob, Intent::Recruit(true)).unwrap();
        let w = sim.world();
        let squad: Vec<PersonId> = w
            .squad_at(w.senior_team(ClubId(8)), w.meta.today)
            .filter(|p| w.persons[p.index()].is_player())
            .collect();
        // the first who agrees to come to a weaker club, for more than the usual wage
        let sent = squad.into_iter().find(|&p| {
            let v = view(sim.world(), Some(me), &Screen::Player(p));
            assert!(
                texts(&v).iter().any(|t| t.contains("Bob Vent")),
                "{:?}",
                texts(&v)
            );
            let mut offers = v.intents().into_iter();
            let offer = offers.find_map(|i| match i {
                Intent::Offer(o) if !o.loan => Some(o),
                _ => None,
            });
            let mut offer = offer.unwrap();
            offer.wage = offer.wage * 5 / 4;
            matches!(
                sim.submit(me, Intent::Offer(offer)),
                Ok(ofm_sim::Reaction::Sent(_))
            )
        });
        let who = crate::matches::person_name(sim.world(), sent.expect("someone agrees"));
        for (manager, title) in [(me, "Offres envoyées"), (bob, "Offres reçues")] {
            let v = view(sim.world(), Some(manager), &Screen::Market);
            sound(&v);
            let told = texts(&v);
            let at = told.iter().position(|t| t == title).expect(title);
            assert!(told[at + 1].contains(&who), "{} / {who}", told[at + 1]);
        }
        // a club led by a human is not to be taken, even by a newcomer
        for manager in [None, Some(me)] {
            let v = view(sim.world(), manager, &Screen::Club(ClubId(8)));
            let take = v.each().into_iter().find_map(|b| match b {
                Block::Acts(acts) => acts.iter().find(|a| matches!(a.what, Do::Take(_))),
                _ => None,
            });
            assert!(take.expect("a button").blocked.is_some());
        }
        assert!(takeable(sim.world(), None, ClubId(8)).is_err());
        assert!(takeable(sim.world(), None, ClubId(9)).is_ok());
        assert!(takeable(sim.world(), None, ClubId(u32::MAX)).is_err());
    }

    /// Anything may be asked for from another machine.
    #[test]
    fn a_screen_on_what_does_not_exist_says_so() {
        let (sim, me) = game();
        let (club, person) = (ClubId(u32::MAX), PersonId(u32::MAX));
        for screen in [
            Screen::Squad(club),
            Screen::Academy(club),
            Screen::Fixtures(club),
            Screen::Finances(club),
            Screen::Club(club),
            Screen::Staff(club),
            Screen::Player(person),
            Screen::Match(FixtureId(u32::MAX)),
            Screen::Edition(EditionId(u32::MAX)),
            Screen::Clubs(Some(NationId(u32::MAX))),
        ] {
            let v = view(sim.world(), Some(me), &screen);
            sound(&v);
            assert_eq!(v.title, "Introuvable", "{screen:?}");
        }
        sound(&view(sim.world(), Some(me), &Screen::Live(u16::MAX)));
    }

    /// Follows the links of every screen, a few of each kind.
    fn crawl(w: &World, me: Option<usize>) -> Vec<View> {
        let kind = |s: &Screen| std::mem::discriminant(s);
        let mut todo: Vec<Screen> = menu(w, me).into_iter().map(|(_, s)| s).collect();
        let mut seen: Vec<View> = Vec::new();
        while let Some(screen) = todo.pop() {
            let alike = seen
                .iter()
                .filter(|v| kind(&v.screen) == kind(&screen))
                .count();
            if alike >= 12 || seen.iter().any(|v| v.screen == screen) {
                continue;
            }
            let v = view(w, me, &screen);
            sound(&v);
            todo.extend(v.links());
            seen.push(v);
        }
        seen
    }

    #[test]
    fn every_screen_has_something_to_show_and_leads_somewhere() {
        let (mut sim, me) = game();
        assert!(crawl(sim.world(), Some(me)).len() > 80);
        // with matches played, the market closed, and someone else's eyes
        sim.advance_until(Date::from_ymd(2026, 10, 20).unwrap());
        crawl(sim.world(), Some(me));
        let w = sim.world();
        let played = crate::season_fixtures(w, w.senior_team(ClubId(3)));
        let played = (played.into_iter()).filter(|f| w.fixtures[f.index()].score.is_some());
        let mut films = 0;
        for f in played {
            let v = view(w, Some(me), &Screen::Match(f));
            sound(&v);
            if let Block::Film(film) = &v.blocks[0] {
                films += 1;
                let last = film.frames.last().unwrap();
                let score = w.fixtures[f.index()].score.as_ref().unwrap();
                assert!(film.frames.len() > 500 && film.places.iter().all(|p| p.len() == 11));
                assert_eq!((last.score.0, last.score.1), score.total(), "{}", v.title);
            }
        }
        assert!(films > 1, "{films}");
        crawl(sim.world(), None);
        sim.submit(me, Intent::Resign).unwrap();
        sim.advance_day();
        let seen = crawl(sim.world(), Some(me));
        assert!(seen.iter().any(|v| v.screen == Screen::Clubs(None)));
        assert!(
            view(sim.world(), Some(me), &Screen::Tactics)
                .title
                .contains("Trouver")
        );
    }

    /// What nobody told him is a guess, down to the key a cell sorts by.
    #[test]
    fn a_player_of_another_club_is_never_shown_as_he_is() {
        let (mut sim, me) = game();
        sim.advance_until(Date::from_ymd(2026, 10, 20).unwrap());
        let w = sim.world();
        let (mut guessed, mut right, mut bars) = (0, 0, 0);
        for eyes in [Some(me), None] {
            let judge = Judge::new(w, eyes.map(|_| ClubId(3)));
            for v in crawl(w, eyes) {
                for t in v.each().into_iter().filter_map(|b| match b {
                    Block::Table(t) => Some(t),
                    _ => None,
                }) {
                    let at = |title: &str| t.columns.iter().position(|c| c.title == title);
                    for row in &t.rows {
                        let person = row.iter().find_map(|c| match c.open {
                            Some(Screen::Player(p)) => Some(p),
                            _ => None,
                        });
                        let Some(person) = person.filter(|p| judge.of(*p).margin > 0) else {
                            continue;
                        };
                        let secret = ["Par an", "Forme", "Moral"].iter().filter_map(|c| at(c));
                        assert!(secret.count() == 0, "{:?} {}", v.screen, t.name);
                        let p = &w.persons[person.index()];
                        if let Some(level) = at("Niveau") {
                            let cell = &row[level];
                            assert!(cell.text.contains(" à "), "{:?} {cell:?}", v.screen);
                            guessed += 1;
                            right += usize::from(cell.key == Some(p.ability(&w.rules).into()));
                        }
                        for money in ["Valeur", "Salaire"].iter().filter_map(|c| at(c)) {
                            let text = &row[money].text;
                            assert!(text.is_empty() || text.starts_with("env. "), "{text}");
                        }
                    }
                }
                let Screen::Player(person) = v.screen else {
                    continue;
                };
                if judge.of(person).margin == 0 || !w.persons[person.index()].is_player() {
                    continue;
                }
                let told = texts(&v);
                let has = |label: &str| told.iter().find(|t| t.starts_with(label));
                for label in [
                    "Forme",
                    "Fatigue",
                    "Risque",
                    "Moral",
                    "Confiance",
                    "Progression",
                ] {
                    assert_eq!(has(label), None);
                }
                for label in ["Niveau", "Potentiel"] {
                    assert!(has(label).unwrap().contains(" à "), "{told:?}");
                }
                for label in ["Valeur", "Salaire :"] {
                    assert!(has(label).is_none_or(|t| t.contains("env. ")), "{told:?}");
                }
                for b in v.each() {
                    if let Block::Bars(all) = b {
                        bars += all.iter().filter(|b| b.sure < b.value).count();
                    }
                }
            }
        }
        assert!(
            guessed > 200 && right * 4 < guessed && bars > 100,
            "{guessed} {right} {bars}"
        );
    }

    #[test]
    fn a_player_who_has_stopped_leaves_the_lists_of_the_scouts() {
        let (sim, me) = game();
        let mut w = sim.into_world();
        let free =
            |p: &PersonId| w.persons[p.index()].is_player() && w.contracts_of_person(*p).is_empty();
        let mut free = (0..w.persons.len()).map(PersonId::from_index).filter(free);
        let (stops, plays) = (free.next().unwrap(), free.next().unwrap());
        w.managers[me].followed = vec![stops, plays];
        w.retire(stops);
        let v = view(&w, Some(me), &Screen::Scouts(None));
        let shown = |p: PersonId| {
            let to = Some(Screen::Player(p));
            let mut tables = v.each().into_iter().filter_map(|b| match b {
                Block::Table(t) if t.name == "followed" => Some(t),
                _ => None,
            });
            tables.any(|t| t.rows.iter().flatten().any(|c| c.open == to))
        };
        assert_eq!([shown(stops), shown(plays)], [false, true]);
    }

    #[test]
    fn a_match_is_led_from_the_bench() {
        let (mut sim, me) = game();
        let at = |sim: &Simulation, clock| view(sim.world(), Some(me), &Screen::Live(clock));
        let film = |v: &View| match &v.blocks[0] {
            Block::Film(film) => film.clone(),
            other => panic!("{other:?}"),
        };
        assert!(at(&sim, 0).intents().is_empty());
        let club = ClubId(3);
        let next = |sim: &Simulation| {
            let w = sim.world();
            let f = ofm_sim::next_fixture(w, w.senior_team(club)).unwrap();
            (f, w.fixtures[f.index()].date)
        };
        let (fixture, day) = next(&sim);
        sim.advance_until(day);

        let v = at(&sim, 3000);
        sound(&v);
        assert!(
            !v.title.contains(|c: char| c.is_ascii_digit()),
            "{}",
            v.title
        );
        assert_eq!(film(&v).live, Some(3000));
        let pauses = film(&v).frames.iter().filter(|f| f.pause).count();
        assert!(pauses > 0 && film(&v).frames.iter().all(|f| f.big || !f.pause));
        // whatever the screen offers can be done
        let offers = v.intents();
        assert!(offers.len() > 11 * 5 + 20, "{}", offers.len());
        for intent in offers.iter().step_by(7) {
            let mut other = Simulation::new(sim.world().clone());
            other.submit(me, *intent).unwrap();
        }
        let change = (offers.into_iter())
            .find(|i| {
                matches!(
                    i,
                    Intent::Decide {
                        call: Call::Change { .. },
                        ..
                    }
                )
            })
            .expect("a change");
        sim.submit(me, change).unwrap();
        let v = at(&sim, 3000);
        assert!(
            texts(&v).iter().any(|t| t.contains("Au prochain arrêt")),
            "{:?}",
            texts(&v)
        );
        assert!(
            texts(&v).iter().any(|t| t.contains("4 changements")),
            "{:?}",
            texts(&v)
        );

        // the film stops at each moment left to him: what follows is not known before he has let it go
        let mut shown = film(&v);
        assert!(shown.more);
        while shown.more {
            let last = shown.frames.last().unwrap();
            assert!(last.pause && last.clock > u32::from(shown.live.unwrap()));
            let next = film(&at(&sim, last.clock as u16));
            assert_eq!(next.frames[..shown.frames.len()], shown.frames[..]);
            shown = next;
        }

        // the end: nothing more to decide, and the report tells the same match
        let end = shown.frames.last().unwrap().clock as u16;
        assert!(at(&sim, end).intents().is_empty());
        sim.advance_day();
        let told = view(sim.world(), Some(me), &Screen::Match(fixture));
        let frames = |f: &Film| {
            let all = f.frames.iter();
            all.map(|f| (f.clock, f.text.clone(), f.score))
                .collect::<Vec<_>>()
        };
        assert_eq!(frames(&film(&told)), frames(&shown));
        assert!(at(&sim, 3000).intents().is_empty());
    }

    #[test]
    fn the_tactics_screen_sends_plans_that_hold() {
        let (mut sim, me) = game();
        let v = view(sim.world(), Some(me), &Screen::Tactics);
        let all = v.intents();
        assert!(all.len() > 11 * 25, "{}", all.len());
        for intent in all {
            sim.submit(me, intent).unwrap();
            let v = view(sim.world(), Some(me), &Screen::Tactics);
            sound(&v);
        }
        // a player put somewhere is there on the next look, and nowhere else
        sim.submit(me, Intent::Line(None)).unwrap();
        let spots = |sim: &Simulation| {
            let v = view(sim.world(), Some(me), &Screen::Tactics);
            let of = v.each().into_iter().find_map(|b| match b {
                Block::Pitch(spots) => Some(spots.clone()),
                _ => None,
            });
            of.unwrap()
        };
        let before = spots(&sim);
        assert!(before.iter().all(|s| !s.fixed));
        let other = before[1].choices[0].options.iter().find(|a| {
            !before.iter().any(|s| a.label.contains(&s.player.text)) && a.label.contains('%')
        });
        let act = other.unwrap().clone();
        let crate::view::Do::Send(intent) = &act.what else {
            panic!("{act:?}")
        };
        sim.submit(me, **intent).unwrap();
        let after = spots(&sim);
        assert!(
            after[1].fixed && act.label.contains(&after[1].player.text),
            "{act:?}"
        );
        let fixed = after[1].choices[0].chosen;
        assert_eq!(after[1].choices[0].options[fixed].label, act.label);
    }

    #[test]
    fn training_choices_are_kept() {
        let (mut sim, me) = game();
        let pick = |sim: &Simulation, i: usize, n: usize| {
            let v = view(sim.world(), Some(me), &Screen::Training);
            let act = choices(&v)[i].options[n].clone();
            let crate::view::Do::Send(intent) = act.what else {
                panic!()
            };
            *intent
        };
        let intent = pick(&sim, 3, 0);
        sim.submit(me, intent).unwrap();
        let v = view(sim.world(), Some(me), &Screen::Training);
        assert_eq!(choices(&v)[3].chosen, 0);
        assert!(v.intents().contains(&Intent::Train(None)));
    }

    fn search_of(v: &View) -> Search {
        match &v.screen {
            Screen::Search(s) => s.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_search_finds_by_name_place_age_and_situation() {
        let (sim, me) = game();
        let w = sim.world();
        let find = |s: Search| {
            let v = view(w, Some(me), &Screen::Search(s));
            sound(&v);
            let table = v.each().into_iter().find_map(|b| match b {
                Block::Table(t) => Some(t.clone()),
                _ => None,
            });
            table.unwrap().rows
        };
        let all = find(Search::default());
        assert_eq!(all.len(), 200);
        let levels: Vec<_> = all.iter().map(|r| r[3].key).collect();
        assert!(levels.is_sorted_by(|a, b| a >= b));
        // the best as his scouts see them, and all of those who are good enough
        let judge = Judge::new(w, Some(ClubId(3)));
        for least in [0, 100, 150] {
            let players = (0..w.persons.len()).map(PersonId::from_index);
            let players = players.filter(|p| w.persons[p.index()].is_player());
            let judged = players.map(|p| (std::cmp::Reverse(judge.of(p).level), p));
            let mut judged: Vec<_> = judged.filter(|j| j.0.0 >= least).collect();
            judged.sort_unstable();
            let search = Search {
                level: least as u8,
                ..Search::default()
            };
            let v = view(w, Some(me), &Screen::Search(search));
            let told = v.note.trim_start_matches("environ ").split(' ').next();
            let told: usize = told.unwrap().parse().unwrap();
            assert!(
                told.abs_diff(judged.len()) * 10 <= judged.len(),
                "{}",
                v.note
            );
            assert!(least > 0 || told == judged.len());
            let rows = find(search_of(&v));
            let best = rows.iter().map(|r| r[1].open.clone().unwrap());
            let expected = judged.iter().take(200).map(|j| Screen::Player(j.1));
            assert!(best.eq(expected), "{least}");
        }
        let name = all[7][1].text.clone();
        let found = find(Search {
            text: name.to_lowercase(),
            ..Search::default()
        });
        assert!(
            found.iter().any(|r| r[1] == all[7][1]) && found.len() < 20,
            "{name}"
        );
        let young = find(Search {
            age: Some(19),
            position: Some(ofm_rules::Position::Striker),
            level: 60,
            ..Search::default()
        });
        assert!(!young.is_empty());
        assert!(
            young
                .iter()
                .all(|r| r[2].key <= Some(19) && r[3].key >= Some(60))
        );
        let free = find(Search {
            which: Which::Free,
            ..Search::default()
        });
        assert!(free.iter().all(|r| r[5].text == "sans club"));
        // nobody has been sent to see anyone yet
        let seen = find(Search {
            which: Which::Seen,
            ..Search::default()
        });
        assert!(seen.is_empty());
    }
}
