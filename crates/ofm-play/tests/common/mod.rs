//! Players without a window.
#![allow(dead_code)] // each test binary uses its share

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ofm_play::{Answer, Ask, Desk, Head, Invite, Order, Other, Said, Sharing};
use ofm_sim::Intent;
use ofm_view::view::{Screen, View};
use ofm_world::{ClubId, WorldSize};

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let name = format!("ofm-play-{name}-{}", std::process::id());
        let folder = Folder(std::env::temp_dir().join(name));
        std::fs::create_dir_all(&folder.0).unwrap();
        folder
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// On a port nobody else has.
pub fn sharing() -> Sharing {
    Sharing {
        port: Some(0),
        ..Sharing::default()
    }
}

/// What a window keeps of the answers.
pub struct Player {
    pub desk: Desk,
    pub head: Head,
    pub view: Option<View>,
    pub said: Vec<Said>,
    pub closed: bool,
    pub asked: usize,
}

impl Player {
    pub fn new() -> Player {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        Player {
            desk: Desk::open(data, || ()),
            head: Head::default(),
            view: None,
            said: Vec::new(),
            closed: false,
            asked: 0,
        }
    }

    /// A small world, without a club yet.
    pub fn host(file: &Path) -> Player {
        let mut host = Player::new();
        host.order(Order::New {
            size: WorldSize::Demo,
            seed: 7,
            file: file.to_path_buf(),
            contents: Vec::new(),
        });
        host
    }

    pub fn join(invite: &Invite, name: &str, file: &Path) -> Player {
        let mut guest = Player::new();
        guest.order(Order::Join {
            invite: invite.clone(),
            name: name.into(),
            file: file.to_path_buf(),
        });
        guest
    }

    fn take(&mut self, answer: Answer) {
        if answer.done {
            self.asked -= 1;
        }
        self.closed = answer.closed;
        self.said.extend(answer.said);
        if let Some(head) = answer.head {
            self.head = head;
        }
        if let Some(view) = answer.view {
            self.view = Some(*view);
        }
    }

    /// Until this is so; a minute at most.
    pub fn wait(&mut self, what: &str, so: impl Fn(&Player) -> bool) {
        let start = Instant::now();
        while !so(self) {
            let left = Duration::from_secs(60).saturating_sub(start.elapsed());
            match self.desk.answers.recv_timeout(left) {
                Ok(answer) => self.take(answer),
                Err(e) => panic!("{what}: {e}, {:?}", self.said),
            }
        }
    }

    /// Whatever has arrived.
    pub fn look(&mut self) {
        while let Ok(answer) = self.desk.answers.try_recv() {
            self.take(answer);
        }
    }

    pub fn order(&mut self, order: Order) -> &[Said] {
        self.said.clear();
        self.asked += 1;
        assert!(self.desk.send(order));
        self.wait("no answer", |p| p.asked == 0);
        &self.said
    }

    pub fn ask(&mut self, ask: Ask) -> &[Said] {
        self.order(Order::Ask(ask))
    }

    pub fn send(&mut self, intent: Intent) -> &[Said] {
        self.ask(Ask::Send(Box::new(intent)))
    }

    pub fn club(&mut self, club: ClubId, name: &str) {
        let said = self.ask(Ask::Take(club, name.into()));
        assert!(said[0].good, "{said:?}");
    }

    pub fn share(&mut self) -> Invite {
        self.order(Order::Share("Ada Lune".into(), sharing()));
        let mut invite = self.head.invite.clone().expect("the door is open");
        invite.address = format!("127.0.0.1:{}", invite.address.rsplit_once(':').unwrap().1);
        invite
    }

    pub fn screen(&self) -> &Screen {
        &self.view.as_ref().expect("a screen").screen
    }

    /// The other player of a game for two.
    pub fn other(&self) -> Option<&Other> {
        self.head.others.first()
    }

    pub fn told(&self, text: &str) -> bool {
        self.said.iter().any(|s| s.text.contains(text))
    }
}
