//! A foreign base becomes a content, by a file that says where each value comes from.

use std::path::{Path, PathBuf};

use ofm_content::{Pack, assemble, import};
use ofm_world::{Foot, GenParams, Position, WorldSize};

fn repository(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn adapter() -> String {
    let text = std::fs::read_to_string(repository("examples/import/adaptateur.toml")).unwrap();
    text.replace("\r\n", "\n") // as git may have written it
}

#[test]
fn a_foreign_base_becomes_a_content_that_loads() {
    let (source, data) = (repository("examples/import"), repository("data"));
    let made = import(&adapter(), &source, &data).unwrap_or_else(|p| panic!("{p:#?}"));
    let pack = Pack::parse(&made.files).unwrap();
    assert_eq!(pack.manifest.id, "base-importee");
    let clubs: Vec<_> = (pack.clubs.iter())
        .map(|l| {
            (
                l.division,
                l.club.name.as_str(),
                l.club.reputation,
                l.club.capacity,
            )
        })
        .collect();
    assert_eq!(
        clubs,
        [
            (1, "Rapid Tavel", Some(8150), Some(18_500)),
            (1, "Tavel Ouest", Some(6800), Some(9000)),
            (1, "Mirane FC", Some(7325), None),
            (2, "Coste-Blanche", Some(4850), Some(4200)),
        ]
    );
    let sarto = &pack.players[0];
    assert_eq!(sarto.club, "Rapid Tavel");
    let p = &sarto.player;
    assert_eq!(
        (p.first_name.as_str(), p.last_name.as_str()),
        ("Émile", "Sarto de Bray")
    );
    assert_eq!(p.birth.ymd(), (1998, 2, 14));
    assert_eq!(
        (p.position, p.level, p.foot),
        (Position::Striker, Some(172), Some(Foot::Right))
    );
    assert_eq!((pack.players.len(), pack.players[1].player.foot), (3, None));

    // what is left out is told, where it stands in the base
    let refused: Vec<String> = made.refused.iter().map(ToString::to_string).collect();
    for expected in [
        "joueurs.csv, ligne 5 : aucun club « Vieux Club »",
        "joueurs.csv, ligne 6 : position, « L » n'a pas de correspondance",
        "joueurs.csv, ligne 7 : birth, « 31/02/1999 » n'est pas une date DD/MM/YYYY",
    ] {
        assert!(
            refused.iter().any(|r| r.contains(expected)),
            "{expected}\n{refused:#?}"
        );
    }
    assert_eq!(refused.len(), 3, "{refused:#?}");

    let setup = assemble(&data, &[pack]).unwrap();
    let sim = setup
        .new_game(&GenParams::preset(WorldSize::Demo), 1)
        .unwrap();
    assert_eq!(sim.world().clubs.len(), 20);
}

#[test]
fn an_adapter_that_makes_no_sense_is_refused() {
    let (source, data) = (repository("examples/import"), repository("data"));
    for (from, to, expected) in [
        ("format = 1", "format = 3", "format 3"),
        (
            "\"equipes.csv\"\nonly",
            "\"../../PROVENANCE.md\"\nonly",
            "PROVENANCE.md",
        ),
        (
            "\"equipes.csv\"\nonly",
            "\"absent.csv\"\nonly",
            "absent.csv",
        ),
        (
            "column = \"nom\" }\ncity",
            "column = \"titre\" }\ncity",
            "titre",
        ),
        ("city = {", "town = {", "town"),
        ("name = { column = \"nom\" }", "name = { }", "name"),
        ("\"DD/MM/YYYY\"", "\"JJ/MM\"", "JJ/MM"),
        ("give = \"nom\"", "give = \"label\"", "label"),
        ("profile = \"compact\"", "profile = \"absent\"", "absent"),
        ("separator = \"|\"", "separator = \"||\"", "separator"),
        (
            "from = [0, 100], to = [4, 19]",
            "from = [5, 5], to = [4, 19]",
            "from",
        ),
    ] {
        assert!(adapter().contains(from), "{from}");
        let problems = import(&adapter().replacen(from, to, 1), &source, &data)
            .err()
            .unwrap_or_else(|| panic!("{to} accepté"));
        let told = problems.iter().any(|p| p.to_string().contains(expected));
        assert!(told, "{expected}\n{problems:#?}");
    }
}
