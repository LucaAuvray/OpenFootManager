//! The window, driven by clicks and keys only.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ofm_app::App;
use ofm_view::view::Screen;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let name = format!("ofm-window-{name}-{}", std::process::id());
        Folder(std::env::temp_dir().join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(saves: &Path) -> Harness<'static, App> {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let saves = saves.to_path_buf();
    let size = vec2(1360.0, 860.0);
    let harness = Harness::builder().with_size(size);
    let mut h = harness.build_eframe(|cc| App::new(&cc.egui_ctx, data, saves));
    settle(&mut h);
    h
}

/// Until the simulation has answered and the screen is drawn.
fn settle(h: &mut Harness<App>) {
    let start = Instant::now();
    (0..2).for_each(|_| h.step());
    while h.state().busy() {
        assert!(start.elapsed() < Duration::from_secs(120), "no answer");
        std::thread::sleep(Duration::from_millis(1));
        h.step();
    }
    (0..3).for_each(|_| h.step());
}

fn click(h: &mut Harness<App>, label: &str) {
    h.get_by_label(label).click();
    settle(h);
}

/// A button whose name is also written elsewhere.
fn press(h: &mut Harness<App>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    settle(h);
}

fn screen(h: &Harness<App>) -> Screen {
    h.state().view().expect("a screen").screen.clone()
}

/// A new small world, and its first club taken.
fn begin(h: &mut Harness<App>) {
    for (field, text) in [("Votre nom", "Ada Lune"), ("Graine", "7")] {
        let field = |h: &Harness<App>| h.get_by_role_and_label(Role::TextInput, field).focus();
        field(h);
        h.step();
        h.event(Event::Text(text.into()));
        h.step();
    }
    h.get_by_role_and_label(Role::ComboBox, "Monde").click();
    settle(h);
    click(h, "Petit");
    click(h, "Commencer");
    assert_eq!(screen(h), Screen::Clubs(None));
    click(h, "Racing Mialditir");
    click(h, "Prendre ce club");
}

#[test]
fn a_game_begins_goes_on_and_is_found_again() {
    let folder = Folder::new("begin");
    let mut h = open(&folder.0);
    begin(&mut h);
    assert_eq!(screen(&h), Screen::News(None));
    assert_eq!(h.state().head().unwrap().club, "Racing Mialditir");

    // Space goes on until the first match, whose line-up is shown before it is played
    h.key_press(Key::Space);
    settle(&mut h);
    while !h.state().head().unwrap().match_day {
        click(&mut h, "Continuer");
    }
    assert_eq!(screen(&h), Screen::Tactics);
    let today = h.state().head().unwrap().date.clone();
    click(&mut h, "Jouer le match");
    assert_eq!(screen(&h), Screen::Live(0));
    click(&mut h, "Fin du match");
    assert!(matches!(screen(&h), Screen::Match(_)), "{:?}", screen(&h));
    click(&mut h, "Retour");
    assert_eq!(screen(&h), Screen::Live(0));
    click(&mut h, "Retour");
    assert_eq!(screen(&h), Screen::Tactics);
    click(&mut h, "Suivant");
    click(&mut h, "Suivant");
    assert!(matches!(screen(&h), Screen::Match(_)));

    // closing the window writes the game
    let date = h.state().head().unwrap().date.clone();
    assert_ne!(date, today);
    drop(h);
    let mut h = open(&folder.0);
    click(&mut h, "Ada Lune");
    assert_eq!(h.state().head().unwrap().date, date);
    assert_eq!(h.state().head().unwrap().club, "Racing Mialditir");
}

