//! Prize money of the continental competitions, paid when a round is over.

use std::cmp::Reverse;

use ofm_rules::{Stage, bracket_size};
use ofm_world::{EditionId, Line, TeamId, World};

use super::{
    club_coefficient, league_phase_ranking, losers, matches_of, rules_of, winner, year_of,
};

pub(super) fn pay(w: &mut World, edition: EditionId, stage: Stage) {
    for (team, amount) in owed(w, edition, stage) {
        w.book(w.teams[team.index()].club(), Line::Prizes, amount);
    }
}

/// What a round just settled brings to each club.
fn owed(w: &World, edition: EditionId, stage: Stage) -> Vec<(TeamId, i64)> {
    let prizes = &rules_of(w, edition).prizes;
    if stage.is_qualifying() {
        let out = losers(w, edition, stage).into_iter();
        return out.map(|(t, _)| (t, prizes.qualifying.into())).collect();
    }
    if stage != Stage::League {
        let played = prizes.rounds[usize::from(stage.round() - Stage::KnockoutPlayoff.round())];
        let mut teams: Vec<TeamId> = (matches_of(w, edition, stage).filter(|f| f.leg == 1))
            .flat_map(|f| [f.home, f.away])
            .collect();
        teams.sort_unstable();
        let mut owed: Vec<_> = teams.iter().map(|&t| (t, played.into())).collect();
        if stage == Stage::Final {
            owed.extend(winner(w, edition).map(|t| (t, prizes.winner.into())));
        }
        return owed;
    }

    let table = league_phase_ranking(w, edition).rows;
    let clubs = table.len();
    let year = year_of(w, edition);
    let mut by_coefficient: Vec<TeamId> = table.iter().map(|r| TeamId(r.team)).collect();
    by_coefficient.sort_by_key(|&t| (Reverse(club_coefficient(w, t, year - 1)), t));
    let shares = clubs * (clubs + 1) / 2;
    let straight = bracket_size(clubs as u32) as usize / 2;
    (table.iter().enumerate())
        .map(|(rank, row)| {
            let team = TeamId(row.team);
            let mut amount = i64::from(prizes.entry);
            for f in matches_of(w, edition, stage) {
                let score = f.score.expect("the round is over");
                let (own, other) = match team {
                    t if t == f.home => (score.home, score.away),
                    t if t == f.away => (score.away, score.home),
                    _ => continue,
                };
                amount += match own.cmp(&other) {
                    std::cmp::Ordering::Greater => i64::from(prizes.win),
                    std::cmp::Ordering::Equal => i64::from(prizes.draw),
                    std::cmp::Ordering::Less => 0,
                };
            }
            amount += i64::from(prizes.place) * (clubs - rank) as i64;
            // no bracket after a league phase too small
            let top = rank.checked_div(straight).and_then(|i| prizes.top.get(i));
            amount += top.map_or(0, |&top| i64::from(top));
            let place = by_coefficient.iter().position(|&t| t == team);
            let weight = clubs - place.expect("a club of the table");
            (
                team,
                amount + i64::from(prizes.standing) * weight as i64 / shares as i64,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::continental::competitions;
    use crate::test_support::{forty_finished, forty_ranked};
    use ofm_world::ClubId;

    #[test]
    fn league_phase_money_adds_up_to_what_the_rules_put_in() {
        let sim = forty_ranked();
        let w = sim.world();
        for e in competitions(w) {
            let prizes = &rules_of(w, e).prizes;
            let owed = owed(w, e, Stage::League);
            let clubs = owed.len() as i64;
            let (mut wins, mut draws) = (0, 0);
            for f in matches_of(w, e, Stage::League) {
                let s = f.score.unwrap();
                if s.home == s.away {
                    draws += 1;
                } else {
                    wins += 1;
                }
            }
            let expected = clubs * i64::from(prizes.entry)
                + wins * i64::from(prizes.win)
                + 2 * draws * i64::from(prizes.draw)
                + i64::from(prizes.place) * clubs * (clubs + 1) / 2
                + 8 * prizes.top.iter().map(|&t| i64::from(t)).sum::<i64>()
                + i64::from(prizes.standing);
            let total: i64 = owed.iter().map(|o| o.1).sum();
            assert!(
                (expected - clubs..=expected).contains(&total),
                "{total} pour {expected}"
            );
            let club = |t: TeamId| w.teams[t.index()].club();
            // a club on the calendar year has opened another account since December
            let earned = |c: ClubId| -> i64 {
                let accounts = w.accounts_of(c).iter().map(|a| &w.accounts[a.index()]);
                accounts.map(|a| a.line(Line::Prizes)).sum()
            };
            assert!(owed.iter().all(|o| earned(club(o.0)) >= o.1));
        }
    }

    #[test]
    fn the_winner_earns_most_from_the_bracket() {
        let sim = forty_finished();
        let w = sim.world();
        let e = competitions(w)[0];
        let mut earned = std::collections::BTreeMap::<ClubId, i64>::new();
        for stage in Stage::ALL.into_iter().filter(|s| *s > Stage::League) {
            for (t, amount) in owed(w, e, stage) {
                *earned.entry(w.teams[t.index()].club()).or_default() += amount;
            }
        }
        let best = earned.iter().max_by_key(|(_, amount)| **amount).unwrap();
        assert_eq!(*best.0, w.teams[winner(w, e).unwrap().index()].club());
        let p = &rules_of(w, e).prizes;
        let all: u32 = p.rounds[1..].iter().sum::<u32>() + p.winner;
        assert!([i64::from(all), i64::from(all + p.rounds[0])].contains(best.1));
        assert!(*best.1 > 60_000_000);
    }
}
