//! Which clubs of a nation enter which continental competition, and why.

use crate::{AccessLine, Confederation, Path, Rebalance, Stage};
use serde::{Deserialize, Serialize};

/// An entry point: a round of a competition (index in `Confederation::competitions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Berth {
    pub competition: u8,
    pub stage: Stage,
    pub path: Option<Path>,
}

/// Smaller is better: higher competition first, then the later round.
pub fn berth_order(b: &Berth) -> (u8, u8) {
    (b.competition, u8::MAX - b.stage.round())
}

/// What a nation's berth rewards. At equal value a league place is handed out first, then the
/// performance spot, then the cup place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    League(u8),
    Performance,
    Cup,
}

/// Why a club holds its berth. Positions are league positions, 1 for the champion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Via {
    League {
        position: u8,
    },
    Cup,
    /// A better placed club, or the cup winner, did not need this berth.
    PassedDown {
        position: u8,
    },
    Titleholder {
        competition: u8,
    },
    Performance {
        position: u8,
    },
    /// Eliminated from `competition` at `stage`.
    Dropped {
        competition: u8,
        stage: Stage,
    },
    LeagueCup,
}

/// The winners of the cups of a nation that give a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Winners {
    pub cup: Option<u32>,
    /// Of the cup of the leagues: it has the last place.
    pub league_cup: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Allocated {
    pub team: u32,
    pub berth: Berth,
    pub via: Via,
}

/// The entry point an access line gives.
pub(crate) fn berth_of(conf: &Confederation, line: &AccessLine) -> Berth {
    Berth {
        competition: conf.competition_index(&line.competition).expect("checked") as u8,
        stage: line.stage,
        path: line.path,
    }
}

/// The lines of the access list a nation reads this season.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessRank {
    pub rank: u8,
    /// Rank for the cup place: one better when a freed titleholder berth moves cup winners up.
    pub cup_rank: u8,
    pub performance: bool,
}

/// Access of the nation ranked `rank`, given the competitions whose titleholder berth is freed.
pub fn access_rank(
    conf: &Confederation,
    rank: u8,
    performance: bool,
    vacated: &[u8],
) -> AccessRank {
    let moves_up = |line: &&AccessLine| {
        let holder = line.titleholder.as_deref();
        let freed = holder.and_then(|key| conf.competition_index(key));
        line.rebalance == Some(Rebalance::Cup)
            && freed.is_some_and(|k| vacated.contains(&(k as u8)))
            && conf
                .access
                .iter()
                .filter(|l| l.cup && berth_of(conf, l) == berth_of(conf, line))
                .filter_map(|l| l.ranks)
                .map(|[_, last]| last)
                .max()
                .is_some_and(|last| rank > last)
    };
    let steps = conf.access.iter().filter(moves_up).count() as u8;
    AccessRank {
        rank,
        cup_rank: rank - steps,
        performance,
    }
}

/// Berths of a nation, best first.
pub fn domestic_berths(conf: &Confederation, access: AccessRank) -> Vec<(Berth, Place)> {
    let mut berths: Vec<(Berth, Place)> = conf
        .access
        .iter()
        .filter_map(|line| {
            let rank = if line.cup {
                access.cup_rank
            } else {
                access.rank
            };
            let covered = line.ranks.is_some_and(|[a, b]| (a..=b).contains(&rank));
            let place = match line.place {
                Some(position) if covered => Place::League(position),
                None if covered && line.cup => Place::Cup,
                None if access.performance && line.performance.is_some() => Place::Performance,
                _ => return None,
            };
            Some((berth_of(conf, line), place))
        })
        .collect();
    berths.sort_by_key(|(berth, place)| (berth_order(berth), *place));
    berths
}

/// The most clubs of one nation that may be engaged: the places of the best served one and the titleholders.
pub fn most_engaged(conf: &Confederation) -> usize {
    let places = (1..=u8::MAX).map(|rank| {
        let access = AccessRank {
            rank,
            cup_rank: rank,
            performance: true,
        };
        domestic_berths(conf, access).len()
    });
    places.max().unwrap_or(0) + conf.competitions.len()
}

