//! A screen described as data: whoever draws it knows neither the world nor the rules.

use std::borrow::Cow;

use ofm_core::Date;
use ofm_rules::{Group, Position};
use ofm_sim::{Intent, Proposal, Reply};
use ofm_world::{Brief, ClubId, EditionId, FixtureId, NationId, PersonId};
use serde::{Deserialize, Serialize};

/// What can be looked at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Screen {
    /// Of one kind, or all.
    News(Option<Group>),
    Squad(ClubId),
    Academy(ClubId),
    Player(PersonId),
    Tactics,
    Training,
    Room,
    Fixtures(ClubId),
    Match(FixtureId),
    /// His match of today, so many half-seconds after the kick-off.
    Live(u16),
    Competitions,
    Edition(EditionId),
    Market,
    /// Where to send the next scout; his own league when none is said.
    Scouts(Option<Brief>),
    Search(Search),
    Finances(ClubId),
    Club(ClubId),
    Staff(ClubId),
    Press,
    Board,
    /// The clubs of a nation, to take one.
    Clubs(Option<NationId>),
    /// Of a script, drawn by who runs it.
    Plugin {
        pack: String,
        id: String,
        /// What the script asked to be given back.
        arg: String,
    },
    /// The team of a nation.
    Nation(NationId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Search {
    pub text: String,
    pub position: Option<Position>,
    pub age: Option<u8>,
    pub which: Which,
    /// Tenths of a level, at least.
    pub level: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Which {
    #[default]
    All,
    Free,
    /// At the end of their contract with the season.
    Ending,
    /// Put up for sale or unhappy.
    Leaving,
    /// By his scouts.
    Seen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Fair,
    Bad,
    Muted,
    Accent,
}

/// A piece of text: how it sorts, what it leads to and what explains it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub text: String,
    pub key: Option<i64>,
    pub tone: Tone,
    pub hint: String,
    pub open: Option<Screen>,
}

impl Cell {
    pub fn new(text: impl Into<String>) -> Cell {
        Cell {
            text: text.into(),
            ..Cell::default()
        }
    }

    pub fn num(key: impl Into<i64>, text: impl Into<String>) -> Cell {
        Cell {
            key: Some(key.into()),
            ..Cell::new(text)
        }
    }

    pub fn count(n: impl Into<i64>) -> Cell {
        let n = n.into();
        Cell::num(n, n.to_string())
    }

    pub fn tone(mut self, tone: Tone) -> Cell {
        self.tone = tone;
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Cell {
        self.hint = hint.into();
        self
    }

    pub fn open(mut self, screen: Screen) -> Cell {
        self.open = Some(screen);
        self
    }
}

impl From<String> for Cell {
    fn from(text: String) -> Cell {
        Cell::new(text)
    }
}

impl From<&str> for Cell {
    fn from(text: &str) -> Cell {
        Cell::new(text)
    }
}

/// What a button does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Do {
    Open(Screen),
    Send(Box<Intent>),
    /// Takes a club in charge.
    Take(ClubId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Act {
    pub label: String,
    pub what: Do,
    /// Why it cannot be done now.
    pub blocked: Option<String>,
    pub hint: String,
    /// A question to answer first, for what cannot be undone.
    pub confirm: Option<String>,
}

impl Act {
    pub fn new(label: impl Into<String>, what: Do) -> Act {
        Act {
            label: label.into(),
            what,
            blocked: None,
            hint: String::new(),
            confirm: None,
        }
    }

    pub fn open(label: impl Into<String>, screen: Screen) -> Act {
        Act::new(label, Do::Open(screen))
    }

    pub fn send(label: impl Into<String>, intent: Intent) -> Act {
        Act::new(label, Do::Send(Box::new(intent)))
    }

    pub fn blocked(mut self, why: Option<String>) -> Act {
        self.blocked = why;
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Act {
        self.hint = hint.into();
        self
    }

    pub fn confirm(mut self, question: impl Into<String>) -> Act {
        self.confirm = Some(question.into());
        self
    }
}

/// One of several, applied as soon as it is picked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub options: Vec<Act>,
    pub chosen: usize,
    pub hint: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub label: String,
    /// At most, and at least: the same when it is known.
    pub value: i32,
    pub sure: i32,
    pub max: i32,
    /// Shown for the value.
    pub text: String,
    pub tone: Tone,
    pub hint: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub title: Cow<'static, str>,
    pub hint: Cow<'static, str>,
    /// Aligned to the right, the highest first.
    pub number: bool,
}

impl Column {
    pub fn text(title: impl Into<Cow<'static, str>>) -> Column {
        Column {
            title: title.into(),
            hint: "".into(),
            number: false,
        }
    }

    pub fn number(title: impl Into<Cow<'static, str>>) -> Column {
        Column {
            number: true,
            ..Column::text(title)
        }
    }

    pub fn hint(mut self, hint: impl Into<Cow<'static, str>>) -> Column {
        self.hint = hint.into();
        self
    }
}

/// Every row has a cell per column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// Names it on the screen, to remember how it was sorted.
    pub name: Cow<'static, str>,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    /// Rows that stand out: his club, the players on the list.
    pub marked: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Money,
    Seasons,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub label: Cow<'static, str>,
    pub value: i64,
    pub min: i64,
    pub max: i64,
    pub unit: Unit,
}

/// Numbers to fill in, then an intent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub title: String,
    pub fields: Vec<Field>,
    pub submit: String,
    pub make: Make,
    pub blocked: Option<String>,
}

/// The intent a form makes of its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Make {
    /// Fee, wage and seasons.
    Buy(PersonId),
    /// Wage and seasons: free, or at the end of his contract.
    Sign(PersonId),
    /// The part of the wage paid.
    Borrow(PersonId),
    /// Wage and seasons.
    Extend(PersonId),
    /// A price.
    List(PersonId),
    Ask(ClubId, PersonId),
}

