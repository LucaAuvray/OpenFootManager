//! A game being played, by one person or by several, here or on other machines: what each of them asks for and what he is
//! answered. Nothing here draws anything.

mod desk;
mod game;
mod guest;
mod host;
mod places;
mod wire;

pub use desk::{CONTENTS, Desk, Order, PORT, Sharing};
use ofm_sim::Intent;
use ofm_view::view::{Screen, View};
use ofm_world::ClubId;
pub use places::LINK;
use serde::{Deserialize, Serialize};
pub use wire::{Invite, Key};

/// What a player asks for. All that another machine may send.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Ask {
    Look(Screen),
    Send(Box<Intent>),
    /// Takes a club; the name counts the first time, for whoever has none yet.
    Take(ClubId, String),
    /// He is done: the days may go by until something happens to him.
    Continue,
    /// He is not done after all.
    Halt,
}

/// What stays on screen whatever is looked at.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub date: String,
    pub club: String,
    pub colors: Option<[[u8; 3]; 2]>,
    pub menu: Vec<(String, Screen)>,
    /// The screens of the contents.
    pub scripts: Vec<(String, Screen)>,
    /// His next match, and whether it is today.
    pub next: String,
    pub match_day: bool,
    /// He is done, and waits for something to happen.
    pub going: bool,
    /// His assistant leads until he asks for something.
    pub away: bool,
    /// The game is on his machine, and what lets others in when it is shared.
    pub own: bool,
    pub invite: Option<Invite>,
    /// The other players, none in a game played alone.
    pub others: Vec<Other>,
}

impl Head {
    /// Those the days wait for.
    pub fn awaited(&self) -> impl Iterator<Item = &Other> {
        self.others.iter().filter(|o| o.state == State::Playing)
    }

    /// Days are going by.
    pub fn running(&self) -> bool {
        self.going && self.awaited().next().is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Other {
    pub name: String,
    pub club: String,
    pub state: State,
    /// His window is open.
    pub here: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    /// The days wait for him.
    Playing,
    Done,
    /// His assistant leads: nobody waits for him.
    Away,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub good: bool,
    pub text: String,
}

pub(crate) fn good(text: impl Into<String>) -> Said {
    Said {
        good: true,
        text: text.into(),
    }
}

pub(crate) fn bad(text: impl Into<String>) -> Said {
    Said {
        good: false,
        text: text.into(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub head: Option<Head>,
    /// None when it has not changed.
    pub view: Option<Box<View>>,
    pub said: Vec<Said>,
    /// What was asked for is carried out: each request gets one such answer.
    pub done: bool,
    /// No game is open: back to the start.
    pub closed: bool,
}
