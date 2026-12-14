//! Coefficient scales, in thousandths of a point, truncated as in reality.

use crate::bracket::bracket_size;
use crate::continental::{Confederation, ContinentalCompetition, Stage};
use std::cmp::Ordering;

/// Nation points of one match, extra time included: halved in qualifying.
pub fn nation_match_points(
    conf: &Confederation,
    stage: Stage,
    goals_for: u8,
    goals_against: u8,
) -> u32 {
    let points = match goals_for.cmp(&goals_against) {
        Ordering::Greater => conf.win,
        Ordering::Equal => conf.draw,
        Ordering::Less => 0,
    };
    if stage.is_qualifying() {
        points / 2
    } else {
        points
    }
}

/// Club points of one match: none in qualifying.
pub fn club_match_points(
    conf: &Confederation,
    stage: Stage,
    goals_for: u8,
    goals_against: u8,
) -> u32 {
    if stage.is_qualifying() {
        0
    } else {
        nation_match_points(conf, stage, goals_for, goals_against)
    }
}

/// Participation and place bonus of the league phase, `size` being the size played. The places
/// follow the bracket (`bracket_size`): direct qualifiers earn `step_high` per place over the
/// last of them, play-off teams `step_low` per place over the last of them.
pub fn league_phase_bonus(c: &ContinentalCompetition, rank: u16, size: u16) -> u32 {
    let b = bracket_size(u32::from(size));
    let rank = u32::from(rank);
    let place = if rank > b * 3 / 2 {
        0
    } else if rank > b / 2 {
        (b * 3 / 2 + 1 - rank) * c.bonus.step_low
    } else {
        b * c.bonus.step_low + (b / 2 + 1 - rank) * c.bonus.step_high
    };
    c.bonus.participation + place
}

/// Bonus for reaching a knockout round, from the last 16.
pub fn knockout_bonus(c: &ContinentalCompetition, stage: Stage) -> u32 {
    if (Stage::Last16..=Stage::Final).contains(&stage) {
        c.bonus.knockout_round
    } else {
        0
    }
}

/// A season's value: points shared by the clubs engaged, truncated.
pub fn season_value(total: u64, clubs: u32) -> u32 {
    if clubs == 0 {
        0
    } else {
        u32::try_from(total / u64::from(clubs)).expect("a season value fits in u32")
    }
}

/// A club's coefficient: its own points, or a share of its nation's if that is more.
pub fn club_coefficient(own: u32, nation: u32, share_permille: u16) -> u32 {
    own.max(nation * u32::from(share_permille) / 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleSet;
    use crate::rules::data_dir;

    fn shipped_conf() -> Confederation {
        RuleSet::load_dir(&data_dir()).unwrap().continental.unwrap()
    }

    #[test]
    fn real_league_phase_bonuses() {
        let conf = shipped_conf();
        let (c1, c2, c3) = (
            &conf.competitions[0],
            &conf.competitions[1],
            &conf.competitions[2],
        );
        assert_eq!(league_phase_bonus(c1, 1, 36), 12_000);
        assert_eq!(league_phase_bonus(c1, 8, 36), 10_250);
        assert_eq!(league_phase_bonus(c1, 9, 36), 10_000);
        assert_eq!(league_phase_bonus(c1, 24, 36), 6_250);
        assert_eq!(league_phase_bonus(c1, 25, 36), 6_000);
        assert_eq!(league_phase_bonus(c2, 1, 36), 6_000);
        assert_eq!(league_phase_bonus(c3, 1, 36), 4_000);
        assert_eq!(league_phase_bonus(c3, 9, 36), 2_000);
        assert_eq!(league_phase_bonus(c3, 24, 36), 125);
    }

    #[test]
    fn smaller_league_phase_scales_on_its_bracket() {
        let c1 = &shipped_conf().competitions[0];
        // 16 teams: a bracket of 8, places 1-4 go straight through, 5-12 play the play-offs.
        assert_eq!(league_phase_bonus(c1, 1, 16), 6_000 + 8 * 250 + 4 * 250);
        assert_eq!(league_phase_bonus(c1, 12, 16), 6_000 + 250);
        assert_eq!(league_phase_bonus(c1, 13, 16), 6_000);
    }

    #[test]
    fn match_points_halve_in_qualifying() {
        let conf = shipped_conf();
        assert_eq!(nation_match_points(&conf, Stage::Q2, 2, 1), 1_000);
        assert_eq!(nation_match_points(&conf, Stage::Q2, 1, 1), 500);
        assert_eq!(nation_match_points(&conf, Stage::Q2, 0, 1), 0);
        assert_eq!(nation_match_points(&conf, Stage::League, 3, 0), 2_000);
        assert_eq!(club_match_points(&conf, Stage::Q2, 2, 1), 0);
        assert_eq!(club_match_points(&conf, Stage::Semi, 2, 2), 1_000);
        assert_eq!(knockout_bonus(&conf.competitions[0], Stage::Quarter), 1_500);
        assert_eq!(
            knockout_bonus(&conf.competitions[0], Stage::KnockoutPlayoff),
            0
        );
    }

    #[test]
    fn season_value_truncates_and_club_floor_applies() {
        assert_eq!(season_value(8_000, 3), 2_666);
        assert_eq!(season_value(5_000, 0), 0);
        assert_eq!(club_coefficient(4_000, 30_000, 200), 6_000);
        assert_eq!(club_coefficient(9_000, 30_000, 200), 9_000);
    }
}
