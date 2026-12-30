//! A game shared over real connections.

mod common;

use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

use common::{Folder, Player, sharing};
use ofm_core::Date;
use ofm_play::{Ask, Invite, Key, Order, Sharing, State};
use ofm_sim::{Intent, Proposal};
use ofm_view::view::{Screen, Search};
use ofm_world::{ClubId, FixtureId, PersonId, load};

/// A host with a club, and a guest with another.
fn two(folder: &Folder) -> (Player, Player) {
    let mut host = Player::host(&folder.file("a.ofm"));
    host.club(ClubId(3), "Ada Lune");
    let invite = host.share();
    let mut guest = Player::join(&invite, "Bob Vent", &folder.file("b.lien"));
    assert!(!guest.closed, "{:?}", guest.said);
    assert_eq!(*guest.screen(), Screen::Clubs(None));
    guest.club(ClubId(8), "");
    (host, guest)
}

#[test]
fn a_guest_plays_in_the_game_of_the_host() {
    let folder = Folder::new("guest");
    let (mut host, mut guest) = two(&folder);
    assert!(host.head.own && host.head.invite.is_some());
    assert!(!guest.head.own && guest.head.invite.is_none());
    host.wait("Bob", |p| {
        (p.other()).is_some_and(|o| o.state == State::Playing && o.here && !o.club.is_empty())
    });
    let start = host.head.date.clone();
    host.ask(Ask::Continue);
    assert!(host.head.going && !host.head.running());
    guest.wait("Ada is done", |p| {
        p.other().is_some_and(|o| o.state == State::Done)
    });
    assert_eq!(guest.head.date, start);
    // the days go by once both are done, on both screens
    guest.ask(Ask::Continue);
    guest.wait("something happens", |p| {
        !p.head.running() && p.head.date != start
    });
    let date = guest.head.date.clone();
    host.wait("the same day", |p| p.head.date == date);
    // what he does is his own, and what is his alone stays so
    if !guest.head.going {
        guest.send(Intent::Recruit(true));
    }
    host.ask(Ask::Look(Screen::Market));
    guest.ask(Ask::Look(Screen::Squad(ClubId(8))));
    assert_eq!(*guest.screen(), Screen::Squad(ClubId(8)));
    assert_eq!(*host.screen(), Screen::Market);
    // a club led by someone is not to be taken
    assert!(!guest.ask(Ask::Take(ClubId(3), String::new()))[0].good);
    // what is not his to ask for
    guest.order(Order::Save);
    guest.order(Order::Free("Ada Lune".into()));
    guest.order(Order::Unshare);
    host.look();
    assert!(!host.closed && host.head.others.len() == 1);
}

#[test]
fn nobody_gets_in_by_a_door_that_is_not_his() {
    let folder = Folder::new("door");
    let (mut host, _guest) = two(&folder);
    let invite = host.head.invite.clone().unwrap();
    let port = invite.address.rsplit_once(':').unwrap().1.to_owned();
    let address = format!("127.0.0.1:{port}");
    let mut own = invite.clone();
    own.address = address.clone();
    let refused = |invite, name: &str, why: &str| {
        let p = Player::join(invite, name, &folder.file("c.lien"));
        assert!(p.closed && p.told(why), "{name}: {:?}", p.said);
        assert!(!folder.file("c.lien").exists());
    };
    refused(&own, "bob vent ", "joue déjà");
    refused(&own, "Ada Lune", "machine de l'hôte");
    refused(&own, " \n ", "votre nom");
    let mut wrong = own.clone();
    wrong.key = Key::random().unwrap();
    refused(&wrong, "Cid Mars", "ne reconnaît pas cette invitation");
    let mut nowhere = own.clone();
    nowhere.address = "127.0.0.1:1".into();
    refused(&nowhere, "Cid Mars", "L'hôte ne répond pas");
    // noise at the door disturbs nobody
    for noise in [&b""[..], b"GET / HTTP/1.1\r\n\r\n", &[0xff; 3000]] {
        let mut stream = TcpStream::connect(&address).unwrap();
        let _ = stream.write_all(noise); // may be hung up on
    }
    host.ask(Ask::Look(Screen::Competitions));
    assert_eq!(*host.screen(), Screen::Competitions);
}

