//! Continental competitions: opening, draws, league phase, bracket, coefficients.

mod coefficient;
mod open;

use ofm_core::Date;
use ofm_rules::Confederation;
use ofm_world::{EditionId, Reason, TeamId, World};

pub use coefficient::{club_coefficient, nation_coefficient, nation_ranking, nation_season_value};
pub(crate) use open::open;

use crate::Due;

/// The rules of a world that holds continental competitions.
fn confederation(w: &World) -> &Confederation {
    (w.rules.continental.as_ref()).expect("a continental season comes with its rules")
}

/// Continental dues of a world, derived from its tables: the next opening.
pub(crate) fn pending(w: &World) -> Vec<(Date, Due)> {
    let Some(conf) = &w.rules.continental else {
        return Vec::new();
    };
    // The generator invents a first season, so that there is always a last one.
    let Some(last) = w.continental_seasons().last() else {
        return Vec::new();
    };
    let next = w.seasons[last.index()].start.ymd().0 + 1;
    let on = conf.open.resolve(next).max(w.meta.today);
    vec![(on, Due::ContinentalOpen(next))]
}

/// The winner of an edition, once known.
fn winner(w: &World, edition: EditionId) -> Option<TeamId> {
    (w.outcomes_of(edition).iter())
        .map(|o| &w.outcomes[o.index()])
        .find(|o| matches!(o.reason, Reason::Won { .. }))
        .map(|o| o.team)
}
