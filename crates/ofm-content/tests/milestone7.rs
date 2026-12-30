//! Exit criterion of milestone 7: a community content loads. The shipped example, with its nation, clubs, players, house
//! rule and script, is checked, shared as one file, and a season is played with it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ofm_content::{Pack, Plugins, archive, assemble, read};
use ofm_sim::Simulation;
use ofm_view::view::Block;
use ofm_world::{ClubId, CompetitionKind, GenParams, World, WorldSize, load, save, to_bytes};

fn repository(rel: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.join(rel)
}

fn begin(pack: &Pack, seed: u64) -> Simulation {
    let setup = assemble(&repository("data"), std::slice::from_ref(pack)).expect("no mistake");
    let params = GenParams::preset(WorldSize::Demo);
    let mut sim = setup.new_game(&params, seed).expect("a world");
    let club = ClubId(0);
    sim.take_charge(club, ("Ada", "Lune"), None)
        .expect("his club");
    sim
}

fn club_of(w: &World, name: &str) -> ClubId {
    let at = w.clubs.iter().position(|c| w.names.get(c.name) == name);
    ClubId::from_index(at.unwrap_or_else(|| panic!("no club {name}")))
}

#[test]
fn a_community_content_loads() {
    // given to somebody as one file
    let texts = read(&repository("examples/orvanie")).expect("the example");
    let folder = std::env::temp_dir().join(format!("ofm-milestone7-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("orvanie.ofmpack");
    std::fs::write(&file, archive(&texts)).unwrap();
    let received = read(&file).unwrap();
    assert_eq!(received, texts);
    let pack = Pack::parse(&received).unwrap_or_else(|p| panic!("{p:#?}"));

    // what it says is in the world
    let mut sim = begin(&pack, 11);
    let w = sim.world();
    assert_eq!(w.packs[0].id, "orvanie");
    let clubs = pack.clubs.len();
    assert!(clubs > 20 && pack.players.len() > 10);
    for line in &pack.clubs {
        let club = &w.clubs[club_of(w, &line.club.name).index()];
        let stadium = &w.stadiums[club.stadium.index()];
        let wanted = line.club.capacity;
        assert!(
            wanted.is_none_or(|c| c == stadium.capacity),
            "{}",
            line.club.name
        );
    }
    for line in &pack.players {
        let team = w.senior_team(club_of(w, &line.club));
        let p = &line.player;
        let named = |id: &ofm_world::PersonId| {
            let there = &w.persons[id.index()];
            w.names.get(there.last_name) == p.last_name && there.birth == p.birth
        };
        assert_eq!(
            w.squad_at(team, w.meta.today).filter(named).count(),
            1,
            "{}",
            p.last_name
        );
    }

    // the same seed gives the same world, another one does not
    assert!(to_bytes(w) == to_bytes(begin(&pack, 11).world()));
    assert!(to_bytes(w) != to_bytes(begin(&pack, 12).world()));

    // a season, with its house rule: everybody plays everybody three times
    sim.advance_seasons(1);
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    let leagues = (0..w.editions.len())
        .map(ofm_world::EditionId::from_index)
        .filter(|e| {
            let edition = &w.editions[e.index()];
            let kind = w.competitions[edition.competition.index()].kind;
            let season = &w.seasons[edition.season.index()];
            kind == CompetitionKind::League && season.closed && !season.synthetic
        });
    let mut played = Vec::new();
    for league in leagues {
        let all = w.fixtures_of(league);
        assert!(all.iter().all(|f| w.fixtures[f.index()].score.is_some()));
        played.push(all.len());
    }
    assert_eq!(played, [12 * 11 / 2 * 3; 2]);

    // written and read again, then seen through its script, which changes nothing
    let game = folder.join("partie.ofm");
    save(w, &game).unwrap();
    let mut sim = Simulation::new(load(&game).unwrap());
    let before = to_bytes(sim.world());
    let mut plugins = Plugins::load(std::slice::from_ref(&pack));
    let menu = plugins.menu();
    assert_eq!(menu.len(), 1);
    // the new season has no goals yet: some matches first
    sim.advance_until(sim.world().meta.today.add_days(70));
    let now = to_bytes(sim.world());
    assert!(before != now);
    let view = plugins.view(&mut sim, Some(0), &menu[0].1);
    let scorers = view.each().into_iter().find_map(|b| match b {
        Block::Table(t) => Some(t.rows.len()),
        _ => None,
    });
    assert!(scorers.is_some_and(|n| n > 5), "{:?}", view.blocks);
    assert!(to_bytes(sim.world()) == now);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// People write what they like: a team without a goalkeeper and with thirty strikers still plays.
#[test]
fn a_squad_that_makes_no_sense_still_plays() {
    let mut texts = read(&repository("examples/orvanie")).expect("the example");
    let mut players = String::from("nation,club,first_name,last_name,birth,position\n");
    for i in 0..30 {
        let letter = char::from(b'A' + i % 26);
        players += &format!("ORV,Stade Isole,Joueur,Numéro {letter}{i},2000-01-01,striker\n");
    }
    texts.insert("players.csv".into(), players);
    let pack = Pack::parse(&texts).unwrap_or_else(|p| panic!("{p:#?}"));
    let mut sim = begin(&pack, 3);
    let w = sim.world();
    let team = w.senior_team(club_of(w, "Stade Isole"));
    let given = |w: &World, p: ofm_world::PersonId| {
        w.names
            .get(w.persons[p.index()].last_name)
            .starts_with("Numéro ")
    };
    let there: BTreeSet<_> = w
        .squad_at(team, w.meta.today)
        .filter(|p| given(w, *p))
        .collect();
    assert_eq!(there.len(), 30);
    sim.advance_until(w.meta.today.add_days(150));
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    let played = |f: &&ofm_world::FixtureId| w.fixtures[f.index()].score.is_some();
    assert!(w.fixtures_of_team(team).iter().filter(played).count() > 10);
}