#[test]
fn he_finds_his_seat_again() {
    let folder = Folder::new("again");
    let (mut host, mut guest) = two(&folder);
    let link = folder.file("b.lien");
    guest.ask(Ask::Look(Screen::Competitions));
    drop(guest);
    host.wait("Bob leaves", |p| p.other().is_some_and(|o| !o.here));
    // the link is enough, and the seat is as he left it
    let mut guest = Player::new();
    guest.order(Order::Load(link.clone()));
    assert_eq!(*guest.screen(), Screen::Competitions);
    assert_eq!(guest.head.others[0].name, "Ada Lune");
    host.wait("Bob is back", |p| p.other().is_some_and(|o| o.here));
    // from a second window, the first one is closed and does not come back
    let mut second = Player::new();
    second.order(Order::Load(link.clone()));
    guest.wait("closed", |p| p.closed);
    assert!(guest.told("autre fenêtre"));
    second.ask(Ask::Look(Screen::News(None)));

    // a lost key: the host frees the place, and the name is enough
    let mut invite = host.head.invite.clone().unwrap();
    invite.address = format!("127.0.0.1:{}", invite.address.rsplit_once(':').unwrap().1);
    host.order(Order::Free("Bob Vent".into()));
    second.wait("freed", |p| p.closed);
    std::fs::remove_file(&link).unwrap();
    let mut third = Player::join(&invite, "bob vent", &link);
    assert_eq!(third.head.club, host.head.others[0].club);
    third.ask(Ask::Look(Screen::Squad(ClubId(8))));
    // the invitation is void once the game is no longer shared
    host.order(Order::Unshare);
    assert!(host.head.invite.is_none() && host.head.others.is_empty());
    third.wait("closed", |p| p.closed);
    third.order(Order::Load(link));
    assert!(third.closed && third.told("L'hôte ne répond pas"));
    assert!(!folder.file("a.places").exists());
    // alone again, the days go by
    let date = host.head.date.clone();
    host.ask(Ask::Continue);
    host.wait("days", |p| p.head.date != date);
}

/// The host closes his window, and opens it again: the guest comes back by himself.
#[test]
fn a_host_who_comes_back_finds_everyone() {
    let folder = Folder::new("host");
    let (mut host, mut guest) = two(&folder);
    let game = folder.file("a.ofm");
    guest.ask(Ask::Continue);
    host.wait("Bob is done", |p| {
        p.other().is_some_and(|o| o.state == State::Done)
    });
    let invite = host.head.invite.clone();
    drop(host);
    guest.wait("cut", |p| p.told("ne répond plus"));
    assert!(!guest.closed);
    guest.ask(Ask::Look(Screen::Room));
    assert!(guest.told("ne répond pas"));
    // no key in what friends send each other
    let key = invite.as_ref().unwrap().key.to_string();
    let bytes = std::fs::read(&game).unwrap();
    assert!(!bytes.windows(key.len()).any(|w| w == key.as_bytes()));

    let mut host = Player::new();
    host.order(Order::Load(game.clone()));
    assert_eq!(host.head.invite, invite);
    assert_eq!(host.head.others[0].state, State::Done);
    guest.wait("back", |p| p.told("rétablie"));
    guest.ask(Ask::Look(Screen::Room));
    assert_eq!(*guest.screen(), Screen::Room);
    let club = guest.head.club.clone();
    drop(host);
    drop(guest);

    // without the file of the places, the names of the world are enough
    std::fs::remove_file(folder.file("a.places")).unwrap();
    let mut host = Player::new();
    host.order(Order::Load(game));
    assert!(host.head.invite.is_none() && host.head.others.is_empty());
    let invite = host.share();
    let guest = Player::join(&invite, "Bob Vent", &folder.file("b.lien"));
    assert_eq!(guest.head.club, club);
}

/// Without a window, everyone comes by the network.
#[test]
fn a_host_without_a_window() {
    let folder = Folder::new("machine");
    let game = folder.file("a.ofm");
    let mut owner = Player::host(&game);
    owner.club(ClubId(3), "Ada Lune");
    drop(owner);
    let mut host = Player::new();
    let sharing = Sharing {
        patience: Duration::from_millis(400),
        ..sharing()
    };
    host.order(Order::Host(game.clone(), sharing));
    assert!(!host.closed && host.view.is_none());
    let text = (host.said.iter()).find_map(|s| s.text.strip_prefix("Invitation : "));
    let mut invite: Invite = text.expect("told").parse().unwrap();
    invite.address = format!("127.0.0.1:{}", invite.address.rsplit_once(':').unwrap().1);
    let mut ada = Player::join(&invite, "Ada Lune", &folder.file("ada.lien"));
    assert!(!ada.head.next.is_empty());
    let mut bob = Player::join(&invite, "Bob Vent", &folder.file("bob.lien"));
    bob.club(ClubId(8), "");
    host.wait("both", |p| p.told("Bob Vent est là"));
    // Ada does not come back: her assistant leads, and Bob goes on without her
    let date = bob.head.date.clone();
    bob.ask(Ask::Continue);
    bob.wait("she is away", |p| {
        p.other().is_some_and(|o| o.state == State::Away)
    });
    bob.wait("days", |p| p.head.date != date && !p.head.going);
    host.wait("told", |p| p.told("n'attend plus Ada Lune"));
    ada.wait("she knows", |p| p.head.away);
    ada.ask(Ask::Halt);
    assert!(!ada.head.away);
}

