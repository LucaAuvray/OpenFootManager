//! Community contents in the window: chosen for a game, seen in it, and made in the workshop.

mod common;

use common::{Folder, click, open, press, screen, settle};
use eframe::egui::Event;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ofm_app::App;
use ofm_content::{Files, archive, find, read, write_dir};
use ofm_view::view::{Block, Screen};
use std::path::{Path, PathBuf};

fn example() -> Files {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orvanie");
    read(&folder).unwrap()
}

/// Where the contents of a player are.
fn contents(folder: &Folder) -> PathBuf {
    folder.0.join("contenus")
}

fn write(h: &mut Harness<App>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).focus();
    h.step();
    h.event(Event::Text(text.into()));
    h.step();
}

fn begin(h: &mut Harness<App>) {
    write(h, "Votre nom", "Ada Lune");
    write(h, "Graine", "7");
    h.get_by_role_and_label(Role::ComboBox, "Monde").click();
    settle(h);
    click(h, "Petit");
    click(h, "Commencer");
}

#[test]
fn a_game_is_played_with_a_content_and_its_screens() {
    let folder = Folder::new("content");
    write_dir(
        &contents(&folder).join("orvanie"),
        &Files::new(),
        &example(),
    )
    .unwrap();
    let mut h = open(&folder.0);
    click(&mut h, "Orvanie 1.0");
    begin(&mut h);
    assert_eq!(screen(&h), Screen::Clubs(None));
    click(&mut h, "Marine de Port-Orvan");
    click(&mut h, "Prendre ce club");
    for _ in 0..12 {
        let head = h.state().head().unwrap();
        let next = match (head.match_day, screen(&h)) {
            (true, Screen::Live(_)) => "Fin du match",
            (true, _) => "Jouer le match",
            (false, _) => "Continuer",
        };
        click(&mut h, next);
    }
    press(&mut h, "Course aux buts");
    assert!(matches!(screen(&h), Screen::Plugin { .. }));
    let view = h.state().view().unwrap().clone();
    assert_eq!(
        (view.title.as_str(), view.note.as_str()),
        ("Course aux buts", "Orvanie")
    );
    assert!(
        view.each()
            .iter()
            .any(|b| matches!(b, Block::Table(t) if !t.rows.is_empty()))
    );
    h.get_by_label("Ligue des Caps, Orvanie").scroll_to_me();
    settle(&mut h);
    click(&mut h, "Ligue des Caps, Orvanie");
    let Screen::Plugin { arg, .. } = screen(&h) else {
        panic!("{:?}", screen(&h));
    };
    assert!(!arg.is_empty());
    click(&mut h, "Retour");
    assert_eq!(screen(&h), view.screen);

    // the game goes on without the content it was made with
    drop(h);
    std::fs::remove_dir_all(contents(&folder)).unwrap();
    let mut h = open(&folder.0);
    click(&mut h, "Ada Lune");
    assert_eq!(h.state().head().unwrap().club, "Marine de Port-Orvan");
    assert!(h.query_by_label("Course aux buts").is_none());
}

#[test]
fn a_broken_content_is_told_and_cannot_be_chosen() {
    let folder = Folder::new("broken");
    let mut files = example();
    files.insert(
        "clubs.csv".into(),
        "nation,division,name\nORV,9,Loin\n".into(),
    );
    files.remove("players.csv");
    write_dir(&contents(&folder).join("a"), &Files::new(), &files).unwrap();
    files.insert(
        "clubs.csv".into(),
        "nation,division,name\nORV,x,Loin\n".into(),
    );
    write_dir(&contents(&folder).join("b"), &Files::new(), &files).unwrap();
    let mut h = open(&folder.0);
    // wrong by itself: told at once
    assert!(
        h.query_by_label_contains("clubs.csv, ligne 2 : colonne division")
            .is_some()
    );
    // wrong with the rules of the game: told when it is asked for, and no game begins
    click(&mut h, "Orvanie 1.0");
    begin(&mut h);
    assert!(h.state().view().is_none());
    assert!(
        h.query_by_label_contains("ORV n'a pas de division 9")
            .is_some()
    );
}

