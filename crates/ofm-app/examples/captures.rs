//! Pictures of the screens, drawn without a window: `captures <folder> [days] [game]`. With a game of eight nations
//! or more, those about the nations of that game only.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::accesskit::Role;
use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ofm_app::App;
use ofm_play::{Ask, Desk, Order};
use ofm_rules::Position;
use ofm_sim::Intent;
use ofm_view::view::{Block, Screen};
use ofm_world::{Brief, ClubId, CompetitionId, WorldSize};

fn settle(h: &mut Harness<App>) {
    while h.state().busy() {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    (0..4).for_each(|_| h.step());
}

fn click(h: &mut Harness<App>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    (0..4).for_each(|_| h.step());
    settle(h);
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
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orvanie");
    let example = ofm_content::read(&example).expect("the example");
    let home = saves.join("contenus/orvanie");
    let _ = ofm_content::write_dir(&home, &ofm_content::Files::new(), &example); // there already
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
    if let Some(game) = args.next() {
        return nations(&mut h, game.into(), &shoot);
    }
    shoot(&mut h, "accueil");
    click(&mut h, "Ouvrir l'atelier");
    shoot(&mut h, "atelier");
    click(&mut h, "Modifier Orvanie");
    for (i, tab) in ["Contenu", "Pays", "Clubs", "Joueurs", "Règles", "Greffons"]
        .into_iter()
        .enumerate()
    {
        click(&mut h, tab);
        shoot(&mut h, &format!("atelier-{}", i + 1));
    }
    click(&mut h, "Vérifier");
    click(&mut h, "Fermer le contenu");
    click(&mut h, "Quitter l'atelier");
    let file = saves.join("capture.ofm");
    h.state_mut().order(Order::New {
        size: WorldSize::Demo,
        seed: 7,
        file,
        contents: Vec::new(),
    });
    settle(&mut h);
    shoot(&mut h, "clubs");
    h.state_mut()
        .order(Order::Ask(Ask::Take(ClubId(3), "Ada Lune".into())));
    settle(&mut h);
    for day in 0..days {
        h.state_mut().order(Order::Ask(Ask::Continue));
        settle(&mut h);
        if day > 0 {
            continue;
        }
        // in charge from now on: the scouts leave
        let abroad = Brief {
            competition: CompetitionId(9),
            position: Some(Position::Winger),
            age: Some(23),
            weeks: 4,
        };
        let wide = Brief {
            competition: CompetitionId(0),
            position: None,
            age: Some(21),
            weeks: 16,
        };
        for brief in [abroad, wide] {
            h.state_mut()
                .order(Order::Ask(Ask::Send(Box::new(Intent::Scout(brief)))));
            settle(&mut h);
        }
        h.state_mut().open(Screen::Search(Default::default()));
        settle(&mut h);
        let links = h.state().view().expect("a screen").links();
        let players = links.iter().filter_map(|s| match s {
            Screen::Player(p) => Some(*p),
            _ => None,
        });
        for person in players.skip(20).step_by(15).take(6) {
            h.state_mut()
                .order(Order::Ask(Ask::Send(Box::new(Intent::Follow(person)))));
            settle(&mut h);
        }
    }
    h.state_mut()
        .order(Order::Ask(Ask::Send(Box::new(Intent::Recruit(true)))));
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
        ("recruteurs", Screen::Scouts(None)),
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
        h.state_mut().order(Order::Ask(Ask::Continue));
        settle(&mut h);
    }
    while !matches!(h.state().view().expect("a screen").screen, Screen::Live(_)) {
        h.state_mut().order(Order::Ask(Ask::Continue));
        settle(&mut h);
    }
    h.state_mut().open(Screen::Tactics);
    settle(&mut h);
    h.state_mut().open(Screen::Live(7600));
    settle(&mut h);
    shoot(&mut h, "direct");
    shared(&mut h, &shoot);
}

/// What is only seen in a world whose nations play.
fn nations(h: &mut Harness<App>, game: PathBuf, shoot: &dyn Fn(&mut Harness<App>, &str)) {
    h.state_mut().order(Order::Load(game));
    settle(h);
    let mut show = |screen: Screen, name: &str| {
        h.state_mut().open(screen);
        settle(h);
        shoot(h, name);
        h.state().view().expect("a screen").clone()
    };
    let v = show(Screen::Competitions, "nations-competitions");
    let of_nations = |s: &&Screen| matches!(s, Screen::Nation(_));
    let nation = v.links().iter().find(of_nations).cloned();
    let v = show(nation.expect("a nation"), "nations-selection");
    let first = |pick: fn(&&Screen) -> bool| v.links().iter().find(pick).cloned();
    let player = first(|s| matches!(s, Screen::Player(_)));
    let game = first(|s| matches!(s, Screen::Match(_)));
    let mut editions = v.links();
    editions.retain(|s| matches!(s, Screen::Edition(_)));
    let mut seen = Vec::new();
    show(player.expect("a player"), "nations-joueur");
    show(game.expect("a match"), "nations-match");
    for s in editions {
        if !seen.contains(&s) {
            show(s.clone(), &format!("nations-edition-{}", seen.len() + 1));
            seen.push(s);
        }
    }
}

/// The same game with someone else in it.
fn shared(h: &mut Harness<App>, shoot: &dyn Fn(&mut Harness<App>, &str)) {
    h.state_mut().open(Screen::News(None));
    settle(h);
    click(h, "Inviter");
    let head = h.state().head().expect("a game").clone();
    let mut invite = head.invite.expect("the door is open");
    let port = invite.address.rsplit_once(':').expect("a port").1;
    invite.address = format!("127.0.0.1:{port}");
    let folder = std::env::temp_dir().join(format!("ofm-captures-guest-{}", std::process::id()));
    let mut bob = Desk::open(PathBuf::new(), || ());
    let name = "Bob Vent".to_owned();
    let file = folder.join("bob.lien");
    bob.send(Order::Join { invite, name, file });
    while !bob.answers.recv().expect("the host answers").done {}
    bob.send(Order::Ask(Ask::Take(ClubId(8), String::new())));
    // both go on until the club is his, then Ada alone until she waits for him
    let start = Instant::now();
    let (mut asked, mut done, mut going) = (1, 0, false);
    loop {
        assert!(start.elapsed() < Duration::from_secs(60), "nobody goes on");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
        let head = h.state().head().expect("a game");
        let his = head.others.first().is_some_and(|o| o.club != "Sans club");
        let awaited = head.awaited().next().is_some();
        if his && head.going && awaited {
            break;
        }
        if !head.going && !h.state().busy() {
            h.state_mut().order(Order::Ask(Ask::Continue));
        }
        for answer in bob.answers.try_iter() {
            done += u32::from(answer.done);
            going = answer.head.map_or(going, |h| h.going);
        }
        if !his && !going && done == asked {
            bob.send(Order::Ask(Ask::Continue));
            asked += 1;
        }
    }
    settle(h);
    shoot(h, "partage");
    click(h, "Revenir à la partie");
    shoot(h, "attente");
    bob.close();
    let _ = std::fs::remove_dir_all(folder);
}
