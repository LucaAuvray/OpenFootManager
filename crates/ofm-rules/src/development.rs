//! How players grow, train, tire and decline: the settings of `data/development.toml`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::economy::Curve;
use crate::rules::{RulesError, ensure};
use crate::{Attr, Position};

/// A group of attributes that grow and decline together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Family {
    Technical,
    Mental,
    Physical,
    Goalkeeping,
}

impl Family {
    pub const COUNT: usize = 4;
    pub const ALL: [Family; Family::COUNT] = [
        Family::Technical,
        Family::Mental,
        Family::Physical,
        Family::Goalkeeping,
    ];

    /// Its attributes, which follow each other in `Attr::ALL`.
    pub fn attrs(self) -> &'static [Attr] {
        let (start, end) = match self {
            Family::Technical => (0, Attr::Aggression as usize),
            Family::Mental => (Attr::Aggression as usize, Attr::Acceleration as usize),
            Family::Physical => (Attr::Acceleration as usize, Attr::ShotStopping as usize),
            Family::Goalkeeping => (Attr::ShotStopping as usize, Attr::COUNT),
        };
        &Attr::ALL[start..end]
    }
}

/// What sets two players apart, drawn once for all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterRules {
    /// Months a body may be ahead of its age or behind it.
    pub early_or_late: u8,
    /// How far from 1 000 the share of training a player turns to good account may be.
    pub earnest: u16,
    pub frail: u16,
}

/// What multiplies the gain of a player, in thousandths.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrowthFactors {
    /// By share of the minutes of his team, in per cent.
    pub playing_time: Curve,
    /// By level of the squad above his own, in tenths.
    pub company: Curve,
    /// By skill of the staff.
    pub staff: Curve,
    /// By load, in hundredths of a match.
    pub load: Curve,
    /// Without a club: replaces the four others and the training.
    pub unattached: u16,
}

/// Growth and decline of a family of attributes, by age.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyRules {
    /// Its weight when the gain is shared out.
    pub share: Curve,
    /// Thousandths of a point an attribute gains in a year on top of the potential.
    pub extra: Curve,
    /// Thousandths of a point an attribute loses in a year.
    pub loss: Curve,
    /// Weight of the attributes that go faster than the others; 1 for those left out.
    #[serde(default)]
    pub fragile: BTreeMap<Attr, u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyTable {
    pub technical: FamilyRules,
    pub mental: FamilyRules,
    pub physical: FamilyRules,
    pub goalkeeping: FamilyRules,
}