#[test]
fn a_content_is_made_in_the_workshop_then_played() {
    let folder = Folder::new("workshop");
    let mut h = open(&folder.0);
    click(&mut h, "Ouvrir l'atelier");
    write(&mut h, "Nouveau contenu", "Écume");
    click(&mut h, "Créer");
    press(&mut h, "Pays");
    click(&mut h, "Ajouter un pays");
    write(&mut h, "Nom", "Écumie");
    write(&mut h, "Code", "ECU");
    press(&mut h, "Clubs");
    click(&mut h, "Ajouter un club");
    write(&mut h, "Nom", "Embruns FC");
    press(&mut h, "Joueurs");
    click(&mut h, "Ajouter un joueur");
    for (field, text) in [
        ("Prénom", "Ada"),
        ("Nom", "Brisant"),
        ("Naissance", "2001-02-30"),
    ] {
        write(&mut h, field, text);
    }
    h.get_by_role_and_label(Role::ComboBox, "Poste").click();
    settle(&mut h);
    click(&mut h, "Buteur");
    click(&mut h, "Vérifier");
    assert!(
        h.query_by_label_contains("players.csv, ligne 2 : colonne birth")
            .is_some()
    );
    h.get_by_role_and_label(Role::TextInput, "Naissance")
        .focus();
    h.step();
    h.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::A);
    write(&mut h, "Naissance", "2001-02-20");
    click(&mut h, "Vérifier");
    assert!(
        h.query_by_label("Aucune erreur : le contenu est prêt à jouer")
            .is_some()
    );
    click(&mut h, "Enregistrer");
    click(&mut h, "Partager");
    click(&mut h, "Fermer le contenu");
    click(&mut h, "Quitter l'atelier");

    let found = find(&contents(&folder));
    assert_eq!(found.len(), 1);
    let pack = found[0].pack.as_ref().unwrap();
    assert_eq!((pack.clubs.len(), pack.players.len()), (1, 1));
    let shared = find(&contents(&folder).join("partage"));
    assert!(shared[0].pack.is_ok());

    click(&mut h, "Écume 1.0");
    begin(&mut h);
    click(&mut h, "Embruns FC");
    click(&mut h, "Prendre ce club");
    click(&mut h, "Continuer");
    // in the menu, and on the page of the club
    let squad = h.get_all_by_role_and_label(Role::Button, "Effectif").next();
    squad.expect("the menu").click();
    settle(&mut h);
    assert!(h.query_by_label("Ada Brisant").is_some());
}

#[test]
fn the_workshop_loses_nothing() {
    let folder = Folder::new("nothing-lost");
    let home = contents(&folder).join("orvanie");
    write_dir(&home, &Files::new(), &example()).unwrap();
    let mut h = open(&folder.0);
    click(&mut h, "Ouvrir l'atelier");
    click(&mut h, "Modifier Orvanie");
    write(&mut h, "Auteurs", "Zoé, ");
    // left without saving: asked first
    click(&mut h, "Fermer le contenu");
    assert!(h.query_by_label_contains("n'est pas enregistré").is_some());
    click(&mut h, "Continuer à modifier");
    // changed by another program meanwhile: refused, and the file of the other stays
    std::fs::write(home.join("pack.toml"), "autre chose").unwrap();
    click(&mut h, "Enregistrer");
    assert!(
        h.query_by_label_contains("a changé depuis sa lecture")
            .is_some()
    );
    assert_eq!(
        std::fs::read_to_string(home.join("pack.toml")).unwrap(),
        "autre chose"
    );
    click(&mut h, "Fermer le contenu");
    click(&mut h, "Abandonner les changements");
    // unreadable now: told, not opened
    assert!(h.query_by_label_contains("pack.toml").is_some());
    assert!(h.query_by_label("Modifier Orvanie").is_none());
}

#[test]
fn a_content_unpacked_beside_its_file_is_one_content() {
    let folder = Folder::new("twice");
    std::fs::create_dir_all(contents(&folder)).unwrap();
    let file = contents(&folder).join("Orvanie v1.ofmpack");
    std::fs::write(&file, archive(&example())).unwrap();
    let mut h = open(&folder.0);
    click(&mut h, "Ouvrir l'atelier");
    click(&mut h, "Déballer Orvanie");
    assert!(contents(&folder).join("orvanie-v1/pack.toml").is_file());
    click(&mut h, "Quitter l'atelier");
    click(&mut h, "Orvanie 1.0"); // there is only one
    begin(&mut h);
    assert_eq!(screen(&h), Screen::Clubs(None));
}
