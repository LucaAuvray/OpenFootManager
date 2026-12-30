//! What the news tell: how much each story matters, and the ways to tell it.

use serde::{Deserialize, Serialize};

use crate::rules::{RulesError, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Results,
    Transfers,
    Squad,
    Club,
    /// About the other clubs.
    Elsewhere,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Results,
        Group::Transfers,
        Group::Squad,
        Group::Club,
        Group::Elsewhere,
    ];
}

/// Something worth telling to a coach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Story {
    BigWin,
    Win,
    Draw,
    Defeat,
    HeavyDefeat,
    /// The other matches of his league on a day.
    Round,
    Trophy,
    Promoted,
    Relegated,
    Signing,
    Sale,
    /// Between two other clubs.
    Transfer,
    /// For one of his players.
    Offer,
    /// Of another human, to his own offer.
    Answered,
    Injury,
    Suspension,
    Unhappy,
    PromiseKept,
    PromiseBroken,
    Youth,
    Expiry,
    Press,
    Ultimatum,
    Sanction,
    CoachOut,
    CoachIn,
    /// Nothing is left to learn of a player his scouts follow.
    Report,
    /// A scout is back from a mission.
    ScoutBack,
    /// Some of his players leave for the team of their nation.
    CalledUp,
    /// A nation wins a competition.
    NationTrophy,
}

impl Story {
    pub const ALL: [Story; 30] = [
        Story::BigWin,
        Story::Win,
        Story::Draw,
        Story::Defeat,
        Story::HeavyDefeat,
        Story::Round,
        Story::Trophy,
        Story::Promoted,
        Story::Relegated,
        Story::Signing,
        Story::Sale,
        Story::Transfer,
        Story::Offer,
        Story::Answered,
        Story::Injury,
        Story::Suspension,
        Story::Unhappy,
        Story::PromiseKept,
        Story::PromiseBroken,
        Story::Youth,
        Story::Expiry,
        Story::Press,
        Story::Ultimatum,
        Story::Sanction,
        Story::CoachOut,
        Story::CoachIn,
        Story::Report,
        Story::ScoutBack,
        Story::CalledUp,
        Story::NationTrophy,
    ];

    /// The blanks its texts may have.
    pub fn blanks(self) -> &'static [&'static str] {
        match self {
            Story::BigWin | Story::Win | Story::Draw | Story::Defeat | Story::HeavyDefeat => {
                &["{club}", "{adversaire}", "{score}", "{competition}"]
            }
            Story::Round => &["{competition}", "{resultats}"],
            Story::Trophy => &["{club}", "{competition}"],
            Story::Promoted | Story::Relegated => &["{club}"],
            Story::Signing | Story::Transfer => &["{joueur}", "{club}", "{montant}"],
            Story::Sale => &["{joueur}", "{club}", "{adversaire}", "{montant}"],
            Story::Offer => &["{joueur}", "{club}", "{adversaire}", "{montant}", "{date}"],
            Story::Answered => &["{joueur}", "{club}", "{adversaire}", "{motif}"],
            Story::Injury => &["{joueur}", "{motif}", "{date}"],
            Story::Suspension => &["{joueur}", "{motif}", "{nombre}"],
            Story::Unhappy | Story::PromiseKept | Story::PromiseBroken => &["{joueur}"],
            Story::Youth | Story::Press | Story::Ultimatum => &["{club}", "{nombre}"],
            Story::Expiry => &["{date}", "{nombre}"],
            Story::Sanction => &["{club}", "{motif}"],
            Story::CoachOut => &["{joueur}", "{club}", "{motif}"],
            Story::CoachIn => &["{joueur}", "{club}"],
            Story::Report => &["{joueur}"],
            Story::ScoutBack => &["{competition}", "{nombre}"],
            Story::CalledUp => &["{club}", "{nombre}", "{date}"],
            Story::NationTrophy => &["{nation}", "{competition}"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoryRules {
    pub story: Story,
    pub group: Group,
    /// Of two stories of a day, the heavier comes first.
    pub weight: u8,
    /// Days stop going by when it happens.
    #[serde(default)]
    pub stops: bool,
    pub texts: Vec<String>,
}

/// `data/news.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsRules {
    /// How long a story stays.
    pub days: u16,
    /// Most stories of a kind about the other clubs, a day.
    pub elsewhere: u8,
    /// Days out from which an injury stops the days.
    pub long_injury: u16,
    /// Days before the end of a contract when it becomes a story.
    pub expiry: u16,
    pub stories: Vec<StoryRules>,
}

impl NewsRules {
    pub fn story(&self, story: Story) -> &StoryRules {
        let found = self.stories.iter().find(|s| s.story == story);
        found.expect("checked rules")
    }

    pub(crate) fn check(&self) -> Result<(), RulesError> {
        ensure(
            (1..=60).contains(&self.days) && (1..=20).contains(&self.elsewhere),
            "days",
            "days de 1 à 60 et elsewhere de 1 à 20 attendus",
        )?;
        ensure(
            (1..=365).contains(&self.expiry),
            "expiry",
            "de 1 à 365 jours attendus",
        )?;
        for story in Story::ALL {
            let count = self.stories.iter().filter(|s| s.story == story).count();
            ensure(
                count == 1,
                "stories",
                format!("{story:?} : un sujet attendu, {count} trouvé(s)"),
            )?;
        }
        for (i, s) in self.stories.iter().enumerate() {
            let key = format!("stories[{i}]");
            ensure(s.weight <= 100, &key, "poids de 0 à 100 attendu")?;
            ensure(
                (2..=50).contains(&s.texts.len()),
                &key,
                "2 textes au moins : ils ne doivent pas se répéter",
            )?;
            for t in &s.texts {
                let rest = (s.story.blanks().iter()).fold(t.clone(), |t, b| t.replace(b, ""));
                ensure(
                    !rest.trim().is_empty() && !rest.contains(['{', '}']),
                    &key,
                    format!("texte vide ou champ inconnu ici : {t}"),
                )?;
            }
        }
        Ok(())
    }
}
