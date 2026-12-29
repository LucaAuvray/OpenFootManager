//! Life of a club off the pitch: the settings of `data/dressing_room.toml` and the questions of
//! `data/press.toml`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::economy::Curve;
use crate::rules::{RulesError, ensure};

/// How happy a player is, from 0 to 100.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoodRules {
    pub base: u8,
    /// Part of the way to where he is heading made at each match, in thousandths.
    pub step: u16,
    /// Share of the minutes expected, in per cent: surplus, rotation, key player.
    pub expected_time: [u8; 3],
    /// What is left of it by age, in thousandths.
    pub patience: Curve,
    pub playing_time: Curve,
    pub results: Curve,
    pub wage: Curve,
    pub level: Curve,
    /// Thousandths of what he thinks of the coach.
    pub coach: u16,
    /// He asks to go under the first, and gives it up above the second.
    pub leave: [u8; 2],
}

/// What a player thinks of his coach, from 0 to 100.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustRules {
    pub base: u8,
    pub step: u16,
    /// By skill of the coach above the level of the squad, in tenths.
    pub coach: Curve,
    pub results: Curve,
    /// Thousandths of the effect of playing time on his mood, and of the opinion of the leaders.
    pub playing_time: u16,
    pub leaders: u16,
    /// Thousandths of the former opinion left when a coach arrives.
    pub kept: u16,
}

/// The weight of a player in the group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfluenceRules {
    /// Tenths by point of leadership.
    pub leadership: u8,
    /// By months at the club.
    pub seniority: Curve,
    pub age: Curve,
    /// Surplus, rotation, key player.
    pub place: [u8; 3],
    /// How many players lead the group.
    pub leaders: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportRules {
    pub united: u8,
    pub split: u8,
    /// Under it, the coach has lost the dressing room.
    pub lost: u8,
    /// Hundredths of a point of skill for the whole team, by support, then by months together.
    pub spirit: Curve,
    pub together: Curve,
    /// Points of mood in a step of drive.
    pub drive: u8,
}