#[test]
fn a_player_is_changed_from_the_pitch() {
    let folder = Folder::new("pitch");
    let mut h = open(&folder.0);
    begin(&mut h);
    click(&mut h, "Continuer");
    press(&mut h, "Tactique");
    let keeper = |h: &Harness<App>| {
        let node = h.get_by_label_contains("GB · Gardien : ");
        node.accesskit_node().label().expect("a label")
    };
    let before = keeper(&h);
    h.get_by_label(&before).click();
    settle(&mut h);
    h.get_by_role_and_label(Role::ComboBox, "Joueur").click();
    settle(&mut h);
    let other = {
        let names = h.get_all_by_label_contains("(GB, ");
        let mut names = names.filter_map(|n| n.accesskit_node().label());
        names.next_back().expect("another goalkeeper")
    };
    click(&mut h, &other);
    assert_ne!(keeper(&h), before, "chosen: {other}");
}

/// Lets the film run until it stops by itself, or for so many frames.
fn run(h: &mut Harness<App>, frames: usize) {
    for _ in 0..frames {
        h.step();
        if h.query_by_label("Pause").is_none() {
            break;
        }
    }
    settle(h);
}

#[test]
fn a_match_is_led_from_the_window() {
    let folder = Folder::new("live");
    let mut h = open(&folder.0);
    begin(&mut h);
    while !h.state().head().unwrap().match_day {
        click(&mut h, "Continuer");
    }
    click(&mut h, "Jouer le match");

    // nothing can be asked for while the film runs: it stops by itself at half-time at the latest
    click(&mut h, "×60");
    h.key_press(Key::Space);
    h.step();
    h.step();
    assert!(h.query_by_label("Pause").is_some());
    assert!(h.query_by_label("Sur le banc").is_none());
    run(&mut h, 20_000);
    let Screen::Live(stopped) = screen(&h) else {
        panic!("{:?}", screen(&h));
    };
    assert!(stopped > 0 && h.query_by_label("Sur le banc").is_some());

    // a change from the pitch
    let striker = |h: &Harness<App>| {
        let node = h
            .get_all_by_label_contains("BU : ")
            .next()
            .expect("a striker");
        node.accesskit_node().label().expect("a label")
    };
    let off = striker(&h);
    h.get_by_label(&off).click();
    settle(&mut h);
    h.get_by_role_and_label(Role::ComboBox, "Remplacer par")
        .click();
    settle(&mut h);
    let on = {
        let names = h.get_all_by_label_contains("(BU, ");
        let mut names = names.filter_map(|n| n.accesskit_node().label());
        names.next_back().expect("a striker on the bench")
    };
    press(&mut h, &on);
    assert_eq!(screen(&h), Screen::Live(stopped));
    assert!(h.query_by_label_contains("remplace ").is_some());

    // the film goes on from where it stood, to the end; the history keeps one page for the match
    click(&mut h, "Voir la suite");
    while h.query_by_label("Match terminé").is_none() {
        run(&mut h, 20_000);
        if let Some(on) = h.query_by_label("Voir la suite") {
            on.click();
            h.step();
        }
    }
    settle(&mut h);
    let Screen::Live(end) = screen(&h) else {
        panic!("{:?}", screen(&h));
    };
    assert!(end > stopped && h.query_by_label("Coup de sifflet final").is_some());
    click(&mut h, "Fin du match");
    let on = on.split(" (").next().unwrap();
    let on = on.rsplit(' ').next().unwrap();
    assert!(
        h.query_all_by_label_contains(&format!("{on} "))
            .next()
            .is_some(),
        "{on}"
    );
    click(&mut h, "Retour");
    click(&mut h, "Retour");
    assert_eq!(screen(&h), Screen::Tactics);
}

#[test]
fn the_points_of_a_table_stay_in_the_window() {
    let folder = Folder::new("table");
    let mut h = open(&folder.0);
    begin(&mut h);
    click(&mut h, "Continuer");
    press(&mut h, "Club");
    let league = h.get_all_by_label_contains("Nivare Division 1").next();
    league.expect("the league").click();
    settle(&mut h);
    let points = h.get_by_label("Pts").rect();
    assert!(points.right() < 760.0, "{points:?}");
}
