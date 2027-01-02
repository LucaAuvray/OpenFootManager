//! A season in a nation given by a content, division sizes included.

use std::path::Path;

use ofm_core::Date;
use ofm_rules::RuleSet;
use ofm_sim::{NewGameError, new_game_with};
use ofm_world::content::{ClubContent, Content, DivisionContent, NationContent};
use ofm_world::{CompetitionKind, GenParams, WorldSize, from_bytes, to_bytes};

fn rules() -> RuleSet {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    RuleSet::load_dir(&data).unwrap()
}

fn nation(profile: &str, sizes: &[u32]) -> Content {
    let at = rules().profiles.iter().position(|p| p.name == profile);
    let division = |(i, &clubs): (usize, &u32)| DivisionContent {
        name: format!("Division {i}"),
        clubs,
        given: vec![ClubContent {
            name: format!("Étoile {i}"),
            ..ClubContent::default()
        }],
        fixtures: Vec::new(),
    };
    Content {
        nations: vec![NationContent {
            code: *b"ORV",
            name: "Orvanie".into(),
            profile: at.unwrap() as u16,
            calendar: 0,
            strength: None,
            first_names: Vec::new(),
            last_names: Vec::new(),
            cup: None,
            supercup: None,
            league_cup: None,
            stadium: None,

            supercup_stadium: None,

            league_cup_stadium: None,

            transfers_from: None,
            performance_place: false,
            divisions: sizes.iter().enumerate().map(division).collect(),
        }],
        ..Content::default()
    }
}

#[test]
fn a_given_nation_plays_its_season_in_its_own_divisions() {
    let params = GenParams::preset(WorldSize::Demo);
    let play = || {
        let content = nation("compact", &[10, 14, 12]);
        let mut sim = new_game_with(&params, rules(), &content, 7).unwrap();
        sim.advance_until(Date::from_ymd(2027, 7, 5).unwrap());
        sim.into_world()
    };
    let w = play();
    assert_eq!(w.validate(), Ok(()));
    let league = |e: &&ofm_world::Edition| {
        let kind = w.competitions[e.competition.index()].kind;
        kind == CompetitionKind::League && w.seasons[e.season.index()].start > params.start
    };
    let next: Vec<usize> = (w.editions.iter().enumerate())
        .filter(|(_, e)| league(e))
        .map(|(i, _)| w.entries_of(ofm_world::EditionId::from_index(i)).len())
        .collect();
    assert_eq!(
        next,
        [10, 14, 12],
        "les tailles tiennent d'une saison à l'autre"
    );
    let bytes = to_bytes(&w);
    assert_eq!(bytes, to_bytes(&play()));
    assert_eq!(from_bytes(&bytes).unwrap(), w);
}

#[test]
fn divisions_that_cannot_hold_are_refused_with_their_nation() {
    let params = GenParams::preset(WorldSize::Demo);
    for (sizes, said) in [
        (&[60, 12][..], "division 1"),
        (&[12, 1], "division 2"),
        (&[12, 2], "siège de barrage 3"),
    ] {
        let e = new_game_with(&params, rules(), &nation("compact", sizes), 7).err();
        let e = e.unwrap_or_else(|| panic!("{sizes:?} accepté"));
        assert!(matches!(&e, NewGameError::Nation { nation, .. } if nation == "Orvanie"));
        assert!(e.to_string().contains(said), "{sizes:?} : {e}");
    }
}
