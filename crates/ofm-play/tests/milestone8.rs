//! Milestone 8: two managers finish a season in the same world, each in his turn, over the network. The host is stopped
//! and started again on the way.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{Folder, Player};
use ofm_core::Date;
use ofm_play::{Ask, Order};
use ofm_sim::Intent;
use ofm_view::view::{Block, Do, Screen};
use ofm_world::{ClubId, World, load, to_bytes};

/// Things done before calling it stuck.
const TOO_MANY: u32 = 600;

#[derive(Debug, Default)]
struct Season {
    turns: u32,
    matches: u32,
    /// Seen from the bench.
    led: u32,
    replies: u32,
    clubs: u32,
}

fn today(p: &Player) -> Date {
    p.view.as_ref().expect("a screen").date
}

fn jobless(p: &Player) -> bool {
    p.head.menu.iter().any(|m| m.0 == "Trouver un club")
}

/// The first thing of this kind he may do on the screen shown.
fn first(p: &Player, wanted: impl Fn(&Do) -> bool) -> Option<Do> {
    let blocks = p.view.as_ref().expect("a screen").each().into_iter();
    let mut acts = blocks.flat_map(|b| match b {
        Block::Acts(acts) => acts.clone(),
        _ => Vec::new(),
    });
    let act = acts.find(|a| a.blocked.is_none() && wanted(&a.what));
    act.map(|a| a.what)
}

/// Any club that would have him.
fn find_club(p: &mut Player, season: &mut Season) {
    for club in 0..24 {
        p.ask(Ask::Look(Screen::Club(ClubId(club))));
        if let Some(Do::Take(club)) = first(p, |d| matches!(d, Do::Take(_)))
            && p.ask(Ask::Take(club, String::new()))[0].good
        {
            season.clubs += 1;
            return;
        }
    }
}

/// What he does when the days have stopped for him, then he is done.
fn turn(p: &mut Player, season: &mut Season) {
    season.turns += 1;
    if jobless(p) {
        find_club(p, season);
    }
    match p.screen().clone() {
        Screen::Match(_) => season.matches += 1,
        Screen::Live(_) if season.matches.is_multiple_of(5) => {
            // half an hour from the bench, then he lets it go
            p.ask(Ask::Look(Screen::Live(3600)));
            let call = ofm_rules::Call::Assistant(true);
            let decide = Intent::Decide { clock: 3600, call };
            let said = p.send(decide);
            assert!(said.is_empty(), "{said:?}");
            season.led += 1;
        }
        _ => {}
    }
    if season.turns.is_multiple_of(7) && !matches!(p.screen(), Screen::Live(_) | Screen::Tactics) {
        p.ask(Ask::Look(Screen::Press));
        while let Some(Do::Send(answer)) = first(
            p,
            |d| matches!(d, Do::Send(i) if matches!(**i, Intent::Answer { .. })),
        ) {
            if p.send(*answer).iter().any(|s| !s.good) {
                break; // he starts tomorrow
            }
            season.replies += 1;
        }
    }
    p.ask(Ask::Continue);
}

/// Both play until `end`, each when the days have stopped for him.
fn play(players: [&mut Player; 2], seasons: &mut [Season; 2], end: Date) {
    let [host, guest] = players;
    let mut count = 0;
    while today(host) < end {
        count += 1;
        assert!(
            count < TOO_MANY,
            "stuck on {}: {seasons:?} {:?} {:?} {:?} {:?}",
            today(host),
            host.screen(),
            host.said,
            guest.screen(),
            guest.said
        );
        for (p, season) in [&mut *host, &mut *guest]
            .into_iter()
            .zip(seasons.iter_mut())
        {
            p.look();
            if !p.head.going {
                turn(p, season);
            }
        }
        // both are done: the days go by until one of them has something to do
        let start = Instant::now();
        while host.head.going && guest.head.going {
            assert!(start.elapsed() < Duration::from_secs(60), "nothing happens");
            std::thread::sleep(Duration::from_millis(1));
            host.look();
            guest.look();
        }
    }
    // the one who is ahead by an answer
    let day = today(host);
    guest.wait("the same day", |p| {
        p.view.as_ref().is_some_and(|v| v.date == day)
    });
}

fn saved(file: &Path) -> World {
    let w = load(file).expect("the game is whole");
    assert_eq!(w.validate(), Ok(()));
    assert!(to_bytes(&w) == std::fs::read(file).unwrap());
    w
}

#[test]
fn two_managers_finish_a_season() {
    let folder = Folder::new("season");
    let (game, link) = (folder.file("a.ofm"), folder.file("b.lien"));
    let mut host = Player::host(&game);
    host.club(ClubId(3), "Ada Lune");
    let invite = host.share();
    let mut guest = Player::join(&invite, "Bob Vent", &link);
    guest.club(ClubId(8), "");
    let start = today(&host);
    let year = start.ymd().0;
    let mut seasons = [Season::default(), Season::default()];

    // to the winter; then the machine of the host is turned off, and on again
    let winter = Date::from_ymd(year + 1, 1, 10).unwrap();
    play([&mut host, &mut guest], &mut seasons, winter);
    let stopped = today(&host);
    drop(host);
    guest.wait("cut", |p| p.told("ne répond plus"));
    assert_eq!(saved(&game).meta.today, stopped);
    let mut host = Player::new();
    host.order(Order::Load(game.clone()));
    assert_eq!(today(&host), stopped);
    guest.wait("back", |p| p.told("rétablie"));

    let end = Date::from_ymd(year + 1, 8, 16).unwrap();
    play([&mut host, &mut guest], &mut seasons, end);
    eprintln!("{seasons:?}");
    drop(guest);
    drop(host);

    let w = saved(&game);
    let closed = w
        .seasons
        .iter()
        .filter(|s| s.closed && s.start >= start.add_days(-60));
    assert!(closed.count() > 0, "the season is over");
    assert_eq!(w.managers.len(), 2);
    for (manager, season) in w.managers.iter().zip(&seasons) {
        assert!(season.matches > 10 && season.led > 0, "{season:?}");
        assert!(season.replies > 0, "{season:?}");
        assert!(!w.contracts_of_person(manager.person).is_empty());
    }
}
