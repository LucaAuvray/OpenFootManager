//! What each position asks of a player, read from `data/match.toml`. His level, the shape of his attributes and the way
//! he progresses all come from this one table.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::development::Family;
use crate::rules::{RulesError, ensure};
use crate::{Attr, Position};

/// Most a position may ask of an attribute.
const MOST: u8 = 9;

type ByAttr = BTreeMap<Attr, [u8; Position::COUNT]>;

/// By position, then by attribute.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "ByAttr", into = "ByAttr")]
struct Needs([[u8; Attr::COUNT]; Position::COUNT]);

impl From<ByAttr> for Needs {
    fn from(rows: ByAttr) -> Needs {
        let mut needs = Needs::default();
        for (attr, row) in rows {
            for (of, need) in needs.0.iter_mut().zip(row) {
                of[attr as usize] = need;
            }
        }
        needs
    }
}

impl From<Needs> for ByAttr {
    fn from(needs: Needs) -> ByAttr {
        (Attr::ALL.into_iter())
            .map(|a| (a, needs.0.map(|of| of[a as usize])))
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Positions {
    /// Usual height, in centimetres.
    pub height: [u8; Position::COUNT],
    /// Thousandths of a point between two attributes when the position asks one step more of the first.
    pub specialised: u16,
    needs: Needs,
}

impl Positions {
    /// What a position asks of each attribute: 0 when it does not count.
    pub fn needs(&self, at: Position) -> &[u8; Attr::COUNT] {
        &self.needs.0[at as usize]
    }

    /// Sum of the attributes, each as many times as the position needs it, and how many times in all.
    pub fn weigh(&self, attrs: &[u8; Attr::COUNT], at: Position) -> (u32, u32) {
        let (mut sum, mut all) = (0, 0);
        for (&value, &need) in attrs.iter().zip(self.needs(at)) {
            sum += u32::from(value) * u32::from(need);
            all += u32::from(need);
        }
        (sum, all)
    }

    /// Level in a position he knows, in tenths.
    pub fn level(&self, attrs: &[u8; Attr::COUNT], at: Position) -> i32 {
        let (sum, all) = self.weigh(attrs, at);
        (sum * 10 / all) as i32
    }

    /// Share of a level that comes from a family of attributes: its part, and the whole.
    pub fn share(&self, at: Position, family: Family) -> (i64, i64) {
        let needs = self.needs(at);
        let sum = |all: &mut dyn Iterator<Item = u8>| all.map(i64::from).sum::<i64>();
        (
            sum(&mut family.attrs().iter().map(|&a| needs[a as usize])),
            sum(&mut needs.iter().copied()),
        )
    }

    /// How far above his level an attribute of a player of this position usually is, in thousandths of a point. Weighed
    /// by the needs, these gaps make up for each other: two players of a level are worth the same, whatever they play.
    pub fn apart(&self, at: Position, attr: Attr) -> i32 {
        let needs = self.needs(at).map(i32::from);
        let (all, squares) = (needs.iter()).fold((0, 0), |(a, s), n| (a + n, s + n * n));
        i32::from(self.specialised) * (needs[attr as usize] * all - squares) / all
    }

    pub(crate) fn check(&self) -> Result<(), RulesError> {
        ensure(
            self.height.iter().all(|h| (150..=210).contains(h)),
            "positions.height",
            "entre 150 et 210 cm",
        )?;
        ensure(
            self.specialised <= 1_500,
            "positions.specialised",
            "1 500 au plus",
        )?;
        for a in Attr::ALL {
            let name = toml::Value::try_from(a).ok();
            let name = name.as_ref().and_then(toml::Value::as_str);
            let key = format!("positions.needs.{}", name.unwrap_or_default());
            let needs = self.needs.0.map(|of| of[a as usize]);
            ensure(
                needs.iter().all(|n| *n <= MOST),
                &key,
                format!("de 0 à {MOST}"),
            )?;
            // the attributes of a goalkeeper are not those of the others
            let wrong = Position::ALL.into_iter().any(|at| {
                let keeper = at == Position::Goalkeeper;
                needs[at as usize] > 0 && keeper != Attr::GOALKEEPING.contains(&a)
            });
            ensure(
                !wrong,
                &key,
                "un gardien est jugé sur ses seules qualités de gardien, les autres sur les autres",
            )?;
        }
        for at in Position::ALL {
            ensure(
                self.needs(at).iter().any(|n| *n > 0),
                "positions.needs",
                format!("rien n'est demandé au poste {at:?}"),
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleSet;
    use crate::rules::data_dir;

    fn shipped() -> Positions {
        let rules = RuleSet::load_dir(&data_dir()).unwrap();
        rules.matches.positions
    }

    #[test]
    fn players_of_a_level_are_worth_the_same_whatever_they_play() {
        let positions = shipped();
        for at in Position::ALL {
            let gap: i64 = (Attr::ALL.into_iter())
                .map(|a| {
                    i64::from(positions.needs(at)[a as usize]) * i64::from(positions.apart(at, a))
                })
                .sum();
            let all = positions.share(at, Family::Technical).1;
            assert!((gap / all).abs() <= 1, "{at:?} : {gap} pour {all}");
        }
    }

    #[test]
    fn a_point_counts_where_the_position_needs_it() {
        let positions = shipped();
        let with = |a: Attr, at: Position| {
            let mut attrs = [10; Attr::COUNT];
            attrs[a as usize] = 20;
            positions.level(&attrs, at)
        };
        use Position::{CentreBack, Goalkeeper, Striker};
        assert!(with(Attr::Shooting, Striker) > with(Attr::Tackling, Striker) + 3);
        assert!(with(Attr::Tackling, CentreBack) > with(Attr::Shooting, CentreBack) + 3);
        assert_eq!(with(Attr::Shooting, Goalkeeper), 100);
        assert_eq!(positions.level(&[7; Attr::COUNT], Striker), 70);
        assert!(positions.apart(Striker, Attr::Shooting) > 1_500);
        assert!(positions.apart(Striker, Attr::Tackling) < -2_000);
    }

    #[test]
    fn a_position_that_makes_no_sense_is_refused() {
        let refused = |change: fn(&mut Positions), key: &str| {
            let mut positions = shipped();
            change(&mut positions);
            let e = positions.check().expect_err("refused");
            assert!(e.key.starts_with(key), "{e}");
        };
        let nothing = |p: &mut Positions| p.needs.0[Position::Winger as usize] = [0; Attr::COUNT];
        refused(nothing, "positions.needs");
        let too_much = |p: &mut Positions| p.needs.0[1][Attr::Heading as usize] = 10;
        refused(too_much, "positions.needs.heading");
        let keeping = |p: &mut Positions| p.needs.0[1][Attr::Handling as usize] = 1;
        refused(keeping, "positions.needs.handling");
        refused(|p| p.height[3] = 90, "positions.height");
        refused(|p| p.specialised = 5_000, "positions.specialised");
    }
}
