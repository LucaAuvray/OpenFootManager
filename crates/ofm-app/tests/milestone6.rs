//! Exit criterion of milestone 6: a whole season in the window, by clicks alone, without ever
//! being stuck.

mod common;

use common::{Folder, begin, open, screen, settle};
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ofm_app::App;
use ofm_core::Date;
use ofm_sim::Intent;
use ofm_view::view::{Act, Block, Do, Screen, View};
use ofm_world::{ContractKind, World, load, to_bytes};

/// Clicks a season cannot need: past them, he turns in circles.
const TOO_MANY: usize = 1500;

fn page<'a>(h: &'a Harness<App>) -> &'a View {
    h.state().view().expect("a screen")
}

fn today(h: &Harness<App>) -> Date {
    page(h).date
}

/// Clicks a button wherever it is on the page; false when there is none, or none he may click.
fn button(h: &mut Harness<App>, label: &str) -> bool {
    let found = h.query_all_by_role_and_label(Role::Button, label).next();
    let Some(node) = found else {
        return false;
    };
    node.click_accesskit();
    settle(h); // the confirmation only shows a frame later
    if h.query_by_role_and_label(Role::Button, "Confirmer")
        .is_some()
    {
        h.get_by_role_and_label(Role::Button, "Confirmer").click();
        settle(h);
    }
    true
}

/// Clicks the first button of the page that does what is wanted.
fn act(h: &mut Harness<App>, wanted: impl Fn(&Intent) -> bool) -> bool {
    let fits = |a: &&Act| matches!(&a.what, Do::Send(i) if a.blocked.is_none() && wanted(i));
    let label = page(h).each().into_iter().find_map(|b| match b {
        Block::Acts(acts) => acts.iter().find(fits).map(|a| a.label.clone()),
        Block::Form(f) => {
            let values: Vec<i64> = f.fields.iter().map(|f| f.value).collect();
            wanted(&f.make.intent(&values)).then(|| f.submit.clone())
        }
        _ => None,
    });
    label.is_some_and(|label| button(h, &label))
}

/// Picks an option of a list.
fn pick(h: &mut Harness<App>, list: &str, option: &str) {
    let node = h.get_by_role_and_label(Role::ComboBox, list);
    node.click_accesskit();
    settle(h);
    assert!(button(h, option), "{list} : {option}");
}

/// Opens a page of the side menu.
fn menu(h: &mut Harness<App>, name: &str) {
    assert!(button(h, name), "{name}");
}

fn told(h: &Harness<App>) -> String {
    let said = h.state().said().iter().map(|s| s.text.as_str());
    said.collect::<Vec<_>>().join(" ; ")
}

/// He has no club: the menu offers to find one.
fn jobless(h: &Harness<App>) -> bool {
    let head = h.state().head().expect("a game");
    head.menu.iter().any(|m| m.0 == "Trouver un club")
}

#[derive(Debug, Default)]
struct Season {
    matches: u32,
    led: u32,
    replies: u32,
    offers: u32,
    talks: u32,
    sacked: u32,
    /// Times he looked for a club and none would have him.
    waited: u32,
    clicks: usize,
    signed: Option<String>,
}

/// Every page of the menu opens, whatever the day.
fn tour(h: &mut Harness<App>) {
    let names = h.state().head().expect("a game").menu.clone();
    assert!(names.len() >= 4);
    for (name, wanted) in names {
        menu(h, &name);
        assert_eq!(screen(h), wanted, "{name}");
        assert!(!page(h).blocks.is_empty(), "{name}");
    }
}

/// Looks among the players without a club for one who signs.
fn recruit(h: &mut Harness<App>) -> Option<String> {
    menu(h, "Transferts");
    pick(h, "Recrutement", "je décide");
    menu(h, "Recherche");
    pick(h, "Situation", "sans club");
    let players = page(h).links().into_iter();
    let players: Vec<Screen> = players.filter(|s| matches!(s, Screen::Player(_))).collect();
    assert!(players.len() > 20, "{}", players.len());
    for player in players.into_iter().take(40) {
        h.state_mut().open(player);
        settle(h);
        if act(h, |i| matches!(i, Intent::Offer(_))) && told(h).contains("Accord conclu") {
            return Some(page(h).title.clone());
        }
    }
    None
}

