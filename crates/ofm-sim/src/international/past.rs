//! The caps the players of a new world already have.

use std::cmp::Reverse;

use ofm_core::{Rng, Stream};
use ofm_world::{CompetitionKind, NationId, PersonId, PlayerSeason, World};

use super::{add_edition, find, rules};

/// Players of a nation with a past in its team.
const INTERNATIONALS: usize = 40;
/// Mean rating written for them, in hundredths.
const RATING: u32 = 680;

/// Gives the best players of each nation the caps of their age, in friendlies of the year before.
pub(crate) fn invent(w: &mut World) {
    let Some(rules) = rules(w).map(|r| r.past.clone()) else {
        return;
    };
    let today = w.meta.today;
    let mut best: Vec<Vec<(i32, PersonId)>> = vec![Vec::new(); w.nations.len()];
    for (i, p) in w.persons.iter().enumerate() {
        if p.is_player() && p.birth.age_on(today) >= rules.debut.into() {
            best[p.nation.index()].push((p.ability(&w.rules), PersonId::from_index(i)));
        }
    }
    let competition = find(w, CompetitionKind::Friendly, 0);
    let (start, end) = (today.add_days(-365), today.add_days(-1));
    let edition = add_edition(w, competition, start, end, true);
    for (n, mut players) in best.into_iter().enumerate() {
        let Some(team) = w.national_team(NationId::from_index(n)) else {
            continue; // a country without a league
        };
        players.sort_unstable_by_key(|&(ability, p)| (Reverse(ability), p));
        for (_, person) in players.into_iter().take(INTERNATIONALS) {
            let p = &w.persons[person.index()];
            let position = p.best_position();
            let mut rng =
                Rng::substream(w.meta.seed, Stream::Nations, 1 << 47 | u64::from(person.0));
            let years = p.birth.age_on(today) - i32::from(rules.debut);
            let [few, many] = rules.per_year.map(i32::from);
            let caps = (1..=years).map(|_| rng.range(few, many)).sum::<i32>() as u16;
            let odds = rules.goals.iter().find(|g| g.0 == position);
            let odds = odds.map_or(0, |g| u32::from(g.1));
            let goals = (0..caps).filter(|_| rng.below(1_000) < odds).count() as u16;
            if caps == 0 {
                continue;
            }
            let row = w.open_player_season(person, team, edition);
            let matches = u32::from(caps);
            w.player_seasons[row.index()] = PlayerSeason {
                person,
                team,
                edition,
                matches: caps,
                starts: caps,
                minutes: (matches * 80).min(u16::MAX.into()) as u16,
                goals,
                assists: 0,
                yellows: 0,
                reds: 0,
                ratings: matches * RATING,
                detail: None,
            };
        }
    }
    let season = w.editions[edition.index()].season;
    w.sort_player_seasons(season);
}
