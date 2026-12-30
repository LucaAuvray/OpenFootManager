//! What a board thinks of its coach, the last chance it gives him, and what he may ask of it.

use ofm_core::Date;
use ofm_world::{BoardMarks, ClubId, EditionId, NEUTRAL, Notice, World, share};
use serde::{Deserialize, Serialize};

use super::mood::Group;
use super::talks::{Draw, draws};
use crate::knockout::competition;
use crate::league::league_ranking;
use crate::selection::team_strength;

/// Hundredths of a point a match brings when nothing is known of the opponent.
const USUAL: i64 = 138;

/// The place of a club in its league.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    pub rank: i32,
    pub clubs: i32,
    pub played: i32,
    /// Matches of a season.
    pub total: i32,
}

pub(crate) fn standings(w: &World, league: EditionId) -> Vec<(ClubId, Standing)> {
    let rows = league_ranking(w, league).rows;
    let nation = competition(w, league).nation.expect("a national league");
    let profile = usize::from(w.nations[nation.index()].profile);
    let legs = i32::from(w.rules.profiles[profile].legs());
    let clubs = rows.len() as i32;
    (rows.iter().zip(1..))
        .map(|(row, rank)| {
            let standing = Standing {
                rank,
                clubs,
                played: row.played.into(),
                total: (clubs - 1) * legs,
            };
            (w.teams[row.team as usize].club(), standing)
        })
        .collect()
}

pub(crate) fn standing(w: &World, club: ClubId) -> Option<Standing> {
    let league = w.league_at(w.senior_team(club), w.meta.today)?;
    let found = (standings(w, league).into_iter()).find(|(c, _)| *c == club);
    found.map(|(_, s)| s)
}

/// Hundredths of a point expected from a match, `gap` hundredths of a level above the other side.
pub(crate) fn expected(w: &World, gap: i32) -> i32 {
    w.rules.life.board.expected.at(gap.into()) as i32
}

pub(crate) fn marks(w: &World, group: &Group, standing: Option<Standing>) -> BoardMarks {
    let rules = &w.rules.life.board;
    let seat = w.seat(group.club);
    let table = standing
        .filter(|s| s.played >= rules.table_from.into())
        .map_or(0, |s| {
            let gap = (s.rank - i32::from(seat.goal)) * 100 / s.clubs;
            // the table tells more and more as the season goes
            rules.table.at(gap.into()) * i64::from(s.played) / i64::from(s.total.max(1))
        });
    let broke = w.account(group.club).cash() < 0;
    let over = group.squad.bill > group.squad.budget;
    BoardMarks {
        results: rules.results.at(seat.form.into()) as i8,
        table: table as i8,
        support: rules.support.at(group.support(w).into()) as i8,
        fans: rules.fans.at(seat.fans.into()) as i8,
        money: i8::from(broke) * rules.overdraft + i8::from(over) * rules.overspent,
        credit: seat.credit,
    }
}

/// Confidence under which this board gives its coach a last chance: some are more patient.
pub(crate) fn limit(w: &World, club: ClubId) -> u8 {
    let rules = &w.rules.life.board;
    let most = i32::from(rules.patience);
    let own = draws(w, Draw::Patience, club.0, Date::default()).range(-most, most);
    (i32::from(rules.notice) + own).max(i32::from(rules.sack) + 1) as u8
}

/// What a board decides after a match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Keep,
    Warn(Notice),
    /// He came through.
    Saved,
    Sack,
}

pub(crate) fn judge(w: &World, club: ClubId, confidence: u8) -> Verdict {
    let (rules, seat) = (&w.rules.life.board, w.seat(club));
    match seat.notice {
        Some(n) if n.won >= n.wanted => Verdict::Saved,
        Some(n) if n.left == 0 => Verdict::Sack,
        _ if seat.matches < rules.grace => Verdict::Keep,
        _ if confidence < rules.sack => Verdict::Sack,
        None if confidence < limit(w, club) => Verdict::Warn(last_chance(w, club)),
        _ => Verdict::Keep,
    }
}