/// What he does on a match day: the line-up, sometimes his own, then the match.
fn play(h: &mut Harness<App>, season: &mut Season) {
    assert_eq!(screen(h), Screen::Tactics, "{}", told(h));
    season.matches += 1;
    if season.matches == 2 {
        assert!(button(h, "Figer cette équipe"));
    }
    if season.matches == 6 {
        assert!(button(h, "Tout laisser à l'adjoint"));
    }
    assert!(button(h, "Jouer le match"));
    if !matches!(screen(h), Screen::Live(_)) {
        return; // his contract starts tomorrow
    }
    if season.matches.is_multiple_of(8) {
        button(h, "×60");
        assert!(button(h, "Voir le match"));
        while h.query_by_label("Pause").is_some() {
            h.step();
        }
        settle(h);
        pick(h, "Rythme", "rapide");
        season.led += 1;
        // away and back: the match waits
        menu(h, "Actualités");
        assert!(button(h, "Jouer le match"));
        assert!(matches!(screen(h), Screen::Live(1..)), "{:?}", screen(h));
    }
    assert!(button(h, "Fin du match"));
    if jobless(h) {
        assert!(told(h).contains("plus l'entraîneur"), "{}", told(h));
        season.sacked += 1;
        return;
    }
    assert!(matches!(screen(h), Screen::Match(_)), "{:?}", screen(h));
}

/// Without a club: the first that would have him, if there is one these days.
fn find_club(h: &mut Harness<App>) -> bool {
    menu(h, "Trouver un club");
    let mut clubs = Vec::new();
    let nations = page(h).each().into_iter().find_map(|b| match b {
        Block::Choices(all) => Some(all[0].options.iter().map(|a| a.what.clone()).collect()),
        _ => None,
    });
    let nations: Vec<Do> = nations.expect("the nations");
    for nation in nations {
        let Do::Open(nation) = nation else { continue };
        h.state_mut().open(nation);
        settle(h);
        clubs.extend(
            page(h)
                .links()
                .into_iter()
                .filter(|s| matches!(s, Screen::Club(_))),
        );
    }
    for club in clubs {
        h.state_mut().open(club);
        settle(h);
        let free = |a: &Act| matches!(a.what, Do::Take(_)) && a.blocked.is_none();
        let open = page(h).each().into_iter().any(|b| match b {
            Block::Acts(acts) => acts.iter().any(free),
            _ => false,
        });
        if open {
            assert!(button(h, "Prendre ce club"));
            assert!(!jobless(h), "{}", told(h));
            return true;
        }
    }
    false
}

/// Goes on until `day`, dealing with what comes up.
fn go_on(h: &mut Harness<App>, day: Date, season: &mut Season) {
    let mut month = 0;
    while today(h) < day {
        season.clicks += 1;
        assert!(
            season.clicks < TOO_MANY,
            "stuck on {} : {season:?}",
            today(h)
        );
        if jobless(h) {
            season.waited += u32::from(!find_club(h));
        }
        // his new club may play today: a first click shows him the line-up
        let head = h.state().head().expect("a game").clone();
        let before = (today(h), screen(h));
        let go = if head.match_day {
            "Jouer le match"
        } else {
            "Continuer"
        };
        assert!(button(h, go), "{go}");
        assert!(today(h) > before.0 || h.state().head().unwrap().match_day);
        if h.state().head().unwrap().match_day {
            if screen(h) != Screen::Tactics {
                menu(h, "Tactique");
            }
            play(h, season);
            assert!(today(h) > before.0);
        }
        if jobless(h) {
            continue;
        }

        // the press, at times
        if season.clicks.is_multiple_of(4) {
            menu(h, "Presse");
            while act(h, |i| matches!(i, Intent::Answer { .. })) {
                season.replies += 1;
            }
        }
        // the offers: the first one is accepted
        menu(h, "Transferts");
        while h.query_by_label("Aucune offre en attente").is_none() {
            let answer = if season.offers == 0 {
                "Accepter"
            } else {
                "Refuser"
            };
            assert!(button(h, answer));
            season.offers += 1;
        }
        let (_, now, _) = today(h).ymd();
        if now != month {
            month = now;
            tour(h);
            menu(h, "Effectif");
            let squad = page(h).links().into_iter();
            let mut squad = squad.filter(|s| matches!(s, Screen::Player(_)));
            // another one each month, and for sale until an offer comes
            h.state_mut()
                .open(squad.nth(month as usize).expect("a player"));
            settle(h);
            season.talks += u32::from(act(h, |i| matches!(i, Intent::Talk { .. })));
            if season.offers == 0 {
                act(h, |i| matches!(i, Intent::List { price: Some(_), .. }));
            }
        }
    }
}

