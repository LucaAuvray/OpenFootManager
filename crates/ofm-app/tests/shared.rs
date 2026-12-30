//! Two windows, one game.

mod common;

use std::time::{Duration, Instant};

use common::{Folder, begin, click, open, press, screen, settle};
use eframe::egui::Event;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ofm_app::App;
use ofm_view::view::Screen;

fn write(h: &mut Harness<App>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).focus();
    h.step();
    h.event(Event::Text(text.into()));
    h.step();
}

/// Until something said or done elsewhere has reached this window.
fn wait(h: &mut Harness<App>, what: &str, so: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !so(h.state()) {
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(2));
        h.step();
    }
    settle(h);
}

#[test]
fn two_windows_play_the_same_game() {
    let folders = [Folder::new("host"), Folder::new("guest")];
    let mut ada = open(&folders[0].0);
    begin(&mut ada);
    click(&mut ada, "Inviter");
    let invite = ada.state().head().unwrap().invite.clone();
    let mut invite = invite.expect("the door is open");
    invite.address = format!("127.0.0.1:{}", invite.address.rsplit_once(':').unwrap().1);
    assert!(ada.query_by_label("Copier").is_some());
    click(&mut ada, "Revenir à la partie");

    let mut bob = open(&folders[1].0);
    write(&mut bob, "Invitation", "192.168.1.20");
    assert!(
        bob.query_by_label_contains("invitation incomplète")
            .is_some()
    );
    drop(bob);
    let mut bob = open(&folders[1].0);
    write(&mut bob, "Invitation", &invite.to_string());
    assert_eq!(bob.query_all_by_label("Donnez votre nom").count(), 2);
    write(&mut bob, "Votre nom", "Bob Vent");
    click(&mut bob, "Rejoindre");
    assert_eq!(screen(&bob), Screen::Clubs(None));
    assert!(bob.query_by_label("Enregistrer").is_none());
    assert!(bob.query_by_label("Inviter").is_none());
    // the club of Ada says who leads it, and is not to be taken
    click(&mut bob, "Racing Mialditir");
    let take = bob.get_by_label("Prendre ce club");
    assert!(take.accesskit_node().is_disabled());
    click(&mut bob, "Retour");
    let clubs = bob.state().view().unwrap().links();
    let free = (clubs.into_iter()).find(|s| matches!(s, Screen::Club(c) if c.0 > 3));
    bob.state_mut().open(free.expect("a club"));
    settle(&mut bob);
    click(&mut bob, "Prendre ce club");
    let club = bob.state().head().unwrap().club.clone();
    wait(&mut ada, "Bob has a club", |a| {
        a.head().unwrap().others.iter().any(|o| o.club == club)
    });

    // each says he is done, and the days go by
    let date = |a: &App| a.head().unwrap().date.clone();
    let start = date(ada.state());
    click(&mut ada, "Continuer");
    assert_eq!(date(ada.state()), start);
    assert!(ada.query_by_label("On attend Bob Vent").is_some());
    assert!(ada.query_by_label("Reprendre").is_some());
    click(&mut bob, "Continuer");
    assert_ne!(date(bob.state()), start);
    let today = date(bob.state());
    wait(&mut ada, "the same day", |a| date(a) == today);

    // the host looks after the others
    click(&mut ada, "Inviter");
    click(&mut ada, "Libérer sa place");
    click(&mut ada, "Confirmer");
    wait(&mut bob, "his place is free", |b| b.head().is_none());
    assert!(bob.state().said()[0].text.contains("libéré votre place"));
    // the link is still there, and he comes back by it
    press(&mut bob, "Bob Vent en ligne");
    assert_eq!(bob.state().head().unwrap().club, club);
    click(&mut bob, "Quitter la partie");
    assert!(bob.state().head().is_none());
    click(&mut ada, "Ne plus partager");
    click(&mut ada, "Confirmer");
    assert!(ada.state().head().unwrap().others.is_empty());
    click(&mut ada, "Quitter la partie");
    press(&mut ada, "Ada Lune");
    assert_eq!(ada.state().head().unwrap().club, "Racing Mialditir");
}