/// So many points in the next matches: a part of what the club should take from them.
fn last_chance(w: &World, club: ClubId) -> Notice {
    let (rules, on) = (&w.rules.life.board, w.meta.today);
    let team = w.senior_team(club);
    let mut next: Vec<_> = (w.fixtures_of_team(team).iter().rev())
        .map(|f| &w.fixtures[f.index()])
        .take_while(|f| on.days() - f.date.days() < crate::training::OLD_DAYS)
        .filter(|f| f.score.is_none() && f.date > on)
        .map(|f| (f.date, f.home, f.away))
        .collect();
    next.sort_unstable();
    let ground = (w.rules.matches.coach.ground * 100.0) as i32;
    let own = i32::from(team_strength(w, team, on));
    let mut points = 0;
    for i in 0..usize::from(rules.matches) {
        points += next.get(i).map_or(USUAL, |&(_, home, away)| {
            let (other, ground) = if home == team {
                (away, ground)
            } else {
                (home, -ground)
            };
            let gap = (own - i32::from(team_strength(w, other, on))) * 10 + ground;
            expected(w, gap).into()
        });
    }
    let wanted = (points * i64::from(rules.points) / 100 + 50) / 100;
    Notice {
        on,
        left: rules.matches,
        wanted: wanted.max(1) as u8,
        won: 0,
    }
}

/// What a coach asks of his board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Demand {
    Transfers,
    Wages,
    /// To be left to work in peace.
    Time,
}

/// Why a board says no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// The club has no money left.
    Broke,
    /// It does not trust him enough: his chances, in per cent.
    Distrust(u8),
}

/// A demand costs credit, granted or not. Returns the money obtained: a fee, or weekly wages.
pub(crate) fn demand(w: &mut World, club: ClubId, what: Demand, confidence: u8) -> Result<i64, No> {
    let (rules, today) = (w.rules.life.board.demands, w.meta.today);
    let account = w.account(club);
    let (revenue, wages) = (account.expected, account.wage_budget);
    let gift = match what {
        Demand::Transfers => share(revenue, rules.transfers),
        Demand::Wages => share(wages, rules.wages),
        Demand::Time => 0,
    };
    let yearly = if what == Demand::Wages {
        gift * 52
    } else {
        gift
    };
    let odds = (i32::from(rules.odds) + i32::from(confidence) - i32::from(NEUTRAL)).clamp(0, 95);
    let agreed = draws(w, Draw::Demand, club.0, today).below(100) < odds as u32;
    let broke = gift > 0 && account.cash() < 2 * yearly;
    let seat = &mut w.seats[club.index()];
    seat.asked = today;
    seat.credit = seat.credit.saturating_sub(rules.cost as i8).max(-50);
    if broke {
        return Err(No::Broke);
    }
    if !agreed {
        return Err(No::Distrust(odds as u8));
    }
    match what {
        Demand::Transfers => w.account_mut(club).transfer_budget += gift,
        Demand::Wages => w.account_mut(club).wage_budget += gift,
        Demand::Time => {
            seat.credit = seat
                .credit
                .saturating_add(rules.cost as i8 + rules.relief as i8);
            if let Some(n) = &mut seat.notice {
                n.left += 2;
            }
        }
    }
    Ok(gift)
}

/// How a board sees its coach today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardView {
    pub confidence: u8,
    pub marks: BoardMarks,
    /// Under it, he gets a last chance.
    pub limit: u8,
    pub goal: u8,
    pub standing: Option<Standing>,
    pub notice: Option<Notice>,
}

pub(crate) fn view(w: &World, club: ClubId) -> BoardView {
    let standing = standing(w, club);
    let marks = marks(w, &Group::new(w, club, w.meta.today), standing);
    BoardView {
        confidence: marks.confidence(),
        marks,
        limit: limit(w, club),
        goal: w.seat(club).goal,
        standing,
        notice: w.seat(club).notice,
    }
}