/// Berths of one nation's clubs, best first, and the competitions whose titleholder berth is
/// freed. `table` lists the top division by final position, `winners` those of its cups, `holders`
/// the `(competition, team)` titleholders of this nation.
///
/// A cup or league place its owner does not need goes down the table. A titleholder that enters
/// through its title loses its lesser national place, and nobody inherits it.
pub fn allocate(
    conf: &Confederation,
    access: AccessRank,
    table: &[u32],
    winners: Winners,
    holders: &[(u8, u32)],
) -> (Vec<Allocated>, Vec<u8>) {
    let berths = domestic_berths(conf, access);
    let mut pot = berths.clone();
    let mut out: Vec<Allocated> = Vec::new();

    let cup_place = berths.iter().position(|(_, place)| *place == Place::Cup);
    if let (Some(team), Some(i)) = (winners.cup, cup_place) {
        // Berths before the cup place are at least as good: the winner keeps one if it ranks
        // high enough, and the cup place then goes down the table with the others.
        if !table.iter().take(i).any(|&t| t == team) {
            let (berth, _) = pot.remove(i);
            out.push(Allocated {
                team,
                berth,
                via: Via::Cup,
            });
        }
    }
    let cup_taker = out.first().map(|a| a.team);
    // Likewise for the last place, unless a better one is his already.
    if let (Some(team), Some(&(berth, _))) = (winners.league_cup, pot.last()) {
        let league = table.iter().filter(|t| Some(**t) != cup_taker);
        if Some(team) != cup_taker && !league.take(pot.len() - 1).any(|&t| t == team) {
            pot.pop();
            out.push(Allocated {
                team,
                berth,
                via: Via::LeagueCup,
            });
        }
    }
    let taken: Vec<u32> = out.iter().map(|a| a.team).collect();
    let own = |position: u8| {
        berths
            .iter()
            .find(|(_, place)| *place == Place::League(position))
            .map(|(berth, _)| *berth)
    };
    let takers = (1u8..).zip(table).filter(|(_, team)| !taken.contains(team));
    for ((position, &team), &(berth, place)) in takers.zip(&pot) {
        let via = match place {
            Place::Performance => Via::Performance { position },
            _ if own(position) == Some(berth) => Via::League { position },
            _ => Via::PassedDown { position },
        };
        out.push(Allocated { team, berth, via });
    }

    let mut vacated = Vec::new();
    for &(competition, team) in holders {
        let key = &conf.competitions[usize::from(competition)].key;
        let Some(line) = conf
            .access
            .iter()
            .find(|l| l.titleholder.as_ref() == Some(key))
        else {
            continue;
        };
        let title = Allocated {
            team,
            berth: berth_of(conf, line),
            via: Via::Titleholder { competition },
        };
        match out.iter_mut().find(|a| a.team == team) {
            Some(held) if berth_order(&held.berth) <= berth_order(&title.berth) => {
                vacated.push(competition);
            }
            Some(held) => *held = title,
            None => out.push(title),
        }
    }
    out.sort_by_key(|a| (berth_order(&a.berth), a.team));
    (out, vacated)
}

#[cfg(test)]
mod tests {
    use super::Via::*;
    use super::*;
    use crate::RuleSet;
    use crate::rules::data_dir;

    fn conf() -> Confederation {
        RuleSet::load_dir(&data_dir()).unwrap().continental.unwrap()
    }

    fn nation(rank: u8, performance: bool) -> AccessRank {
        access_rank(&conf(), rank, performance, &[])
    }

    /// Team ids are final positions.
    fn table(n: u32) -> Vec<u32> {
        (1..=n).collect()
    }

    fn won(cup: u32) -> Winners {
        Winners {
            cup: Some(cup),
            league_cup: None,
        }
    }

    fn ids(a: &[Allocated]) -> Vec<(u32, u8, Via)> {
        let mut v: Vec<_> = a
            .iter()
            .map(|x| (x.team, x.berth.competition, x.via))
            .collect();
        v.sort_by_key(|x| x.0);
        v
    }

    #[test]
    fn plain_season_gives_each_place_to_its_position() {
        let (got, vacated) = allocate(&conf(), nation(1, false), &table(20), won(9), &[]);
        assert!(vacated.is_empty());
        assert_eq!(
            ids(&got),
            [
                (1, 0, League { position: 1 }),
                (2, 0, League { position: 2 }),
                (3, 0, League { position: 3 }),
                (4, 0, League { position: 4 }),
                (5, 1, League { position: 5 }),
                (6, 2, League { position: 6 }),
                (9, 1, Cup)
            ]
        );
    }

    #[test]
    fn cup_winner_already_qualified_passes_its_place_down() {
        let (got, _) = allocate(&conf(), nation(1, false), &table(20), won(3), &[]);
        assert!(ids(&got).contains(&(6, 1, PassedDown { position: 6 })));
        assert!(ids(&got).contains(&(7, 2, PassedDown { position: 7 })));
    }

    #[test]
    fn cup_winner_with_a_lesser_league_place_takes_the_cup_place() {
        let (got, _) = allocate(&conf(), nation(1, false), &table(20), won(6), &[]);
        assert!(ids(&got).contains(&(6, 1, Cup)));
        assert!(ids(&got).contains(&(7, 2, PassedDown { position: 7 })));
    }

    #[test]
    fn cup_winner_outside_the_top_division_qualifies() {
        let (got, _) = allocate(&conf(), nation(1, false), &table(20), won(99), &[]);
        assert!(ids(&got).contains(&(99, 1, Cup)));
        assert_eq!(got.len(), 7);
    }

    /// With the winners of the two cups.
    fn both(cup: u32, league_cup: u32) -> Vec<(u32, u8, Via)> {
        let winners = Winners {
            cup: Some(cup),
            league_cup: Some(league_cup),
        };
        ids(&allocate(&conf(), nation(1, false), &table(20), winners, &[]).0)
    }