impl FamilyTable {
    pub fn of(&self, family: Family) -> &FamilyRules {
        match family {
            Family::Technical => &self.technical,
            Family::Mental => &self.mental,
            Family::Physical => &self.physical,
            Family::Goalkeeping => &self.goalkeeping,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Programme {
    #[default]
    Rest,
    Recovery,
    Physical,
    Technical,
    Tactical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intensity {
    Light,
    #[default]
    Normal,
    Hard,
}

/// What a programme brings to each family, in thousandths, and its length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgrammeRules {
    pub technical: u16,
    pub mental: u16,
    pub physical: u16,
    pub goalkeeping: u16,
    /// Tenths of an hour.
    pub hours: u8,
}

impl ProgrammeRules {
    pub fn gain(&self, family: Family) -> i64 {
        i64::from(match family {
            Family::Technical => self.technical,
            Family::Mental => self.mental,
            Family::Physical => self.physical,
            Family::Goalkeeping => self.goalkeeping,
        })
    }
}

/// Thousandths of the usual gain, and of the usual risk of injury.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntensityRules {
    pub gain: u16,
    pub risk: u16,
}

pub const PROGRAMMES_PER_WEEK: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeekPlan {
    pub programmes: [Programme; PROGRAMMES_PER_WEEK],
    pub intensity: Intensity,
}

/// What a week of a team is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WeekKind {
    /// Between two seasons.
    Holiday,
    /// Before the first match of a season, or after a long winter break.
    Preparation,
    /// No match.
    Free,
    Single,
    Double,
    /// Three matches or more.
    Crowded,
}

impl WeekKind {
    /// Weeks a coach plans: all but the holidays.
    pub const PLANNED: [WeekKind; 5] = [
        WeekKind::Preparation,
        WeekKind::Free,
        WeekKind::Single,
        WeekKind::Double,
        WeekKind::Crowded,
    ];
}

/// A coach's own week for each of `WeekKind::PLANNED`.
pub type Weeks = [WeekPlan; WeekKind::PLANNED.len()];

/// Work of a player on his own, in thousandths of what the week brings: to the family he works on,
/// and to the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusRules {
    pub gain: u16,
    pub others: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgrammeTable {
    pub rest: ProgrammeRules,
    pub recovery: ProgrammeRules,
    pub physical: ProgrammeRules,
    pub technical: ProgrammeRules,
    pub tactical: ProgrammeRules,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntensityTable {
    pub light: IntensityRules,
    pub normal: IntensityRules,
    pub hard: IntensityRules,
}

/// The week a computer-run coach chooses for each kind.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeekTable {
    pub holiday: WeekPlan,
    pub preparation: WeekPlan,
    pub free: WeekPlan,
    pub single: WeekPlan,
    pub double: WeekPlan,
    pub crowded: WeekPlan,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingRules {
    pub programmes: ProgrammeTable,
    pub intensities: IntensityTable,
    pub weeks: WeekTable,
    pub focus: FocusRules,
}

impl TrainingRules {
    pub fn programme(&self, programme: Programme) -> &ProgrammeRules {
        let t = &self.programmes;
        match programme {
            Programme::Rest => &t.rest,
            Programme::Recovery => &t.recovery,
            Programme::Physical => &t.physical,
            Programme::Technical => &t.technical,
            Programme::Tactical => &t.tactical,
        }
    }

    pub fn intensity(&self, intensity: Intensity) -> &IntensityRules {
        let t = &self.intensities;
        match intensity {
            Intensity::Light => &t.light,
            Intensity::Normal => &t.normal,
            Intensity::Hard => &t.hard,
        }
    }

    pub fn week(&self, kind: WeekKind) -> &WeekPlan {
        let t = &self.weeks;
        match kind {
            WeekKind::Holiday => &t.holiday,
            WeekKind::Preparation => &t.preparation,
            WeekKind::Free => &t.free,
            WeekKind::Single => &t.single,
            WeekKind::Double => &t.double,
            WeekKind::Crowded => &t.crowded,
        }
    }

    /// What a week brings to a family, in thousandths of a usual one.
    pub fn gain(&self, plan: &WeekPlan, family: Family) -> i64 {
        let sum: i64 = (plan.programmes.iter())
            .map(|p| self.programme(*p).gain(family))
            .sum();
        sum * i64::from(self.intensity(plan.intensity).gain) / (1_000 * PROGRAMMES_PER_WEEK as i64)
    }

    /// Tenths of an hour spent training in a week.
    pub fn hours(&self, plan: &WeekPlan) -> i64 {
        (plan.programmes.iter())
            .map(|p| i64::from(self.programme(*p).hours))
            .sum()
    }
}

/// Matches of the last weeks, as they weigh on a player: hundredths of a full match.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadRules {
    /// What is left of it a day later, in thousandths.
    pub kept: u16,
    /// Most energy a player gets back, in thousandths, by load.
    pub energy: Curve,
    /// Risk of injury, in thousandths, by load.
    pub risk: Curve,
}

impl LoadRules {
    /// What is left of `load` after `days`.
    pub fn after(&self, load: u16, days: i32) -> u16 {
        let mut left = u32::from(load) * 1_000; // in thousandths of its unit: small loads fade too
        for _ in 0..days.max(0) {
            if left < 1_000 {
                return 0;
            }
            left = (u64::from(left) * u64::from(self.kept) / 1_000) as u32;
        }
        (left / 1_000) as u16
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MedicalRules {
    /// Injuries in a million hours of training.
    pub training: u32,
    /// Risk by age, and by skill of the staff, in thousandths.
    pub age: Curve,
    pub staff: Curve,
    /// Days after a return when the same injury threatens, and the risk meanwhile.
    pub relapse_days: u16,
    pub relapse_risk: u16,
    /// Days out from which the body suffers.
    pub long_absence: u16,
    /// Thousandths of a point a physical attribute loses in a year of long absence.
    pub rust: u16,
    /// Days a player takes to come back from one, and the most energy he has meanwhile.
    pub comeback_days: u16,
    pub comeback_energy: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Development {
    /// Thousandths of the gap between ability and potential closed in a year, by age.
    pub pace: Curve,
    /// Months added to the age of the body, by position.
    pub maturity: BTreeMap<Position, i8>,
    /// How wrong clubs may be about the potential of a player, in tenths of a level, by age.
    pub misjudged: Curve,
    pub character: CharacterRules,
    pub factors: GrowthFactors,
    pub families: FamilyTable,
    pub training: TrainingRules,
    pub load: LoadRules,
    pub medical: MedicalRules,
}

impl Development {
    pub(crate) fn check(&self) -> Result<(), RulesError> {
        let curve = |key: &str, curve: &Curve, most: i64| {
            curve.check(key)?;
            ensure(
                curve.0.iter().all(|p| p[1] <= most),
                key,
                format!("au plus {most}"),
            )
        };
        let at_most = |key: &str, value: u16, most: u16| {
            ensure(value <= most, key, format!("{value} : au plus {most}"))
        };
        curve("pace", &self.pace, 1_000)?;
        curve("misjudged", &self.misjudged, 200)?;
        ensure(
            self.maturity.values().all(|m| (-60..=60).contains(m)),
            "maturity",
            "de -60 à 60 mois",
        )?;
        let c = &self.character;
        ensure(
            c.early_or_late <= 60,
            "character.early_or_late",
            "60 au plus",
        )?;
        at_most("character.earnest", c.earnest, 900)?;
        at_most("character.frail", c.frail, 900)?;
        let f = &self.factors;
        curve("factors.playing_time", &f.playing_time, 5_000)?;
        curve("factors.company", &f.company, 5_000)?;
        curve("factors.staff", &f.staff, 5_000)?;
        curve("factors.load", &f.load, 5_000)?;
        at_most("factors.unattached", f.unattached, 1_000)?;
        for (name, family) in [
            ("technical", Family::Technical),
            ("mental", Family::Mental),
            ("physical", Family::Physical),
            ("goalkeeping", Family::Goalkeeping),
        ] {
            let rules = self.families.of(family);
            let key = |end: &str| format!("families.{name}.{end}");
            curve(&key("share"), &rules.share, 5_000)?;
            ensure(
                rules.share.0.iter().all(|p| p[1] > 0),
                &key("share"),
                "au moins 1",
            )?;
            curve(&key("extra"), &rules.extra, 5_000)?;
            curve(&key("loss"), &rules.loss, 5_000)?;
            ensure(
                (rules.fragile.iter()).all(|(a, &w)| family.attrs().contains(a) && w > 0),
                &key("fragile"),
                "attribut d'une autre famille, ou poids nul",
            )?;
        }
        let t = &self.training;
        for p in [
            Programme::Rest,
            Programme::Recovery,
            Programme::Physical,
            Programme::Technical,
            Programme::Tactical,
        ] {
            let rules = t.programme(p);
            ensure(
                Family::ALL.iter().all(|&f| rules.gain(f) <= 5_000) && rules.hours <= 100,
                "training.programmes",
                "gains de 5 000 au plus, 10 heures au plus",
            )?;
        }
        for i in [Intensity::Light, Intensity::Normal, Intensity::Hard] {
            let rules = t.intensity(i);
            at_most("training.intensities", rules.gain.max(rules.risk), 5_000)?;
        }
        at_most("training.focus", t.focus.gain.max(t.focus.others), 5_000)?;
        at_most("load.kept", self.load.kept, 999)?;
        curve("load.energy", &self.load.energy, 1_000)?;
        curve("load.risk", &self.load.risk, 5_000)?;
        let m = &self.medical;
        ensure(
            m.training <= 100_000,
            "medical.training",
            "100 000 blessures par million d'heures au plus",
        )?;
        curve("medical.age", &m.age, 5_000)?;
        curve("medical.staff", &m.staff, 5_000)?;
        at_most("medical.relapse_days", m.relapse_days, 365)?;
        at_most("medical.relapse_risk", m.relapse_risk, 5_000)?;
        at_most("medical.rust", m.rust, 10_000)?;
        at_most("medical.comeback_days", m.comeback_days, 365)?;
        at_most("medical.comeback_energy", m.comeback_energy, 1_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleSet;
    use crate::rules::data_dir;

    fn shipped() -> Development {
        RuleSet::load_dir(&data_dir()).unwrap().development
    }

    #[test]
    fn families_cover_every_attribute_once() {
        let all: Vec<Attr> = Family::ALL
            .iter()
            .flat_map(|f| f.attrs())
            .copied()
            .collect();
        assert_eq!(all, Attr::ALL);
        assert_eq!(Family::Goalkeeping.attrs(), Attr::GOALKEEPING);
        assert_eq!(Family::Physical.attrs().len(), 7);
    }

    #[test]
    fn curves_by_age_are_read_to_the_month() {
        let curve = Curve(vec![[20, 0], [22, 240]]);
        assert_eq!(curve.at_months(20 * 12), 0);
        assert_eq!(curve.at_months(20 * 12 + 1), 10);
        assert_eq!(curve.at_months(21 * 12 + 6), 180);
        assert_eq!(curve.at_months(10 * 12), 0);
        assert_eq!(curve.at_months(40 * 12), 240);
    }

    #[test]
    fn load_settles_with_the_rhythm_of_the_matches() {
        let load = shipped().load;
        let after_a_season = |days: i32| (0..50).fold(0, |l: u16, _| load.after(l, days) + 100);
        assert!(
            (340..=360).contains(&after_a_season(7)),
            "{}",
            after_a_season(7)
        );
        let busy = after_a_season(7) + 100;
        assert!(after_a_season(4) > busy);
        assert_eq!(load.after(100, 0), 100);
        assert_eq!(load.after(100, -3), 100); // a match to come does not age
        assert_eq!(load.after(u16::MAX, 400), 0);
    }

    #[test]
    fn a_physical_week_builds_the_body_and_a_crowded_one_spares_it() {
        let t = shipped().training;
        let gain = |kind, family| t.gain(t.week(kind), family);
        let (body, touch) = (Family::Physical, Family::Technical);
        assert!(gain(WeekKind::Preparation, body) > gain(WeekKind::Preparation, touch));
        assert!(gain(WeekKind::Preparation, body) > gain(WeekKind::Single, body));
        assert!(gain(WeekKind::Single, body) > gain(WeekKind::Crowded, body));
        assert!(gain(WeekKind::Crowded, body) > gain(WeekKind::Holiday, body));
        // an ordinary week brings about as much to every family
        for family in Family::ALL {
            assert!(
                (950..=1_150).contains(&gain(WeekKind::Single, family)),
                "{family:?}"
            );
        }
        let hours = |kind| t.hours(t.week(kind));
        assert_eq!(hours(WeekKind::Holiday), 0);
        assert!(hours(WeekKind::Preparation) > hours(WeekKind::Double));
    }
}