/// Something said: its odds, in per cent, and its effect when it works and when it does not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Word {
    pub odds: u8,
    pub good: i8,
    pub bad: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseRules {
    pub days: u16,
    /// Per cent of the minutes, for a substitute and for a key player, and how far under it the
    /// promise is still kept.
    pub share: [u8; 2],
    pub slack: u8,
    pub made: i8,
    pub kept: i8,
    pub broken: i8,
    /// Thousandths a coach run by the computer adds to a player he has promised to play.
    pub kept_by: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AsideRules {
    pub player: i8,
    pub friends: i8,
    /// Everyone, when he is a leader.
    pub group: i8,
    pub back: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WordRules {
    pub praise: Word,
    pub criticise: Word,
    pub reassure: Word,
    pub calm: Word,
    pub encourage: Word,
    pub demand: Word,
    /// Points of odds: deserved or not, by tenth of a point of trust and of skill, by hundredth of
    /// pride, and once the dressing room is lost.
    pub deserved: u8,
    pub trust: u8,
    pub skill: u8,
    pub pride: u8,
    pub lost: i8,
    pub again: u8,
    pub meeting_again: u8,
    /// Days after which an event no longer weighs.
    pub memory: u16,
    /// Mood of a player and support of a group under which a coach run by the computer talks.
    pub worried: [u8; 2],
    pub promise: PromiseRules,
    pub aside: AsideRules,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandRules {
    /// Credit it costs, and days before the next one.
    pub cost: u8,
    pub again: u16,
    /// Odds at a confidence of 50, in per cent.
    pub odds: u8,
    /// Thousandths of the expected revenue, then of the wage budget.
    pub transfers: u16,
    pub wages: u16,
    pub relief: u8,
}

/// What a board thinks of its coach, from 0 to 100.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoardRules {
    pub results: Curve,
    /// Thousandths of the recent results left at the next match.
    pub kept: u16,
    /// Hundredths of a point a match should bring, by gap between the elevens in hundredths.
    pub expected: Curve,
    /// By places under the goal, in per cent of the league.
    pub table: Curve,
    pub table_from: u8,
    pub support: Curve,
    pub fans: Curve,
    pub overdraft: i8,
    pub overspent: i8,
    pub credit_kept: u16,
    /// Confidence under which the coach is warned, more or less `patience`, and sacked at once.
    pub notice: u8,
    pub patience: u8,
    pub sack: u8,
    /// Matches of a warning, and the points asked, in per cent of those expected.
    pub matches: u8,
    pub points: u8,
    /// Credit of a coach who comes through.
    pub relief: i8,
    pub grace: u8,
    /// Confidence a coach needs to get another contract, and to go on after a season.
    pub renew: u8,
    pub summer: u8,
    pub demands: DemandRules,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FansRules {
    /// Hundredths of a point of mood by point more than expected.
    pub result: u16,
    pub kept: u16,
    pub sale: i8,
    pub crowd: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoachRules {
    /// Days before a club has a new coach.
    pub search: [u8; 2],
    /// Skill the assistant in charge meanwhile lacks.
    pub interim: u8,
    /// Coaches looked at in the nation, then elsewhere.
    pub candidates: [u8; 2],
    pub poach: u8,
    /// Days without a club after a sacking.
    pub rest: u16,
    pub seasons: [u8; 2],
    pub stop: [u8; 2],
    pub idle: u16,
    pub fame: u16,
    pub sacked: u16,
    pub beginners: [u8; 2],
    pub former: u8,
}

/// `data/dressing_room.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Life {
    pub mood: MoodRules,
    pub trust: TrustRules,
    pub influence: InfluenceRules,
    pub support: SupportRules,
    pub words: WordRules,
    pub board: BoardRules,
    pub fans: FansRules,
    pub coaches: CoachRules,
}

/// Points of a curve in order, its values between two bounds.
fn curve(key: &str, c: &Curve, least: i64, most: i64) -> Result<(), RulesError> {
    ensure(!c.0.is_empty(), key, "aucun point")?;
    ensure(
        c.0.windows(2).all(|p| p[0][0] < p[1][0]),
        key,
        "les points doivent se suivre, de gauche à droite",
    )?;
    ensure(
        c.0.iter()
            .all(|p| (least..=most).contains(&p[1]) && p[0].abs() <= 1_000_000),
        key,
        format!("valeurs de {least} à {most} attendues"),
    )
}

fn within<T: PartialOrd + std::fmt::Display>(
    key: &str,
    value: T,
    least: T,
    most: T,
) -> Result<(), RulesError> {
    let ok = least <= value && value <= most;
    ensure(
        ok,
        key,
        format!("{value} : entre {least} et {most} attendu"),
    )
}

impl Life {
    pub(crate) fn check(&self) -> Result<(), RulesError> {
        let effect = |key: &str, c: &Curve| curve(key, c, -100, 100);
        let ordered = |key: &str, [low, high]: [u8; 2], most: u8| {
            ensure(
                low <= high && high <= most,
                key,
                format!("deux valeurs croissantes de {most} au plus attendues"),
            )
        };
        let m = &self.mood;
        within("mood.base", m.base, 0, 100)?;
        within("mood.step", m.step, 1, 1_000)?;
        within("mood.coach", m.coach, 0, 1_000)?;
        ensure(
            m.expected_time.iter().all(|&t| t <= 100),
            "mood.expected_time",
            "parts de 100 % au plus",
        )?;
        curve("mood.patience", &m.patience, 0, 2_000)?;
        effect("mood.playing_time", &m.playing_time)?;
        effect("mood.results", &m.results)?;
        effect("mood.wage", &m.wage)?;
        effect("mood.level", &m.level)?;
        ordered("mood.leave", m.leave, 100)?;
        let t = &self.trust;
        within("trust.base", t.base, 0, 100)?;
        within("trust.step", t.step, 1, 1_000)?;
        effect("trust.coach", &t.coach)?;
        effect("trust.results", &t.results)?;
        within("trust.playing_time", t.playing_time, 0, 1_000)?;
        within("trust.leaders", t.leaders, 0, 1_000)?;
        within("trust.kept", t.kept, 0, 1_000)?;
        let i = &self.influence;
        within("influence.leadership", i.leadership, 0, 50)?;
        curve("influence.seniority", &i.seniority, 0, 50)?;
        curve("influence.age", &i.age, 0, 50)?;
        ensure(
            i.place.iter().all(|&p| p <= 50),
            "influence.place",
            "50 au plus",
        )?;
        within("influence.leaders", i.leaders, 1, 11)?;
        let s = &self.support;
        ensure(
            s.lost < s.split && s.split < s.united && s.united <= 100,
            "support",
            "lost < split < united <= 100 attendu",
        )?;
        effect("support.spirit", &s.spirit)?;
        effect("support.together", &s.together)?;
        ensure(
            [&s.spirit, &s.together]
                .iter()
                .map(|c| c.0.iter().map(|p| p[1].abs()).max().unwrap_or(0))
                .sum::<i64>()
                <= 120,
            "support",
            "spirit et together ajoutent plus de 120 centièmes",
        )?;
        within("support.drive", s.drive, 1, 100)?;
        self.words.check()?;
        self.board.check()?;
        let f = &self.fans;
        within("fans.result", f.result, 0, 5_000)?;
        within("fans.kept", f.kept, 0, 1_000)?;
        within("fans.sale", f.sale, -100, 0)?;
        within("fans.crowd", f.crowd, 0, 900)?;
        let c = &self.coaches;
        ordered("coaches.search", c.search, 90)?;
        within("coaches.search", c.search[0], 1, 90)?;
        within("coaches.interim", c.interim, 0, 20)?;
        within("coaches.poach", c.poach, 0, 100)?;
        within("coaches.rest", c.rest, 0, 365)?;
        ordered("coaches.seasons", c.seasons, 5)?;
        within("coaches.seasons", c.seasons[0], 1, 5)?;
        ordered("coaches.stop", c.stop, 90)?;
        ordered("coaches.beginners", c.beginners, 60)?;
        within("coaches.beginners", c.beginners[0], 25, 60)?;
        ensure(
            c.beginners[1] < c.stop[0],
            "coaches.stop",
            "un débutant doit pouvoir exercer",
        )?;
        within("coaches.former", c.former, 0, 100)?;
        within("coaches.sacked", c.sacked, 0, 1_000)
    }
}

impl WordRules {
    fn check(&self) -> Result<(), RulesError> {
        for (key, w) in [
            ("words.praise", self.praise),
            ("words.criticise", self.criticise),
            ("words.reassure", self.reassure),
            ("words.calm", self.calm),
            ("words.encourage", self.encourage),
            ("words.demand", self.demand),
        ] {
            ensure(
                w.odds <= 100 && (0..=100).contains(&w.good) && (-100..=0).contains(&w.bad),
                key,
                "chances de 0 à 100, bon effet positif, mauvais effet négatif",
            )?;
        }
        within("words.deserved", self.deserved, 0, 100)?;
        within("words.lost", self.lost, -100, 0)?;
        within("words.memory", self.memory, 1, 1_000)?;
        let p = &self.promise;
        within("words.promise.days", p.days, 14, 365)?;
        ensure(
            1 <= p.share[0] && p.share[0] <= p.share[1] && p.share[1] <= 100,
            "words.promise.share",
            "deux parts croissantes de 1 à 100 attendues",
        )?;
        within("words.promise.slack", p.slack, 0, p.share[0])?;
        within("words.promise.made", p.made, 0, 100)?;
        within("words.promise.kept", p.kept, 0, 100)?;
        within("words.promise.broken", p.broken, -100, 0)?;
        within("words.promise.kept_by", p.kept_by, 0, 1_000)?;
        let a = &self.aside;
        ensure(
            [a.player, a.friends, a.group]
                .iter()
                .all(|e| (-100..=0).contains(e))
                && (0..=100).contains(&a.back),
            "words.aside",
            "une mise à l'écart ne fait plaisir à personne",
        )
    }
}

impl BoardRules {
    fn check(&self) -> Result<(), RulesError> {
        curve("board.results", &self.results, -100, 100)?;
        curve("board.expected", &self.expected, 0, 300)?;
        curve("board.table", &self.table, -100, 100)?;
        curve("board.support", &self.support, -100, 100)?;
        curve("board.fans", &self.fans, -100, 100)?;
        within("board.kept", self.kept, 0, 999)?;
        within("board.credit_kept", self.credit_kept, 0, 1_000)?;
        ensure(
            self.sack < self.notice && self.notice <= 100 && self.patience <= 50,
            "board.notice",
            "sack < notice <= 100 et patience <= 50 attendus",
        )?;
        within("board.matches", self.matches, 1, 20)?;
        within("board.points", self.points, 1, 200)?;
        within("board.renew", self.renew, 0, 100)?;
        within("board.summer", self.summer, 0, 100)?;
        let d = &self.demands;
        within("board.demands.cost", d.cost, 0, 50)?;
        within("board.demands.odds", d.odds, 0, 100)?;
        within("board.demands.transfers", d.transfers, 0, 1_000)?;
        within("board.demands.wages", d.wages, 0, 1_000)
    }
}

/// What the press asks about, the most pressing first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Context {
    Arrival,
    Notice,
    LostGroup,
    Unhappy,
    BadRun,
    GoodRun,
    Injuries,
    Rumour,
    HeavyDefeat,
    BigWin,
    Defeat,
    Draw,
    Win,
}

impl Context {
    pub const ALL: [Context; 13] = [
        Context::Arrival,
        Context::Notice,
        Context::LostGroup,
        Context::Unhappy,
        Context::BadRun,
        Context::GoodRun,
        Context::Injuries,
        Context::Rumour,
        Context::HeavyDefeat,
        Context::BigWin,
        Context::Defeat,
        Context::Draw,
        Context::Win,
    ];

    /// Whether the question is about a player.
    pub fn names_a_player(self) -> bool {
        matches!(self, Context::Unhappy | Context::Rumour)
    }
}

/// What an answer does, in points out of 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tone {
    pub squad: i8,
    /// To the player the question is about.
    pub player: i8,
    pub board: i8,
    pub fans: i8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub tone: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Topic {
    pub context: Context,
    pub questions: Vec<String>,
    pub replies: Vec<Reply>,
}

/// `data/press.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Press {
    pub tones: BTreeMap<String, Tone>,
    pub topics: Vec<Topic>,
}

/// Questions of a context, so that the next conferences can ask another.
const LEAST_QUESTIONS: usize = 4;
const BLANKS: [&str; 4] = ["{joueur}", "{adversaire}", "{club}", "{score}"];

impl Press {
    pub fn topic(&self, context: Context) -> &Topic {
        let found = self.topics.iter().find(|t| t.context == context);
        found.expect("checked rules")
    }

    pub fn tone(&self, reply: &Reply) -> Tone {
        self.tones[&reply.tone]
    }

    pub(crate) fn check(&self) -> Result<(), RulesError> {
        for (name, t) in &self.tones {
            ensure(
                [t.squad, t.player, t.board, t.fans]
                    .iter()
                    .all(|e| (-50..=50).contains(e)),
                &format!("tones.{name}"),
                "effets de -50 à 50 attendus",
            )?;
        }
        for context in Context::ALL {
            let count = self.topics.iter().filter(|t| t.context == context).count();
            ensure(
                count == 1,
                "topics",
                format!("{context:?} : une rubrique attendue, {count} trouvée(s)"),
            )?;
        }
        for (i, t) in self.topics.iter().enumerate() {
            let key = format!("topics[{i}]");
            ensure(
                (LEAST_QUESTIONS..=200).contains(&t.questions.len()),
                &key,
                format!("{LEAST_QUESTIONS} questions au moins : elles ne doivent pas se répéter"),
            )?;
            ensure(
                (2..=9).contains(&t.replies.len()),
                &key,
                "de 2 à 9 réponses attendues",
            )?;
            for r in &t.replies {
                ensure(
                    self.tones.contains_key(&r.tone),
                    &key,
                    format!("ton inconnu : {}", r.tone),
                )?;
                ensure(!r.text.trim().is_empty(), &key, "réponse vide")?;
            }
            for q in &t.questions {
                let rest = BLANKS.iter().fold(q.clone(), |q, b| q.replace(b, ""));
                ensure(
                    !rest.trim().is_empty() && !rest.contains(['{', '}']),
                    &key,
                    format!("question vide ou champ inconnu : {q}"),
                )?;
                ensure(
                    t.context.names_a_player() || !q.contains("{joueur}"),
                    &key,
                    format!("aucun joueur à citer ici : {q}"),
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleSet;
    use crate::rules::data_dir;

    #[test]
    fn effects_go_the_right_way() {
        let rules = RuleSet::load_dir(&data_dir()).unwrap().life;
        let (m, t) = (&rules.mood, &rules.trust);
        for (name, c) in [
            ("temps de jeu", &m.playing_time),
            ("résultats", &m.results),
            ("salaire", &m.wage),
            ("entraîneur", &t.coach),
            ("résultats de l'entraîneur", &t.results),
            ("soutien", &rules.support.spirit),
            ("ensemble", &rules.support.together),
            ("direction, résultats", &rules.board.results),
            ("direction, points", &rules.board.expected),
            ("direction, vestiaire", &rules.board.support),
            ("direction, supporters", &rules.board.fans),
        ] {
            assert!(c.0.windows(2).all(|p| p[0][1] <= p[1][1]), "{name}");
        }
        // too good for his team, or far below the goal: the more, the worse
        assert!(m.level.0.windows(2).all(|p| p[0][1] >= p[1][1]));
        assert!(rules.board.table.0.windows(2).all(|p| p[0][1] >= p[1][1]));
        assert!(m.expected_time.windows(2).all(|p| p[0] < p[1]));
        // a broken promise costs more than a kept one brings
        let p = rules.words.promise;
        assert!(-i32::from(p.broken) > 2 * i32::from(p.kept));
    }

    #[test]
    fn a_reply_never_pleases_everyone() {
        let press = RuleSet::load_dir(&data_dir()).unwrap().press;
        for t in &press.topics {
            let tones: Vec<Tone> = t.replies.iter().map(|r| press.tone(r)).collect();
            let sums: Vec<i32> = (tones.iter())
                .map(|t| {
                    [t.squad, t.player, t.board, t.fans]
                        .map(i32::from)
                        .iter()
                        .sum()
                })
                .collect();
            assert!(sums.iter().max() > sums.iter().min(), "{:?}", t.context);
            for t in tones {
                assert!(
                    [t.squad, t.player, t.board, t.fans].iter().any(|&e| e <= 0),
                    "un ton sans défaut : {t:?}"
                );
            }
        }
    }
}
