//! Coefficients of nations and clubs over the last seasons, and the ranking they give.

use std::cmp::Reverse;
use std::ops::RangeInclusive;

use ofm_world::{NationId, TeamId, World};

use super::confederation;

/// Value of the continental season starting in `year` for a nation; 0 if it did not play it.
pub fn nation_season_value(w: &World, nation: NationId, year: i32) -> u32 {
    (w.nation_coefficients_of(nation))
        .find(|c| c.year == year)
        .map_or(0, |c| c.points)
}

/// The seasons summed into the coefficients at the end of the one starting in `last`.
fn years(w: &World, last: i32) -> RangeInclusive<i32> {
    last - i32::from(confederation(w).seasons) + 1..=last
}

/// Coefficient of a nation at the end of the season starting in `last`.
pub fn nation_coefficient(w: &World, nation: NationId, last: i32) -> u32 {
    years(w, last)
        .map(|year| nation_season_value(w, nation, year))
        .sum()
}

/// Nations from the best coefficient to the worst; the latest season settles a tie, then the one
/// before, and so on.
pub fn nation_ranking(w: &World, last: i32) -> Vec<NationId> {
    let mut ranking: Vec<NationId> = (0..w.nations.len()).map(NationId::from_index).collect();
    ranking.sort_by_cached_key(|&n| {
        let latest_first: Vec<u32> = (years(w, last).rev())
            .map(|year| nation_season_value(w, n, year))
            .collect();
        (Reverse((nation_coefficient(w, n, last), latest_first)), n)
    });
    ranking
}

/// Coefficient of a club at the end of the season starting in `last`.
pub fn club_coefficient(w: &World, team: TeamId, last: i32) -> u32 {
    let years = years(w, last);
    let own = (w.club_coefficients_of(team))
        .filter(|c| years.contains(&c.year))
        .map(|c| c.points)
        .sum();
    let nation = nation_coefficient(w, w.nation_of_team(team), last);
    ofm_rules::club_coefficient(own, nation, confederation(w).club_share_permille)
}

#[cfg(test)]
mod tests {
    use ofm_world::{GenParams, NationId, TeamId, WorldSize, generate};

    use super::*;
    use crate::test_support::rules;

    #[test]
    fn ranking_sums_five_seasons_and_breaks_ties_on_the_latest() {
        let mut w = generate(&GenParams::preset(WorldSize::Standard), &rules(), 42);
        for c in &mut w.nation_coefficients {
            c.points = 1_000;
        }
        let set = |w: &mut World, nation: u32, year: i32, points: u32| {
            let row = (w.nation_coefficients.iter_mut())
                .find(|c| c.nation == NationId(nation) && c.year == year)
                .unwrap();
            row.points = points;
        };
        // Nations 3 and 5 tie at 6 000; nation 5 did better in the latest season.
        set(&mut w, 3, 2021, 2_000);
        set(&mut w, 5, 2024, 2_000);
        // Out of the five seasons to 2024.
        set(&mut w, 7, 2025, 90_000);
        let ranking = nation_ranking(&w, 2024);
        assert_eq!(ranking[..3], [NationId(5), NationId(3), NationId(0)]);
        assert_eq!(nation_coefficient(&w, NationId(3), 2024), 6_000);
        assert_eq!(nation_ranking(&w, 2025)[0], NationId(7));
    }

    #[test]
    fn club_coefficient_is_at_least_a_fifth_of_its_nation() {
        let w = generate(&GenParams::preset(WorldSize::Standard), &rules(), 42);
        let known = w.club_coefficients[0].team;
        let own: u32 = (w.club_coefficients_of(known))
            .filter(|c| (2021..=2025).contains(&c.year))
            .map(|c| c.points)
            .sum();
        assert_eq!(club_coefficient(&w, known, 2025), own);
        // A club that never played: the share of its nation.
        let nation = w.nation_of_team(known);
        let unknown = (0..w.teams.len() as u32)
            .map(TeamId)
            .find(|&t| w.nation_of_team(t) == nation && w.club_coefficients_of(t).next().is_none())
            .unwrap();
        let share = nation_coefficient(&w, nation, 2025) / 5;
        assert_eq!(club_coefficient(&w, unknown, 2025), share);
    }
}
