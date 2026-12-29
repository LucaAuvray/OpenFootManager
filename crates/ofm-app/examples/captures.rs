//! Pictures of the screens, drawn without a window: `captures <folder> [days]`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::vec2;
use egui_kittest::Harness;
use ofm_app::App;
use ofm_app::desk::Order;
use ofm_sim::Intent;
use ofm_view::view::{Block, Screen};
use ofm_world::{ClubId, WorldSize};

fn settle(h: &mut Harness<App>) {
    while h.state().busy() {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    (0..4).for_each(|_| h.step());
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder: PathBuf = args.next().expect("a folder").into();
    let days: usize = args
        .next()
        .map_or(1, |d| d.parse().expect("a number of days"));
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let saves = folder.join("saves");
    let mut h = Harness::builder()
        .with_size(vec2(1360.0, 860.0))
        .wgpu()
        .build_eframe(|cc| App::new(&cc.egui_ctx, data, saves.clone()));
    let shoot = |h: &mut Harness<App>, name: &str| {
        let image = h.render().expect("a picture");
        image
            .save(folder.join(format!("{name}.png")))
            .expect("the picture is written");
    };
    h.step();
    shoot(&mut h, "accueil");
    let file = saves.join("capture.ofm");
    h.state_mut().order(Order::New {
        size: WorldSize::Demo,
        seed: 7,
        file,
    });
    settle(&mut h);
    shoot(&mut h, "clubs");
    h.state_mut()
        .order(Order::Take(ClubId(3), "Ada Lune".into()));
    settle(&mut h);
    for _ in 0..days {
        h.state_mut().order(Order::Continue);
        settle(&mut h);
    }
    h.state_mut()
        .order(Order::Send(Box::new(Intent::Recruit(true))));
    settle(&mut h);
    shoot(&mut h, "arret");
    let club = ClubId(3);
    let mut screens = vec![
        ("actualites", Screen::News(None)),
        ("effectif", Screen::Squad(club)),
        ("tactique", Screen::Tactics),
        ("entrainement", Screen::Training),
        ("vestiaire", Screen::Room),
        ("calendrier", Screen::Fixtures(club)),
        ("competitions", Screen::Competitions),
        ("transferts", Screen::Market),
        ("finances", Screen::Finances(club)),
        ("club", Screen::Club(club)),
        ("staff", Screen::Staff(club)),
        ("presse", Screen::Press),
        ("direction", Screen::Board),
        ("recherche", Screen::Search(Default::default())),
    ];
    h.state_mut().open(Screen::Squad(club));
    settle(&mut h);
    let links = h.state().view().expect("a screen").links();
    let own = links
        .iter()
        .find(|s| matches!(s, Screen::Player(_)))
        .cloned();
    h.state_mut().open(Screen::Search(Default::default()));
    settle(&mut h);
    let links = h.state().view().expect("a screen").links();
    let other = links
        .iter()
        .rfind(|s| matches!(s, Screen::Player(_)))
        .cloned();
    h.state_mut().open(Screen::Club(club));
    settle(&mut h);
    let links = h.state().view().expect("a screen").links();
    let league = links
        .iter()
        .find(|s| matches!(s, Screen::Edition(_)))
        .cloned();
    screens.extend(own.map(|s| ("joueur", s)));
    screens.extend(other.map(|s| ("joueur-ailleurs", s)));
    screens.extend(league.map(|s| ("championnat", s)));
    h.state_mut().open(Screen::Fixtures(club));
    settle(&mut h);
    let played = h
        .state()
        .view()
        .expect("a screen")
        .each()
        .into_iter()
        .find_map(|b| match b {
            Block::Table(t) => (t.rows.iter().rev().find(|r| r[3].text != "à jouer"))
                .and_then(|r| r[3].open.clone()),
            _ => None,
        });
    screens.extend(played.map(|s| ("match", s)));
    for (name, screen) in screens {
        h.state_mut().open(screen);
        settle(&mut h);
        shoot(&mut h, name);
    }
    // his next match, seen from the bench after an hour
    while !h.state().head().expect("a game").match_day {
        h.state_mut().order(Order::Continue);
        settle(&mut h);
    }
    while !matches!(h.state().view().expect("a screen").screen, Screen::Live(_)) {
        h.state_mut().order(Order::Continue);
        settle(&mut h);
    }
    h.state_mut().open(Screen::Tactics);
    settle(&mut h);
    h.state_mut().open(Screen::Live(7600));
    settle(&mut h);
    shoot(&mut h, "direct");
}
