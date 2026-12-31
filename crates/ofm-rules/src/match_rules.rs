//! Settings of the match engine, read from `data/match.toml`. Every value carries its allowed
//! range: a community file with an absurd value is refused with the key at fault.

use std::collections::BTreeMap;

use crate::rules::{RulesError, ensure};
use crate::{Attr, Positions};
use serde::{Deserialize, Serialize};

/// A table of settings with the allowed range of each.
macro_rules! settings {
    ($($(#[$doc:meta])* $table:ident { $($(#[$field_doc:meta])* $field:ident: $min:literal..=$max:literal,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $table {
            $($(#[$field_doc])* pub $field: f32,)*
        }

        impl $table {
            fn check(&self, table: &str) -> Result<(), RulesError> {
                $(ensure(
                    ($min..=$max).contains(&self.$field), // refuses NaN too
                    &format!("{table}.{}", stringify!($field)),
                    format!("{} : entre {} et {}", self.$field, $min, $max),
                )?;)*
                Ok(())
            }
        }
    )*};
}

/// The attributes a skill draws on, each with its weight.
pub type Mix = BTreeMap<Attr, u8>;

macro_rules! skills {
    ($($(#[$doc:meta])* $skill:ident,)*) => {
        /// What each skill is made of.
        #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct SkillMixes {
            $($(#[$doc])* pub $skill: Mix,)*
        }

        /// A player's skills, on the scale of the attributes.
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Skills {
            $($(#[$doc])* pub $skill: f32,)*
        }

        impl SkillMixes {
            pub fn of(&self, attrs: &[u8; Attr::COUNT]) -> Skills {
                Skills { $($skill: mean(&self.$skill, attrs),)* }
            }

            fn check(&self) -> Result<(), RulesError> {
                $(ensure(
                    self.$skill.values().any(|&w| w > 0),
                    concat!("skills.", stringify!($skill)),
                    "il faut au moins un attribut de poids non nul",
                )?;)*
                Ok(())
            }
        }
    };
}

fn mean(mix: &Mix, attrs: &[u8; Attr::COUNT]) -> f32 {
    let (mut sum, mut weights) = (0u32, 0u32);
    for (&attr, &weight) in mix {
        sum += u32::from(attrs[attr as usize]) * u32::from(weight);
        weights += u32::from(weight);
    }
    sum as f32 / weights as f32
}

skills! {
    pass,
    /// Sees the difficult pass.
    vision,
    /// Tames a ball received.
    control,
    dribble,
    /// Keeps the ball under a challenge.
    shield,
    tackle,
    intercept,
    /// Stays close to an opponent.
    mark,
    aerial,
    shot,
    header,
    penalty,
    set_piece,
    speed,
    burst,
    stamina,
    aggression,
    /// Picks the best option.
    choose,
    /// Offers himself, times his runs.
    support,
    /// Resists fatigue at the end of a match.
    grit,
    /// Goalkeeper: stops a shot.
    stop,
    /// Goalkeeper: keeps hold of the ball.
    hold,
    /// Goalkeeper: comes for a cross.
    claim,
    /// Goalkeeper: comes out of his area.
    rush,
}

settings! {
    /// Distances in metres, speeds in metres per second.
    MovementRules {
        speed_base: 1.0..=9.0,
        speed_per_point: 0.0..=0.3,
        burst_base: 0.5..=6.0,
        burst_per_point: 0.0..=0.3,
        /// Share of his top speed a player uses to hold his place.
        cruise: 0.2..=1.0,
        /// Share of his top speed left with the ball at his feet.
        with_ball: 0.3..=1.0,
        /// The same with no defender left ahead of him.
        clear_run: 0.2..=1.0,
        /// Energy spent per kilometre by a player of stamina 10, out of 1.
        energy_per_km: 0.0..=0.2,
        /// Extra cost of a metre run at top speed.
        sprint_cost: 0.0..=5.0,
        /// Extra energy spent per level of pressing.
        press_cost: 0.0..=0.4,
        /// Energy regained during half-time.
        half_time_rest: 0.0..=0.5,
    }
    /// Where a team stands. "Follow" is the share of the ball's advance the last line takes.
    ShapeRules {
        attack_base: -20.0..=30.0,
        attack_follow: 0.0..=1.0,
        attack_length: 15.0..=70.0,
        attack_width: 0.3..=1.0,
        defend_base: -10.0..=30.0,
        defend_follow: 0.0..=1.0,
        defend_length: 10.0..=60.0,
        defend_width: 0.2..=1.0,
        /// Share of the ball's distance to the middle the block slides over.
        slide_attack: 0.0..=1.0,
        slide_defend: 0.0..=1.0,
        /// Metres the last line moves per step of the "height" order.
        height_step: 0.0..=8.0,
        /// Share of width per step of the "width" order.
        width_step: 0.0..=0.2,
        /// Metres per step of the "forward" tendency.
        forward_step: 0.0..=8.0,
        /// Metres a player strays from his place, more with freedom.
        roam: 0.0..=8.0,
        roam_step: 0.0..=4.0,
        /// Share of that a player keeps without the ball, and what each point his marking has over the runs of his man
        /// takes off it.
        lapse: 0.0..=4.0,
        lapse_step: 0.0..=0.3,
        /// Metres a run behind the defence covers, and its odds at each new look.
        run_length: 0.0..=25.0,
        run_odds: 0.0..=1.0,
        /// Metres a forward keeps short of the offside line, and how far he misjudges it.
        offside_margin: 0.0..=5.0,
        offside_error: 0.0..=5.0,
        support_pull: 0.0..=1.0,
        /// How far midfielders and wingers go towards the area once the ball is in the last third.
        arrival: 0.0..=1.0,
        mark_radius: 0.0..=25.0,
        /// How much a tired block stretches.
        tired_stretch: 0.0..=10.0,
        mark_pull: 0.0..=1.0,
        /// How much closer near the goal.
        mark_danger: 0.0..=2.0,
        mark_step: 0.0..=0.3,
        press_radius: 1.0..=60.0,
        press_step: 0.0..=15.0,
    }
    /// What a carrier weighs. Values are the odds of a goal from a place.
    ChoiceRules {
        value_base: 0.0..=0.2,
        value_advance: 0.0..=0.5,
        value_goal: 0.0..=1.0,
        value_radius: 1.0..=50.0,
        /// Worth of the ball with no defender left between the carrier and the goalkeeper.
        clear_run: 0.0..=0.5,
        /// Misjudgement of an option by a player with 10 in decisions.
        noise: 0.0..=1.0,
        noise_step: 0.0..=0.05,
        /// Weight of the danger of losing the ball.
        caution: 0.0..=5.0,
        /// Share of the value of a place lost with an opponent right there.
        crowded: 0.0..=1.0,
        shot_bias: 0.0..=5.0,
        carry_bias: 0.0..=5.0,
        /// Odds of beating a man with nobody near, and what each metre of space adds.
        carry_odds: 0.0..=1.0,
        carry_space: 0.0..=1.0,
        /// Worth of a cross; a quarter more per team-mate in the area.
        cross_value: 0.0..=0.5,
        /// Worth lost by a clearance thirty metres from the goal; none on the goal line.
        clear_cost: 0.0..=0.5,
        long_bias: 0.0..=5.0,
        /// Share per step of the "directness" order.
        direct_step: 0.0..=0.5,
        long_shot_step: 0.0..=0.5,
        /// Farthest shot tried, in metres.
        shot_range: 10.0..=50.0,
        /// Ticks of half a second between two looks, with 0 in tempo.
        look_ticks: 1.0..=12.0,
        tempo_step: 0.0..=1.0,
        /// Share added to `noise` per step of the "tempo" order: hurried choices are worse.
        tempo_noise: 0.0..=0.4,
    }
    PassRules {
        /// Log-odds of an easy pass, lost per metre and lost under full pressure.
        ease: 0.0..=8.0,
        ease_per_metre: 0.0..=0.3,
        ease_pressure: 0.0..=4.0,
        long_ease: 0.0..=8.0,
        long_ease_per_metre: 0.0..=0.3,
        speed_base: 5.0..=30.0,
        speed_per_metre: 0.0..=1.0,
        long_speed: 10.0..=40.0,
        /// Metres an opponent covers at once, then per second, to cut a pass.
        reach: 0.0..=3.0,
        reach_speed: 0.0..=10.0,
        cut: 0.0..=1.0,
        /// Share of that danger added by each point the opponent reads the game better than the passer passes, and taken
        /// away by each one less.
        precision: 0.0..=0.1,
        /// Metres of error of a missed pass, per metre of length.
        error: 0.0..=1.0,
        /// Odds that a poor pass near the touchline runs out.
        out: 0.0..=1.0,
        /// Log-odds of a clean first touch, lost under full pressure.
        control: 0.0..=8.0,
        control_pressure: 0.0..=4.0,
        /// Metres ahead of the runner for a through ball.
        through_lead: 0.0..=25.0,
        clearance: 10.0..=60.0,
    }
    ChallengeRules {
        /// Metres at which a defender can challenge, and the odds that he does, per half-second.
        range: 0.5..=4.0,
        rate: 0.0..=1.0,
        rate_step: 0.0..=0.5,
        /// What is left of these odds for a player placed as high as can be: a forward steers the
        /// carrier more than he tackles him.
        forwards: 0.0..=1.0,
        /// Metres at which an opponent in the way slows the carrier down, and how much likelier
        /// the challenge then is.
        hold_up: 0.0..=5.0,
        take_on: 0.0..=20.0,
        /// Odds that the ball is won, with equal skills.
        win: 0.01..=0.99,
        /// Share of won challenges that send the ball loose, and out of play.
        loose: 0.0..=1.0,
        out: 0.0..=1.0,
        /// Ticks of half a second a beaten defender loses.
        beaten_ticks: 0.0..=20.0,
        /// Odds that a set defence wins an aerial duel, with equal skills.
        aerial_defender: 0.01..=0.99,
        aerial_range: 0.5..=8.0,
        aerial_foul: 0.0..=0.5,
        /// Odds that the winner of a duel in the air keeps the ball.
        aerial_kept: 0.0..=1.0,
    }
    ShotRules {
        /// Odds of a goal: `c / (c + spread)`, where `c` is the cube of the angle of the goal.
        spread: 0.01..=10.0,
        /// Share of the odds left to a header, and lost under full pressure.
        header: 0.05..=1.0,
        pressure: 0.0..=1.0,
        /// Odds that defenders in the way block it, per unit of crowd.
        block: 0.0..=1.0,
        /// Share of the shots neither scored nor blocked that hit the target or the woodwork.
        on_target: 0.0..=1.0,
        woodwork: 0.0..=0.3,
        /// Odds that a saved shot is held, with equal skills, or goes for a corner.
        held: 0.01..=0.99,
        parried_out: 0.0..=1.0,
        blocked_out: 0.0..=1.0,
        free_kick: 0.0..=0.5,
        free_kick_range: 15.0..=40.0,
        /// Odds that a central free kick in range is shot at goal.
        free_kick_direct: 0.0..=1.0,
        penalty: 0.01..=0.99,
    }
    CrossRules {
        /// Odds that the ball reaches the box, with a skill of 10.
        delivery: 0.01..=0.99,
        corner_delivery: 0.01..=0.99,
        /// Odds that a free kick in the last third is sent into the area.
        free_kick: 0.0..=1.0,
        /// Odds that the goalkeeper claims it.
        claim: 0.0..=0.99,
        /// Odds that a won clearance goes for a corner.
        cleared_out: 0.0..=1.0,
        /// Metres from the goal of the header, at least and at most.
        near: 2.0..=20.0,
        far: 2.0..=25.0,
    }
    RefereeRules {
        /// Odds that a challenge is a foul, with equal skills.
        foul: 0.0..=0.9,
        /// What is left of them inside the area.
        foul_in_area: 0.0..=1.0,
        /// Weight of a point of aggression over 10, and of a step of the stakes.
        aggression: 0.0..=0.2,
        stakes: 0.0..=0.5,
        /// Share of fouls more or less for the strictest and the most lenient referee.
        strictness: 0.0..=0.9,
        /// Lean towards the home team.
        home_lean: 0.0..=0.5,
        yellow: 0.0..=1.0,
        red: 0.0..=0.2,
        /// What a booked player keeps of his challenges and of his odds of a second card.
        booked_care: 0.0..=1.0,
    }
    /// Seconds.
    ClockRules {
        throw_in: 0.0..=60.0,
        goal_kick: 0.0..=90.0,
        corner: 0.0..=90.0,
        free_kick: 0.0..=120.0,
        penalty: 0.0..=300.0,
        goal: 0.0..=180.0,
        substitution: 0.0..=120.0,
        injury: 0.0..=300.0,
        card: 0.0..=120.0,
        /// Added to each half before counting the stoppages, whose share follows.
        added_base: 0.0..=300.0,
        added_share: 0.0..=1.0,
    }
    InjuryRules {
        /// Odds that a challenge, and a foul, hurts a player.
        challenge: 0.0..=0.1,
        foul: 0.0..=0.2,
        /// Odds per minute of a strain at full energy, and how much more with none left.
        strain: 0.0..=0.01,
        strain_tired: 0.0..=20.0,
        /// Share of skills lost by a player who stays on hurt.
        handicap: 0.0..=0.9,
        /// Odds that a player with a weak spot is hurt there again, and how much longer it takes.
        relapse: 0.0..=1.0,
        relapse_longer: 1.0..=3.0,
    }
    BenchRules {
        /// Minute of the first planned change, minutes between two.
        first_minute: 1.0..=90.0,
        spacing: 1.0..=45.0,
        /// Share of level a fresh player must bring over the tired one.
        gain: -0.5..=1.0,
        /// The same at half-time, when a coach changes only what does not work.
        half_time_gain: -0.5..=1.0,
        /// More of it for a centre-back, and for a full-back: a coach leaves his defence alone.
        centre_back: 0.0..=1.0,
        full_back: 0.0..=1.0,
        /// Goals behind or ahead count from this minute.
        chase_minute: 1.0..=90.0,
        /// How far a team moves its orders with the score, in steps of an order.
        chase_push: 0.0..=2.0,
    }
    DuelRules {
        /// Log-odds per point of skill between two players.
        skill_weight: 0.0..=1.0,
        /// How fast a wide gap between the two teams stops counting in full, per level.
        underdog: 0.0..=1.0,
        /// Points of skill of the home side, off neutral ground.
        home_edge: 0.0..=5.0,
        /// Share of skills lost with no energy left.
        fatigue_loss: 0.0..=0.9,
        /// Share of skills lost in a position never played.
        unfamiliar_loss: 0.0..=0.9,
        /// Share of the trouble a defender near by gives a shooter that each point his marking has over the way the
        /// shooter shields the ball adds. The shooter does not see it coming.
        marking: 0.0..=0.2,
    }
    /// Goals a match each cause of a result is worth, to explain it.
    ExplainRules {
        /// Per point of difference between the elevens.
        level: 0.0..=3.0,
        /// Playing at home.
        ground: 0.0..=3.0,
        /// Per player missing for a whole match.
        missing: 0.0..=5.0,
    }
    /// Between two matches.
    RecoveryRules {
        /// Share of the missing energy that comes back each day.
        share: 0.05..=1.0,
    }
    /// How a coach the computer runs picks his team.
    CoachRules {
        /// Share of level a player loses in his eyes with no energy left.
        rest: 0.0..=2.0,
        /// Levels between the elevens worth one step of an order.
        gap_step: 0.1..=20.0,
        /// Levels he counts for playing at home.
        ground: 0.0..=5.0,
        /// What his own formation is worth to him, as a share of the eleven: he leaves it for one better by more.
        faith: 0.0..=0.5,
    }
    /// Points of a player's rating out of ten.
    RatingRules {
        base: 1.0..=10.0,
        goal: 0.0..=3.0,
        assist: 0.0..=3.0,
        key_pass: 0.0..=1.0,
        shot_on_target: 0.0..=1.0,
        dribble: 0.0..=1.0,
        cross: 0.0..=1.0,
        tackle: 0.0..=1.0,
        interception: 0.0..=1.0,
        aerial: 0.0..=1.0,
        recovery: 0.0..=1.0,
        clearance: 0.0..=1.0,
        /// Per goal prevented, by the odds of the shots faced.
        prevented: 0.0..=3.0,
        conceded: 0.0..=1.0,
        clean_sheet: 0.0..=2.0,
        foul: 0.0..=1.0,
        offside: 0.0..=1.0,
        yellow: 0.0..=2.0,
        red: 0.0..=5.0,
        /// Pass completion over the expected odds of the passes tried, per extra pass.
        pass: 0.0..=1.0,
        /// Per goal scored above the odds of the shots tried.
        finishing: 0.0..=2.0,
        beaten: 0.0..=1.0,
    }
}

/// Share of a skill or of energy a weather leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherEffect {
    pub control: f32,
    pub long_pass: f32,
    /// Extra energy spent.
    pub effort: f32,
    /// Odds per month, January first, in per cent.
    pub odds: [u8; 12],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weather {
    #[default]
    Calm,
    Rain,
    Wind,
    Heat,
}

/// The sky over a match; anything else is a calm day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherRules {
    pub rain: WeatherEffect,
    pub wind: WeatherEffect,
    pub heat: WeatherEffect,
}

impl WeatherRules {
    /// The weather of a day of `month` (January is 1) for a draw between 0 and 99.
    pub fn pick(&self, month: u8, draw: u8) -> Weather {
        let mut left = draw;
        for (weather, effect) in [
            (Weather::Rain, self.rain),
            (Weather::Wind, self.wind),
            (Weather::Heat, self.heat),
        ] {
            let odds = effect.odds[usize::from(month) - 1];
            if left < odds {
                return weather;
            }
            left -= odds;
        }
        Weather::Calm
    }
}

/// Where an injury comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AilmentKind {
    /// A knock or a fall.
    #[default]
    Contact,
    /// A muscle that gives way.
    Strain,
    /// Repetition: only training brings it on.
    Wear,
}

/// What a player was doing when he got hurt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InjuryCause {
    /// A challenge or a foul.
    Contact,
    /// A run, without contact.
    Effort,
    Training,
}

/// An injury and how long it keeps a player out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ailment {
    /// As the player reads it.
    pub name: String,
    pub family: AilmentKind,
    pub weight: u8,
    /// Shortest and longest absence, in days; short ones are more frequent.
    pub days: [u16; 2],
    /// He finishes the match.
    #[serde(default)]
    pub plays_on: bool,
}

/// Longest absence, relapse included.
const LONGEST_ABSENCE: u16 = 700;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchRules {
    pub skills: SkillMixes,
    pub positions: Positions,
    pub duel: DuelRules,
    pub movement: MovementRules,
    pub shape: ShapeRules,
    pub choice: ChoiceRules,
    pub pass: PassRules,
    pub challenge: ChallengeRules,
    pub shot: ShotRules,
    pub cross: CrossRules,
    pub referee: RefereeRules,
    pub clock: ClockRules,
    pub injury: InjuryRules,
    pub ailments: Vec<Ailment>,
    pub bench: BenchRules,
    pub weather: WeatherRules,
    pub rating: RatingRules,
    pub explain: ExplainRules,
    pub recovery: RecoveryRules,
    pub coach: CoachRules,
}

impl MatchRules {
    /// How likely an ailment is in a cause, against the others.
    fn odds_of(ailment: &Ailment, cause: InjuryCause) -> u32 {
        let fits = match (ailment.family, cause) {
            (AilmentKind::Contact, InjuryCause::Contact)
            | (AilmentKind::Strain, InjuryCause::Effort) => 1,
            // bodies wear out in training more than in matches
            (AilmentKind::Wear, InjuryCause::Training) => 2,
            (_, InjuryCause::Training) => 1,
            _ => 0,
        };
        fits * u32::from(ailment.weight)
    }

    fn weight_of(&self, cause: InjuryCause) -> u32 {
        self.ailments.iter().map(|a| Self::odds_of(a, cause)).sum()
    }

    /// The injury a player gets, as its row in `ailments`, and the days it keeps him out.
    /// `weak` is the row of a recent one, that may come back. `below(n)` draws under `n`.
    pub fn draw_ailment(
        &self,
        cause: InjuryCause,
        weak: Option<usize>,
        mut below: impl FnMut(u32) -> u32,
    ) -> (usize, u16) {
        let mut draw = below(self.weight_of(cause));
        let mut found = 0;
        for (i, a) in self.ailments.iter().enumerate() {
            let odds = Self::odds_of(a, cause);
            if draw < odds {
                found = i;
                break;
            }
            draw -= odds;
        }
        let same = weak.filter(|&i| Self::odds_of(&self.ailments[i], cause) > 0);
        let again = below(1_000) < (self.injury.relapse * 1_000.0) as u32;
        let relapse = same.filter(|_| again);
        let row = relapse.unwrap_or(found);
        let [least, most] = self.ailments[row].days;
        let spread = u32::from(most - least) + 1;
        let days = least + below(spread).min(below(spread)) as u16;
        let days = if relapse.is_some() {
            (f32::from(days) * self.injury.relapse_longer) as u16
        } else {
            days
        };
        (row, days.min(LONGEST_ABSENCE))
    }

    pub(crate) fn check(&self) -> Result<(), RulesError> {
        self.skills.check()?;
        self.positions.check()?;
        self.duel.check("duel")?;
        self.movement.check("movement")?;
        self.shape.check("shape")?;
        self.choice.check("choice")?;
        self.pass.check("pass")?;
        self.challenge.check("challenge")?;
        self.shot.check("shot")?;
        self.cross.check("cross")?;
        ensure(
            self.cross.near <= self.cross.far,
            "cross.near",
            "au plus égal à cross.far",
        )?;
        self.referee.check("referee")?;
        self.clock.check("clock")?;
        self.injury.check("injury")?;
        self.bench.check("bench")?;
        self.rating.check("rating")?;
        self.explain.check("explain")?;
        self.recovery.check("recovery")?;
        self.coach.check("coach")?;
        ensure(
            self.ailments.len() < usize::from(u8::MAX),
            "ailments",
            "254 blessures au plus",
        )?;
        for cause in [
            InjuryCause::Contact,
            InjuryCause::Effort,
            InjuryCause::Training,
        ] {
            ensure(
                self.weight_of(cause) > 0,
                "ailments",
                "il faut au moins une blessure de type contact et une de type strain",
            )?;
        }
        for (i, a) in self.ailments.iter().enumerate() {
            ensure(
                1 <= a.days[0] && a.days[0] <= a.days[1] && a.days[1] <= LONGEST_ABSENCE,
                &format!("ailments[{i}]"),
                format!("days : de 1 à {LONGEST_ABSENCE} jours, le plus court d'abord"),
            )?;
            ensure(!a.name.is_empty(), &format!("ailments[{i}]"), "sans nom")?;
        }
        let weathers = [
            ("rain", &self.weather.rain),
            ("wind", &self.weather.wind),
            ("heat", &self.weather.heat),
        ];
        for (name, w) in weathers {
            ensure(
                (0.1..=1.0).contains(&w.control)
                    && (0.1..=1.0).contains(&w.long_pass)
                    && (0.0..=1.0).contains(&w.effort),
                &format!("weather.{name}"),
                "control et long_pass entre 0.1 et 1, effort entre 0 et 1",
            )?;
        }
        for month in 0..12 {
            let odds: u32 = weathers.iter().map(|(_, w)| u32::from(w.odds[month])).sum();
            ensure(
                odds <= 100,
                "weather",
                format!("mois {} : plus de 100 % au total", month + 1),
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

    /// Ten thousand injuries, from a small generator of its own.
    fn injuries(rules: &MatchRules, cause: InjuryCause, weak: Option<usize>) -> Vec<(usize, u16)> {
        let mut state = 7u64;
        let mut below = |n: u32| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            ((state >> 33) % u64::from(n)) as u32
        };
        (0..10_000)
            .map(|_| rules.draw_ailment(cause, weak, &mut below))
            .collect()
    }

    #[test]
    fn injuries_fit_what_the_player_was_doing() {
        let rules = RuleSet::load_dir(&data_dir()).unwrap().matches;
        let families = |cause| {
            let mut seen: Vec<AilmentKind> = injuries(&rules, cause, None)
                .iter()
                .map(|&(i, _)| rules.ailments[i].family)
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen
        };
        assert_eq!(families(InjuryCause::Contact), [AilmentKind::Contact]);
        assert_eq!(families(InjuryCause::Effort), [AilmentKind::Strain]);
        assert_eq!(families(InjuryCause::Training).len(), 3);
        for (i, days) in injuries(&rules, InjuryCause::Training, None) {
            let [least, most] = rules.ailments[i].days;
            assert!((least..=most).contains(&days));
        }
    }

    #[test]
    fn a_weak_spot_gives_way_again_and_for_longer() {
        let rules = RuleSet::load_dir(&data_dir()).unwrap().matches;
        let weak = (rules.ailments.iter())
            .position(|a| a.family == AilmentKind::Strain && a.days[0] >= 5)
            .unwrap();
        let count = |all: &[(usize, u16)]| all.iter().filter(|(i, _)| *i == weak).count();
        let mean = |all: &[(usize, u16)]| {
            let days: u32 = (all.iter().filter(|(i, _)| *i == weak))
                .map(|(_, d)| u32::from(*d))
                .sum();
            f64::from(days) / count(all) as f64
        };
        let (fresh, again) = (
            injuries(&rules, InjuryCause::Effort, None),
            injuries(&rules, InjuryCause::Effort, Some(weak)),
        );
        assert!(count(&again) > count(&fresh) + 1_000);
        assert!(mean(&again) > 1.05 * mean(&fresh));
        // a muscle does not give way again in a collision
        let knocks = injuries(&rules, InjuryCause::Contact, Some(weak));
        assert_eq!(count(&knocks), 0);
    }

    #[test]
    fn long_absences_are_rare() {
        let rules = RuleSet::load_dir(&data_dir()).unwrap().matches;
        let mut days: Vec<u16> = Vec::new();
        for cause in [
            InjuryCause::Contact,
            InjuryCause::Effort,
            InjuryCause::Training,
        ] {
            days.extend(injuries(&rules, cause, None).iter().map(|(_, d)| *d));
        }
        let share = |from: u16, to: u16| {
            let n = days.iter().filter(|d| (from..=to).contains(d)).count();
            n * 100 / days.len()
        };
        let found = [share(1, 3), share(4, 7), share(8, 28), share(29, 700)];
        println!("{found:?} %");
        // real ones: 23, 21, 40 and 16 per cent
        for (found, real) in found.into_iter().zip([23, 21, 40, 16]) {
            assert!(found.abs_diff(real) <= 5, "{found} % contre {real}");
        }
    }
}