    #[test]
    fn league_cup_winner_takes_the_last_place_when_it_has_none() {
        let got = both(9, 12);
        assert!(got.contains(&(12, 2, LeagueCup)) && got.contains(&(9, 1, Cup)));
        assert!(got.iter().all(|x| x.0 != 6) && got.len() == 7);
        // out of the top division
        assert!(both(9, 99).contains(&(99, 2, LeagueCup)));
        // the sixth would have had that place anyway
        assert!(both(9, 6).contains(&(6, 2, LeagueCup)));
    }

    #[test]
    fn league_cup_winner_already_qualified_leaves_the_place_to_the_league() {
        assert_eq!(
            both(9, 2),
            ids(&allocate(&conf(), nation(1, false), &table(20), won(9), &[]).0)
        );
        // it won both cups, second in the league: two places go down the table
        let got = both(2, 2);
        assert!(got.contains(&(6, 1, PassedDown { position: 6 })));
        assert!(got.contains(&(7, 2, PassedDown { position: 7 })));
        // winner of both, far from the places: one is enough
        let got = both(15, 15);
        assert!(got.contains(&(15, 1, Cup)) && got.contains(&(6, 2, League { position: 6 })));
    }

    #[test]
    fn performance_spot_goes_to_fifth() {
        let (got, _) = allocate(&conf(), nation(1, true), &table(20), won(9), &[]);
        assert!(ids(&got).contains(&(5, 0, Performance { position: 5 })));
        assert!(ids(&got).contains(&(6, 1, PassedDown { position: 6 })));
    }

    #[test]
    fn fifth_keeps_the_performance_spot_when_it_also_won_the_cup() {
        let (got, _) = allocate(&conf(), nation(1, true), &table(20), won(5), &[]);
        assert!(ids(&got).contains(&(5, 0, Performance { position: 5 })));
        assert!(ids(&got).contains(&(7, 1, PassedDown { position: 7 })));
        assert!(ids(&got).contains(&(8, 2, PassedDown { position: 8 })));
    }

    #[test]
    fn club_takes_only_its_best_berth() {
        // Holder of the first competition, second in its league: the title berth is freed.
        let (got, vacated) = allocate(&conf(), nation(1, false), &table(20), won(9), &[(0, 2)]);
        assert_eq!(vacated, [0]);
        assert_eq!(got.iter().filter(|a| a.team == 2).count(), 1);
        // Same holder, eighth: it takes the title berth, national places do not move.
        let (got, vacated) = allocate(&conf(), nation(1, false), &table(20), won(9), &[(0, 8)]);
        assert!(vacated.is_empty());
        assert!(ids(&got).contains(&(8, 0, Titleholder { competition: 0 })));
        assert_eq!(got.len(), 8);
    }

    #[test]
    fn titleholder_loses_its_lesser_national_place_for_everyone() {
        // As in 2021: the holder of the second competition finished in the place worth the third
        // one; the next club did not inherit it.
        let (got, vacated) = allocate(&conf(), nation(1, false), &table(20), won(9), &[(1, 6)]);
        assert!(vacated.is_empty());
        assert!(ids(&got).contains(&(6, 0, Titleholder { competition: 1 })));
        assert!(got.iter().all(|a| a.berth.competition != 2 && a.team != 7));
    }

    #[test]
    fn short_table_leaves_places_empty() {
        let (got, _) = allocate(
            &conf(),
            nation(1, false),
            &table(3),
            Winners::default(),
            &[],
        );
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn lowest_rank_only_has_its_cup_place() {
        let berths = domestic_berths(&conf(), nation(55, false));
        assert_eq!(berths.len(), 1);
        assert_eq!(berths[0].1, Place::Cup);
        assert_eq!(berths[0].0.stage, Stage::Q1);
    }

    #[test]
    fn freed_third_titleholder_berth_moves_cup_winners_up_one_rank() {
        // 2025-26: rank 34 moved up from the third to the second competition, and so on.
        let conf = conf();
        let cup = |rank: u8, vacated: &[u8]| {
            let berths = domestic_berths(&conf, access_rank(&conf, rank, false, vacated));
            let (berth, _) = *berths.iter().find(|(_, p)| *p == Place::Cup).unwrap();
            (berth.competition, berth.stage)
        };
        assert_eq!(cup(7, &[2]), (1, Stage::League));
        assert_eq!(cup(8, &[]), (1, Stage::Playoff));
        assert_eq!(cup(8, &[2]), (1, Stage::League));
        assert_eq!(cup(13, &[2]), (1, Stage::Playoff));
        assert_eq!(cup(16, &[2]), (1, Stage::Q3));
        assert_eq!(cup(34, &[]), (2, Stage::Q2));
        assert_eq!(cup(34, &[2]), (1, Stage::Q1));
        assert_eq!(cup(34, &[0, 1]), (2, Stage::Q2));
        assert_eq!(cup(39, &[2]), (2, Stage::Q2));
    }
}
