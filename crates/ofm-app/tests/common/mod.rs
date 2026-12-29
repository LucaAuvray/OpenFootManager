//! A window without a screen, and hands to click in it.
#![allow(dead_code)] // each test binary uses its share

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ofm_app::App;
use ofm_view::view::Screen;

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let name = format!("ofm-window-{name}-{}", std::process::id());
        Folder(std::env::temp_dir().join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn open(saves: &Path) -> Harness<'static, App> {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let saves = saves.to_path_buf();
    let size = vec2(1360.0, 860.0);
    let harness = Harness::builder().with_size(size);
    let mut h = harness.build_eframe(|cc| App::new(&cc.egui_ctx, data, saves));
    settle(&mut h);
    h
}

/// Until the simulation has answered and the screen is drawn.
pub fn settle(h: &mut Harness<App>) {
    let start = Instant::now();
    (0..2).for_each(|_| h.step());
    while h.state().busy() {
        assert!(start.elapsed() < Duration::from_secs(120), "no answer");
        std::thread::sleep(Duration::from_millis(1));
        h.step();
    }
    (0..3).for_each(|_| h.step());
}

pub fn click(h: &mut Harness<App>, label: &str) {
    h.get_by_label(label).click();
    settle(h);
}

/// A button whose name is also written elsewhere.
pub fn press(h: &mut Harness<App>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    settle(h);
}

pub fn screen(h: &Harness<App>) -> Screen {
    h.state().view().expect("a screen").screen.clone()
}

/// A new small world, and its first club taken.
pub fn begin(h: &mut Harness<App>) {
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
