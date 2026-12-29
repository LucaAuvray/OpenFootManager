//! Everything a match reads. The engine knows neither the world nor the date.

use ofm_rules::{
    Attr, Decision, ELEVEN, Formation, MatchRules, Orders, Position, Squad, Tendencies, Tie,
    Weather,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerInput {
    pub attrs: [u8; Attr::COUNT],
    /// Familiarity with each position, 0 to 20.
    pub positions: [u8; Position::COUNT],
    pub height_cm: u8,
    /// Energy at kick-off, in per cent.
    pub condition: u8,
    /// How likely he is to get hurt, in per cent of the usual risk.
    pub risk: u8,
    /// The injury he is just back from, as its row in the rules: it may come back.
    pub weak: Option<u8>,
    /// Personal orders, added to those of the role.
    pub orders: Tendencies,
    /// What his mood adds to all he does, in per cent.
    pub drive: i8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamInput {
    pub formation: Formation,
    /// Tendencies of the role of each slot.
    pub roles: [Tendencies; ofm_rules::ELEVEN],
    pub orders: Orders,
    /// The starters in the order of the slots, then the bench. Fewer than eleven players leave
    /// the last slots empty.
    pub players: Vec<PlayerInput>,
    /// What the dressing room adds to the skills of all, in hundredths of a point.
    pub spirit: i8,
}

impl TeamInput {
    /// Mean fitness of the starters for their places.
    pub fn level(&self, rules: &MatchRules) -> f32 {
        let starters = self.players.iter().zip(&self.formation.slots);
        let sum: f32 = starters
            .map(|(p, slot)| aptitude(&p.attrs, &p.positions, slot.position, rules))
            .sum();
        sum / self.players.len().clamp(1, ELEVEN) as f32
    }
}

/// What is left on the pitch of a gap of `levels` between two elevens: against a much stronger
/// side the small one surpasses itself, and the favourite takes it easy.
pub(crate) fn felt_gap(levels: f32, rules: &MatchRules) -> f32 {
    levels / (1.0 + rules.duel.underdog * levels.abs())
}

/// The tie a match can settle: its rule, and the goals of the earlier legs for the home and the
/// away team of this match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TieInput {
    pub rule: Tie,
    pub before: (u32, u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchInput {
    pub seed: u64,
    /// Home, then away.
    pub teams: [TeamInput; 2],
    pub neutral: bool,
    pub weather: Weather,
    /// From -100 (lenient) to 100 (strict).
    pub strictness: i8,
    /// 0 for an ordinary match, up to 3.
    pub stakes: u8,
    /// `None` when a draw stands.
    pub tie: Option<TieInput>,
    pub squad: Squad,
    /// What the coaches asked for during the match, in order.
    pub decisions: Vec<Decision>,
}

/// Fitness of a player for a position, on the scale of the attributes: the mean of his
/// attributes, those the position needs counted twice, less what he lacks in familiarity.
pub fn aptitude(
    attrs: &[u8; Attr::COUNT],
    familiarity: &[u8; Position::COUNT],
    position: Position,
    rules: &MatchRules,
) -> f32 {
    let (outfield, keeping) = attrs.split_at(Attr::COUNT - Attr::GOALKEEPING.len());
    let family = if position == Position::Goalkeeper {
        keeping
    } else {
        outfield
    };
    let keys = &rules.positions[&position];
    let sum = |values: &mut dyn Iterator<Item = u8>| values.map(u32::from).sum::<u32>();
    let total =
        sum(&mut family.iter().copied()) + sum(&mut keys.iter().map(|&a| attrs[a as usize]));
    let mean = total as f32 / (family.len() + keys.len()) as f32;
    mean * familiarity_factor(familiarity[position as usize], rules)
}

/// Share of his skills a player keeps in a position he knows this well.
pub(crate) fn familiarity_factor(familiarity: u8, rules: &MatchRules) -> f32 {
    1.0 - rules.duel.unfamiliar_loss * (1.0 - f32::from(familiarity.min(20)) / 20.0)
}
