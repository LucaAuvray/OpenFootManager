//! The news in words, from the texts of the rules.

use ofm_core::mix64;
use ofm_rules::{Group, Story};
use ofm_sim::{News, Why};
use ofm_world::{ContractKind, World};

use crate::life::exit_text;
use crate::market::{club_name, end_text, money, penalty_text};
use crate::matches::{ban_text, person_name};
use crate::view::{Screen, Tone};
use crate::{competition_of, international, name_of, score_text, short, team_name};

pub fn group_text(group: Group) -> &'static str {
    match group {
        Group::Results => "Résultats",
        Group::Transfers => "Transferts",
        Group::Squad => "Effectif",
        Group::Club => "Club",
        Group::Elsewhere => "Ailleurs",
    }
}

/// One of the texts of the story, always the same for the same news.
pub fn news_text(w: &World, n: &News) -> String {
    let texts = &w.rules.news.story(n.story).texts;
    let about = n.person.map_or(0, |p| u64::from(p.0) + 1);
    let about = about << 32 | u64::from(n.club.0);
    let draw = mix64(mix64(n.on.days() as u64 ^ about) ^ n.story as u64);
    let mut text = texts[(draw % texts.len() as u64) as usize].clone();
    let mut fill = |blank: &str, by: &dyn Fn() -> Option<String>| {
        if text.contains(blank) {
            text = text.replace(blank, &by().unwrap_or_else(|| "—".into()));
        }
    };
    fill("{club}", &|| Some(club_name(w, n.club).to_owned()));
    fill("{adversaire}", &|| {
        n.other.map(|c| club_name(w, c).to_owned())
    });
    fill("{joueur}", &|| n.person.map(|p| person_name(w, p)));
    fill("{score}", &|| {
        let f = &w.fixtures[n.fixture?.index()];
        // the goals of the home team come first
        let score = f.score.as_ref()?;
        let away = w.teams[f.away.index()].club() == n.club;
        Some(score_text(score) + if away { " à l'extérieur" } else { "" })
    });
    fill("{montant}", &|| {
        Some(match (n.why, n.number) {
            (Some(Why::Deal(ContractKind::Loan)), _) => "prêt".into(),
            (_, 0) => "sans indemnité".into(),
            (_, fee) => money(fee),
        })
    });
    fill("{date}", &|| n.until.map(short));
    fill("{nombre}", &|| Some(n.number.to_string()));
    fill("{competition}", &|| {
        let name = || {
            name_of(w, competition_of(w, n.edition?).name)
                .to_owned()
                .into()
        };
        international::title(w, n.edition?).or_else(name)
    });
    fill("{nation}", &|| {
        Some(international::nation_name(w, n.nation?).to_owned())
    });
    fill("{motif}", &|| match n.why {
        Some(Why::Ban(reason)) => Some(ban_text(reason)),
        Some(Why::Exit(exit)) => Some(exit_text(exit).into()),
        Some(Why::Penalty(penalty)) => Some(penalty_text(penalty)),
        Some(Why::Answer(end)) => Some(end_text(end)),
        Some(Why::Deal(_)) => None,
        None => {
            let row = w.persons[n.person?.index()].last_ailment();
            Some(row.map_or("blessure".into(), |row| {
                w.rules.matches.ailments[row].name.clone()
            }))
        }
    });
    fill("{resultats}", &|| {
        let own = w.senior_team(n.club);
        let of_day = (w.fixtures_of(n.edition?).iter())
            .map(|f| &w.fixtures[f.index()])
            .filter(|f| f.date == n.on && f.home != own && f.away != own);
        let told = of_day.filter_map(|f| {
            let score = score_text(f.score.as_ref()?);
            Some(format!(
                "{} {score} {}",
                team_name(w, f.home),
                team_name(w, f.away)
            ))
        });
        Some(told.collect::<Vec<_>>().join(", "))
    });
    text
}

/// Where it leads.
pub(crate) fn news_screen(n: &News) -> Screen {
    match n.story {
        Story::BigWin | Story::Win | Story::Draw | Story::Defeat | Story::HeavyDefeat => {
            n.fixture.map_or(Screen::News(None), Screen::Match)
        }
        Story::Round | Story::Trophy | Story::Promoted | Story::Relegated | Story::NationTrophy => {
            n.edition.map_or(Screen::Competitions, Screen::Edition)
        }
        Story::Offer => Screen::Market,
        Story::Signing
        | Story::Sale
        | Story::Transfer
        | Story::Answered
        | Story::Injury
        | Story::Suspension
        | Story::Unhappy
        | Story::PromiseKept
        | Story::PromiseBroken => n.person.map_or(Screen::Squad(n.club), Screen::Player),
        Story::Youth => Screen::Academy(n.club),
        Story::Expiry | Story::CalledUp => Screen::Squad(n.club),
        Story::Press => Screen::Press,
        Story::Ultimatum => Screen::Board,
        Story::Sanction => Screen::Finances(n.club),
        Story::CoachOut | Story::CoachIn => Screen::Club(n.club),
        Story::Report => n.person.map_or(Screen::Market, Screen::Player),
        Story::ScoutBack => Screen::Scouts(None),
    }
}

/// Good or bad for him.
pub fn news_tone(n: &News) -> Tone {
    match n.story {
        Story::BigWin | Story::Win | Story::Promoted | Story::PromiseKept => Tone::Good,
        Story::Defeat
        | Story::HeavyDefeat
        | Story::Relegated
        | Story::Injury
        | Story::Unhappy
        | Story::PromiseBroken
        | Story::Ultimatum
        | Story::Sanction => Tone::Bad,
        Story::Draw | Story::Suspension | Story::Expiry => Tone::Fair,
        Story::Offer | Story::Answered | Story::Press | Story::Report | Story::ScoutBack => {
            Tone::Accent
        }
        _ => Tone::Plain,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ofm_sim::{new_game, news};
    use ofm_world::{ClubId, GenParams, WorldSize};

    use super::*;
    use crate::tests::rules;

    #[test]
    fn every_news_of_a_season_is_a_full_sentence() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let club = ClubId(3);
        sim.take_charge(club, ("Ada", "Lune"), None).unwrap();
        let mut told = BTreeSet::new();
        for _ in 0..19 {
            sim.advance_until(sim.world().meta.today.add_days(20));
            let w = sim.world();
            for n in news(w, club) {
                let text = news_text(w, &n);
                assert!(!text.contains(['{', '}', '—']), "{n:?} : {text}");
                assert!(text.ends_with('.') || text.ends_with('!'), "{text}");
                assert_eq!(text, news_text(w, &n));
                told.insert(n.story);
            }
        }
        assert!(told.len() >= 12, "{told:?}");
    }
}