impl Make {
    pub fn intent(self, values: &[i64]) -> Intent {
        let at = |i: usize| values.get(i).copied().unwrap_or(0).max(0);
        let money = |i| at(i).min(u32::MAX.into()) as u32;
        let count = |i| at(i).min(u8::MAX.into()) as u8;
        let offer = |person, loan, fee, wage, seasons| {
            Intent::Offer(Proposal {
                person,
                loan,
                fee,
                wage,
                seasons,
            })
        };
        match self {
            Make::Buy(p) => offer(p, false, money(0), money(1), count(2)),
            Make::Sign(p) => offer(p, false, 0, money(0), count(1)),
            Make::Borrow(p) => offer(p, true, 0, money(0), 1),
            Make::Extend(player) => Intent::Extend {
                player,
                wage: money(0),
                seasons: count(1),
            },
            Make::List(player) => Intent::List {
                player,
                price: Some(money(0)),
            },
            Make::Ask(club, player) => Intent::Reply {
                club,
                player,
                reply: Reply::Ask(money(0)),
            },
        }
    }
}

/// A place on the pitch, and what can be changed about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// As in a formation: from the left (0) to the right (100), from the goal to the top.
    pub side: u8,
    pub depth: u8,
    pub place: String,
    pub player: Cell,
    pub note: String,
    /// Chosen by the human rather than by his assistant.
    pub fixed: bool,
    pub choices: Vec<Choice>,
}

/// A match seen from above.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Film {
    pub teams: [String; 2],
    pub colors: [[u8; 3]; 2],
    /// Where the players of each team stand when the ball is at the centre, in half-metres, the
    /// home team attacking to the right.
    pub places: [Vec<(u8, u8)>; 2],
    pub frames: Vec<Frame>,
    /// For a match being played, the moment what comes next on the screen is about: that is only
    /// shown when the film stands there, and nothing beyond may be seen before its time.
    pub live: Option<u16>,
    /// The match goes on after the last frame: it is not known yet.
    pub more: bool,
}

