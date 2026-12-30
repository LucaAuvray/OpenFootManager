//! The ranking of the nations, read from every match they played: nothing of it is stored.

use std::cmp::Reverse;

use ofm_core::Date;
use ofm_rules::{NationsFormat, Stage};
use ofm_world::{Fixture, NationId, World};

use super::rules_of;

/// Points are counted in hundredths: a match between two nations of a level moves few of them.
const POINT: i32 = 100;

/// What a match matters.
fn weight(w: &World, f: &Fixture) -> i32 {
    let Some(c) = rules_of(w, f.edition) else {
        return w
            .rules
            .international
            .as_ref()
            .map_or(0, |r| r.ranking.friendly);
    };
    let first = match c.format {
        NationsFormat::Divisions => Stage::League,
        NationsFormat::Qualified => Stage::Playoff,
    };
    c.weight[usize::from(f.round > first.round())]
}

/// The nations by the matches they had played on the morning of `on`, the strongest first, with
/// their points. Empty in a world without a team for each nation.
pub fn world_ranking(w: &World, on: Date) -> Vec<(NationId, i32)> {
    let Some(rules) = w.rules.international.as_ref() else {
        return Vec::new();
    };
    let mut nations: Vec<NationId> = (0..w.nations.len())
        .map(NationId::from_index)
        .filter(|n| w.national_team(*n).is_some())
        .collect();
    nations.sort_by_key(|n| (w.nations[n.index()].strength, *n)); // 1 is the strongest
    let mut points = vec![0; w.nations.len()];
    for (i, n) in nations.iter().enumerate() {
        points[n.index()] = (rules.ranking.best - rules.ranking.step * i as i32) * POINT;
    }
    let mut matches: Vec<_> = (w.international_seasons().iter())
        .flat_map(|s| w.editions_of_season(*s))
        .flat_map(|e| w.fixtures_of(*e))
        .filter(|f| w.fixtures[f.index()].score.is_some() && w.fixtures[f.index()].date < on)
        .collect();
    matches.sort_by_key(|f| (w.fixtures[f.index()].date, **f));
    for f in matches {
        let f = &w.fixtures[f.index()];
        let [home, away] = [f.home, f.away].map(|t| w.nation_of_team(t).index());
        let (scored, conceded) = f.score.as_ref().expect("played").total();
        // a shoot-out is a draw
        let result = match scored.cmp(&conceded) {
            std::cmp::Ordering::Greater => 1_000,
            std::cmp::Ordering::Equal => 500,
            std::cmp::Ordering::Less => 0,
        };
        let gap = i64::from((points[home] - points[away]) / POINT);
        let expected = rules.ranking.expected.at(gap) as i32;
        let won = weight(w, f) * (result - expected) / (1_000 / POINT);
        points[home] += won;
        points[away] -= won;
    }
    nations.sort_by_key(|n| Reverse(points[n.index()])); // stable: the strongest at first
    (nations.into_iter())
        .map(|n| (n, points[n.index()] / POINT))
        .collect()
}