fn saved(folder: &Folder) -> World {
    let files = std::fs::read_dir(&folder.0)
        .unwrap()
        .map(|f| f.unwrap().path());
    let files: Vec<_> = files.collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let world = load(&files[0]).unwrap();
    assert!(to_bytes(&world) == std::fs::read(&files[0]).unwrap());
    world
}

#[test]
fn a_season_is_played_in_the_window_without_ever_being_stuck() {
    let folder = Folder::new("season");
    let mut h = open(&folder.0);
    begin(&mut h);
    assert!(button(&mut h, "Continuer"));
    let mut season = Season {
        signed: recruit(&mut h),
        ..Season::default()
    };
    let start = today(&h);
    // to the middle of August of the next year: the season is closed, the next one has begun
    let end = Date::from_ymd(start.ymd().0 + 1, 8, 16).unwrap();
    go_on(&mut h, end, &mut season);
    let club = h.state().head().unwrap().club.clone();
    drop(h);

    let w = saved(&folder);
    eprintln!("{club}, {} : {season:?}", w.meta.today);
    assert_eq!(w.validate(), Ok(()));
    let closed = w
        .seasons
        .iter()
        .filter(|s| s.closed && s.start >= start.add_days(-60));
    assert!(closed.count() > 0);
    assert!(season.matches > 20 && season.led > 1, "{season:?}");
    assert!(season.replies > 5 && season.talks > 5, "{season:?}");
    assert!(season.offers > 0, "{season:?}");
    let person = w.managers[0].person;
    let own = |c: ofm_world::ContractId| w.clubs[w.club_of(c).index()].name;
    assert!(
        w.contracts_of_person(person)
            .iter()
            .any(|c| *w.names.get(own(*c)) == *club)
    );
    let name = season.signed.expect("a player signed");
    let came =
        (w.contracts.iter()).filter(|c| c.kind == ContractKind::Permanent && c.start > start);
    let mut came = came.map(|c| ofm_view::matches::person_name(&w, c.person));
    assert!(came.any(|n| name.contains(&n)), "{name}");

    // the game is found again as it was; he leaves, and finds another club
    let mut h = open(&folder.0);
    assert!(button(&mut h, "Ada Lune"));
    assert_eq!(today(&h), w.meta.today);
    assert_eq!(h.state().head().unwrap().club, club);
    menu(&mut h, "Direction");
    assert!(button(&mut h, "Démissionner"));
    assert!(told(&h).contains("Vous démissionnez"), "{}", told(&h));
    assert!(button(&mut h, "Continuer"));
    let mut next = Season::default();
    while jobless(&h) {
        let tomorrow = today(&h).add_days(1);
        go_on(&mut h, tomorrow, &mut next);
    }
    let month = today(&h).add_days(30);
    go_on(&mut h, month, &mut next);
    assert_ne!(h.state().head().unwrap().club, club);
    assert!(next.matches > 0, "{next:?}");
    drop(h);
    assert_eq!(saved(&folder).validate(), Ok(()));
}
