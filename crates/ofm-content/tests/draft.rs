//! A content being edited, and the contents of a folder.

use std::fs;
use std::path::{Path, PathBuf};

use ofm_content::{DivisionFile, Draft, Files, NationFile, archive, find, read, write_dir};

fn repository(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let name = format!("ofm-draft-{name}-{}", std::process::id());
        let folder = Folder(std::env::temp_dir().join(name));
        fs::create_dir_all(&folder.0).unwrap();
        folder
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn example() -> Files {
    read(&repository("examples/orvanie")).unwrap()
}

#[test]
fn what_is_not_touched_is_written_as_it_was() {
    let (before, data) = (example(), repository("data"));
    let mut draft = Draft::open(before.clone()).unwrap();
    assert_eq!(draft.files(), before, "comments and all");
    assert_eq!(draft.check(&data), []);

    let row = (0..draft.clubs.rows.len()).find(|r| draft.clubs.get(*r, "name") == "Stade Isole");
    draft.clubs.set(row.unwrap(), "capacity", "7300");
    draft.players.set(0, "shooting", "12"); // a column the file did not have
    let after = draft.files();
    let changed: Vec<&String> = after
        .iter()
        .filter(|(p, t)| before[*p] != **t)
        .map(|c| c.0)
        .collect();
    assert_eq!(changed, ["clubs.csv", "players.csv"]);
    assert!(after["clubs.csv"].contains("Stade Isole,Isole,35000,Le Passage,7300,"));
    let mut again = Draft::open(after).unwrap();
    assert_eq!(again.players.get(0, "shooting"), "12");
    assert_eq!(again.players.get(1, "shooting"), "");
    assert_eq!(again.check(&data), []);

    // mistakes are told, not refused: they are put right here
    again.players.set(0, "birth", "hier");
    let problems = again.check(&data);
    assert!(
        problems[0]
            .to_string()
            .contains("players.csv, ligne 2 : colonne birth"),
        "{problems:?}"
    );
    again.nations[0].1.name = String::new();
    assert!(!again.check(&data).is_empty());
}

#[test]
fn a_content_begun_from_nothing_is_soon_playable() {
    let (folder, data) = (Folder::new("new"), repository("data"));
    let mut draft = Draft::new("Côte d'Écume !");
    assert_eq!(draft.manifest.id, "cote-d-ecume");
    assert_eq!(draft.check(&data), [], "an empty content changes nothing");
    draft.nations.push((
        "nations/ecu.toml".into(),
        NationFile {
            code: "ECU".into(),
            name: "Écume".into(),
            profile: "compact".into(),
            calendar: "autumn-spring-break".into(),
            first_names: vec!["Aldo".into(), String::new()],
            divisions: vec![DivisionFile {
                name: "Division Une".into(),
                clubs: 10,
            }],
            ..NationFile::default()
        },
    ));
    let row = draft.clubs.add();
    for (column, value) in [("nation", "ECU"), ("division", "1"), ("name", "Écume, FC")] {
        draft.clubs.set(row, column, value);
    }
    assert_eq!(draft.check(&data), []);
    let home = folder.0.join("ecume");
    draft.save(&home).unwrap();
    let back = Draft::open(read(&home).unwrap()).unwrap();
    assert_eq!(back.clubs.get(0, "name"), "Écume, FC");
    assert_eq!(back.nations[0].1.first_names, ["Aldo"], "empty lines go");
    assert!(!home.join("players.csv").exists());

    // saved again after a change, then over somebody else's
    draft.clubs.rows.clear();
    draft.save(&home).unwrap();
    assert!(!home.join("clubs.csv").exists());
    fs::write(home.join("pack.toml"), "à quelqu'un d'autre").unwrap();
    draft.manifest.version = "2".into();
    let refused = draft.save(&home).unwrap_err();
    assert!(refused.to_string().contains("a changé"), "{refused}");
}

#[test]
fn a_content_that_cannot_be_shown_is_not_opened() {
    let mut files = example();
    files.insert("nations/orvanie.toml".into(), "code = 3".into());
    files.insert("pack.toml".into(), "id = ".into());
    let problems = Draft::open(files).unwrap_err();
    assert_eq!(problems.len(), 2, "{problems:?}");
}

#[test]
fn the_contents_of_a_folder_are_found() {
    let folder = Folder::new("find");
    assert!(find(&folder.0.join("absent")).is_empty());
    fs::write(folder.0.join("a.ofmpack"), archive(&example())).unwrap();
    write_dir(&folder.0.join("b"), &Files::new(), &example()).unwrap();
    fs::create_dir_all(folder.0.join("c")).unwrap(); // not a content
    fs::create_dir_all(folder.0.join("d")).unwrap();
    fs::write(folder.0.join("d/pack.toml"), "format = 1").unwrap();
    fs::write(folder.0.join("notes.txt"), "rien").unwrap();
    let found = find(&folder.0);
    let names: Vec<(String, bool)> = (found.iter())
        .map(|f| {
            (
                f.path.file_name().unwrap().to_string_lossy().into_owned(),
                f.pack.is_ok(),
            )
        })
        .collect();
    let expected = [("b", true), ("d", false), ("a.ofmpack", true)];
    assert_eq!(
        names,
        expected.map(|(n, ok)| (n.to_owned(), ok)),
        "folders first"
    );
}

/// A disk that fills up halfway leaves some files written: saving again goes on from there.
#[test]
fn a_save_cut_short_can_be_done_again() {
    let folder = Folder::new("cut");
    let home = folder.0.join("orvanie");
    let before = example();
    write_dir(&home, &Files::new(), &before).unwrap();
    let mut draft = Draft::open(read(&home).unwrap()).unwrap();
    draft.clubs.set(0, "capacity", "20000");
    draft.players.set(0, "height", "190");
    fs::write(home.join("clubs.csv"), &draft.files()["clubs.csv"]).unwrap();
    draft.save(&home).unwrap();
    assert_eq!(read(&home).unwrap(), draft.files());
}
