//! What clubs know of the players of the others, and how their scouts learn more.

use serde::{Deserialize, Serialize};

use crate::economy::Curve;
use crate::rules::{RulesError, ensure};

/// `data/scouting.toml`. Shares are in thousandths: 0 for nothing, 1 000 for all there is to know.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoutingRules {
    /// Known of a player nobody went to see, by where he plays: the division of the club, its nation, another one,
    /// no club at all.
    pub division: u16,
    pub nation: u16,
    pub abroad: u16,
    pub free: u16,
    /// By his reputation, wherever he plays.
    pub fame: Curve,
    /// Share of it left for a boy of an academy.
    pub academy: u16,
    /// Of a former player, by days since he left.
    pub former: Curve,
    /// How wrong the club may be about his level and his attributes, in tenths, by what it knows.
    pub margin: Curve,
    /// The same for his potential, as a share of that.
    pub potential: u16,
    /// What a whole match teaches, as a share of what is left to learn.
    pub viewing: u16,
    /// By the skill of the head scout.
    pub skill: Curve,
    /// Of a player who came off the bench.
    pub bench: u16,
    /// Players a scout watches at once without missing anything.
    pub focus: u8,
    /// What a report is still worth, by days since he was last seen.
    pub fade: Curve,
    /// Scouts of a club, by its reputation.
    pub recruiters: Curve,
    /// A scout sees so many matches a week, or follows so many players.
    pub matches: u8,
    /// Known from which a report is complete.
    pub complete: u16,
    /// Reports a club keeps at most.
    pub kept: u16,
    /// Times a club of the computer watches a player before an offer.
    pub checks: u8,
}

impl ScoutingRules {
    /// What is known once `more` is added to `known`: each teaches its share of what the other leaves.
    pub fn both(known: i64, more: i64) -> i64 {
        1_000 - (1_000 - known) * (1_000 - more) / 1_000
    }

    /// Learnt from one match: `share` of it watched with all attention, for a head scout of this skill.
    pub fn lesson(&self, skill: i64, share: i64) -> i64 {
        (i64::from(self.viewing) * self.skill.at(skill) / 1_000 * share / 1_000).min(900)
    }

    pub(crate) fn check(&self) -> Result<(), RulesError> {
        let shares = [
            ("division", self.division),
            ("nation", self.nation),
            ("abroad", self.abroad),
            ("free", self.free),
            ("academy", self.academy),
            ("viewing", self.viewing),
            ("bench", self.bench),
        ];
        for (key, share) in shares {
            ensure(share <= 1_000, key, format!("{share} : au plus 1 000"))?;
        }
        for (key, curve, most) in [
            ("fame", &self.fame, 1_000),
            ("former", &self.former, 1_000),
            ("margin", &self.margin, 100),
            ("skill", &self.skill, 4_000),
            ("fade", &self.fade, 1_000),
            ("recruiters", &self.recruiters, 100),
        ] {
            curve.check(key)?;
            let held = curve.0.iter().all(|p| p[1] <= most);
            ensure(held, key, format!("au plus {most}"))?;
        }
        let falls = self.margin.0.windows(2).all(|p| p[0][1] >= p[1][1]);
        ensure(
            falls && self.margin.0.iter().all(|p| p[1] > 0),
            "margin",
            "la marge ne monte jamais, et il en reste toujours une",
        )?;
        ensure(self.potential <= 5_000, "potential", "au plus 5 000")?;
        let some = [
            ("focus", self.focus.into()),
            ("matches", self.matches.into()),
            ("kept", self.kept),
        ];
        for (key, count) in some {
            ensure(count > 0, key, "au moins 1")?;
        }
        ensure(
            (1..=1_000).contains(&self.complete),
            "complete",
            "de 1 à 1 000",
        )
    }
}