/// Something that happens to the ball.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// Half-seconds since the kick-off.
    pub clock: u32,
    pub minute: String,
    pub from: (u8, u8),
    pub to: (u8, u8),
    pub team: u8,
    /// Who has the ball, by his place in the team; beyond the starters, a substitute.
    pub actor: u8,
    pub name: String,
    pub score: (u8, u8),
    /// Told in the commentary.
    pub text: Option<String>,
    /// Worth slowing down for.
    pub big: bool,
    /// The film of a match being played stops here, for the coach to act.
    pub pause: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Heading(String),
    Lines(Vec<Cell>),
    /// A table of figures or results as text, in columns.
    Listing(Vec<String>),
    /// Made by `Block::facts`.
    Facts(Vec<(Cow<'static, str>, Cell)>),
    Bars(Vec<Bar>),
    Table(Table),
    Acts(Vec<Act>),
    Choices(Vec<Choice>),
    Form(Form),
    /// A text to look for; the rest of the search is kept.
    Look(Search),
    Pitch(Vec<Spot>),
    Film(Film),
    Columns(Vec<Vec<Block>>),
}

impl Block {
    pub fn facts(facts: Vec<(&'static str, Cell)>) -> Block {
        let facts = facts.into_iter().map(|(name, cell)| (name.into(), cell));
        Block::Facts(facts.collect())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub screen: Screen,
    pub date: Date,
    pub title: String,
    pub note: String,
    /// Screens next to this one.
    pub tabs: Vec<Act>,
    pub blocks: Vec<Block>,
}

impl View {
    /// Every block, those in columns included.
    pub fn each(&self) -> Vec<&Block> {
        fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a Block>) {
            for b in blocks {
                match b {
                    Block::Columns(columns) => columns.iter().for_each(|c| walk(c, out)),
                    b => out.push(b),
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.blocks, &mut out);
        out
    }

    /// Every screen this one leads to.
    pub fn links(&self) -> Vec<Screen> {
        let cell = |c: &Cell| c.open.clone();
        let act = |a: &Act| match &a.what {
            Do::Open(screen) => Some(screen.clone()),
            _ => None,
        };
        let mut out: Vec<Screen> = self.tabs.iter().filter_map(act).collect();
        for block in self.each() {
            match block {
                Block::Lines(cells) => out.extend(cells.iter().filter_map(cell)),
                Block::Facts(facts) => out.extend(facts.iter().filter_map(|(_, c)| cell(c))),
                Block::Table(t) => out.extend(t.rows.iter().flatten().filter_map(cell)),
                Block::Acts(acts) => out.extend(acts.iter().filter_map(act)),
                Block::Choices(all) => {
                    out.extend(all.iter().flat_map(|c| &c.options).filter_map(act));
                }
                Block::Pitch(spots) => out.extend(spots.iter().filter_map(|s| cell(&s.player))),
                _ => {}
            }
        }
        out
    }

    /// Everything the human can send from here.
    pub fn intents(&self) -> Vec<Intent> {
        let act = |a: &Act| match &a.what {
            Do::Send(intent) if a.blocked.is_none() => Some(**intent),
            _ => None,
        };
        let mut out = Vec::new();
        for block in self.each() {
            match block {
                Block::Acts(acts) => out.extend(acts.iter().filter_map(act)),
                Block::Choices(all) => {
                    out.extend(all.iter().flat_map(|c| &c.options).filter_map(act));
                }
                Block::Pitch(spots) => {
                    let choices = spots.iter().flat_map(|s| &s.choices);
                    out.extend(choices.flat_map(|c| &c.options).filter_map(act));
                }
                Block::Form(f) if f.blocked.is_none() => {
                    let values: Vec<i64> = f.fields.iter().map(|f| f.value).collect();
                    out.push(f.make.intent(&values));
                }
                _ => {}
            }
        }
        out
    }
}