/// Opened twice on the same machine, one would write over the other.
#[test]
fn a_game_already_hosted_here_does_not_open_twice() {
    let folder = Folder::new("twice");
    let (mut host, _guest) = two(&folder);
    host.order(Order::Save);
    let game = folder.file("a.ofm");
    let mut again = Player::new();
    for order in [
        Order::Load(game.clone()),
        Order::Host(game.clone(), Sharing::default()),
    ] {
        again.order(order);
        assert!(
            again.closed && again.told("déjà ouverte"),
            "{:?}",
            again.said
        );
    }
    drop(host);
    again.order(Order::Load(game));
    assert!(
        !again.closed && again.head.invite.is_some(),
        "{:?}",
        again.said
    );
}

/// A game that cannot be written is not closed: it would be lost.
#[test]
fn nobody_leaves_a_game_that_is_not_saved() {
    let folder = Folder::new("full");
    let game = folder.file("a.ofm");
    let mut host = Player::host(&game);
    host.club(ClubId(3), "Ada Lune");
    // nothing can be written there any more
    std::fs::remove_file(&game).unwrap();
    std::fs::create_dir_all(game.join("in the way")).unwrap();
    let other = Order::Load(folder.file("b.ofm"));
    for order in [Order::Leave, other] {
        host.order(order);
        assert!(
            !host.closed && host.told("non enregistrée"),
            "{:?}",
            host.said
        );
    }
    std::fs::remove_dir_all(&game).unwrap();
    assert_eq!(host.head.club, "Racing Mialditir");
    host.order(Order::Leave);
    assert!(host.closed && host.said.is_empty(), "{:?}", host.said);
    assert_eq!(load(&game).unwrap().managers.len(), 1);
}

/// Whatever is asked for, the host stays up and the game whole.
#[test]
fn nothing_asked_for_from_afar_breaks_the_game() {
    let folder = Folder::new("afar");
    let (mut host, mut guest) = two(&folder);
    let far = [0, 7, 100_000, u32::MAX];
    for id in far {
        for screen in [
            Screen::Player(PersonId(id)),
            Screen::Club(ClubId(id)),
            Screen::Squad(ClubId(id)),
            Screen::Match(FixtureId(id)),
            Screen::Live(id as u16),
        ] {
            guest.ask(Ask::Look(screen));
        }
        guest.ask(Ask::Take(ClubId(id), "x".repeat(60_000)));
        let player = PersonId(id);
        let offer = Proposal {
            person: player,
            loan: id == 7,
            fee: u32::MAX,
            wage: u32::MAX,
            seasons: u8::MAX,
        };
        for intent in [
            Intent::Recruit(true),
            Intent::Offer(offer),
            Intent::SetAside(player),
            Intent::Release(player),
            Intent::Answer {
                question: u8::MAX,
                reply: u8::MAX,
            },
            Intent::Decide {
                clock: u16::MAX,
                call: ofm_rules::Call::Assistant(true),
            },
        ] {
            guest.send(intent);
        }
    }
    // too long to be read: the line is cut, and comes back
    let text = (0..200_000u32).map(|i| char::from(b'a' + (i.wrapping_mul(i) % 23) as u8));
    let long = Search {
        text: text.collect(),
        ..Search::default()
    };
    guest.said.clear();
    guest.asked += 1;
    guest.desk.send(Order::Ask(Ask::Look(Screen::Search(long))));
    guest.wait("back", |p| p.asked == 0 && p.told("rétablie"));
    host.order(Order::Save);
    let w = load(&folder.file("a.ofm")).expect("the game is whole");
    assert!(w.meta.today >= Date::from_ymd(2026, 7, 1).unwrap());
    assert_eq!(w.managers.len(), 2);
}
