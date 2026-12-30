//! A player: who he is, how he is, how he evolves and why, and his career.

use std::collections::BTreeMap;

use ofm_rules::{Attr, Family, Position, WeekKind};
use ofm_sim::{
    Progress, character, energy_at, expected_return, injury_risk, load_at, outlook, player_value,
    progress,
};
use ofm_world::{ClubId, ContractKind, Foot, NationId, PersonId, World};

use crate::international::career_text;
use crate::life::mind_lines;
use crate::market::money;
use crate::matches::{absence, hundredths, person_name, position_text};
use crate::{find_labelled, name_of, season_label, team_name};

/// Points of a progress in a unit of an attribute.
const POINT: i64 = 1_000_000;

pub fn attr_text(attr: Attr) -> &'static str {
    match attr {
        Attr::FirstTouch => "contrôle",
        Attr::Passing => "passe",
        Attr::Shooting => "tir",
        Attr::Dribbling => "dribble",
        Attr::Heading => "tête",
        Attr::Tackling => "tacle",
        Attr::Marking => "marquage",
        Attr::SetPieces => "coups de pied arrêtés",
        Attr::Aggression => "agressivité",
        Attr::Anticipation => "anticipation",
        Attr::Composure => "sang-froid",
        Attr::Concentration => "concentration",
        Attr::Creativity => "créativité",
        Attr::Decisions => "décisions",
        Attr::Determination => "détermination",
        Attr::Leadership => "autorité",
        Attr::Positioning => "placement",
        Attr::Teamwork => "jeu d'équipe",
        Attr::Acceleration => "accélération",
        Attr::Pace => "vitesse",
        Attr::Stamina => "endurance",
        Attr::Strength => "force",
        Attr::Jumping => "détente",
        Attr::Agility => "agilité",
        Attr::Balance => "équilibre",
        Attr::ShotStopping => "arrêts",
        Attr::Handling => "prise de balle",
        Attr::HighBalls => "sorties aériennes",
        Attr::Sweeping => "jeu au pied et sorties",
    }
}

pub(crate) fn family_text(family: Family) -> &'static str {
    match family {
        Family::Technical => "technique",
        Family::Mental => "mental",
        Family::Physical => "physique",
        Family::Goalkeeping => "gardien",
    }
}

pub fn week_text(week: WeekKind) -> &'static str {
    match week {
        WeekKind::Holiday => "vacances",
        WeekKind::Preparation => "préparation physique",
        WeekKind::Free => "semaine sans match",
        WeekKind::Single => "un match dans la semaine",
        WeekKind::Double => "deux matchs dans la semaine",
        WeekKind::Crowded => "trois matchs ou plus dans la semaine",
    }
}

/// Tenths of a level as "13,4".
pub fn level_text(tenths: i32) -> String {
    format!("{},{}", tenths / 10, tenths % 10)
}

/// Tenths of a level as "+0,4", "−1,2" or "0,0".
pub fn trend_text(tenths: i64) -> String {
    let sign = match tenths {
        ..0 => "−",
        0 => "",
        1.. => "+",
    };
    format!("{sign}{}", level_text(tenths.unsigned_abs() as i32))
}

pub(crate) fn is_keeper(w: &World, person: PersonId) -> bool {
    w.persons[person.index()].best_position() == Position::Goalkeeper
}

/// Tenths of a level he gains or loses in a year at his present rate.
pub fn trend(w: &World, person: PersonId) -> i64 {
    progress(w, person).yearly(is_keeper(w, person))
}

/// The player named `query`, of a club or of the clubs of a nation when they are given: under
/// contract, or else without a club.
pub fn find_player(
    w: &World,
    query: &str,
    club: Option<ClubId>,
    nation: Option<NationId>,
) -> Result<PersonId, String> {
    let today = w.meta.today;
    let club_of = |p: PersonId| w.owner_contract(p, today).map(|c| w.club_of(c));
    let players = (0..w.persons.len())
        .map(PersonId::from_index)
        .filter(|p| w.persons[p.index()].is_player())
        .map(|p| (p, club_of(p)))
        .filter(|(_, of)| club.is_none() || *of == club)
        .filter(|(_, of)| {
            nation.is_none() || of.map(|c| w.nation_of_team(w.senior_team(c))) == nation
        });
    let labelled = players.map(|(p, of)| {
        let name = person_name(w, p);
        let place = of.map_or("libre", |c| name_of(w, w.clubs[c.index()].name));
        let age = w.persons[p.index()].birth.age_on(today);
        let label = format!("{name} ({place}, {age} ans)");
        (p, name, label)
    });
    find_labelled(labelled, query)
}

fn times(factor: i64) -> String {
    format!("×{}", hundredths((factor / 10) as i32))
}

/// Millionths of a point an attribute, a year, as "+0,35".
fn points_text(points: i64, attrs: usize) -> String {
    let each = points * 100 / (POINT * attrs as i64);
    let sign = if each < 0 { "−" } else { "+" };
    format!("{sign}{}", hundredths(each.unsigned_abs() as i32))
}

/// Every reason of his progress.
pub(crate) fn progress_lines(found: &Progress, keeper: bool) -> Vec<String> {
    let families = |of: &dyn Fn(usize) -> String| {
        (Family::ALL.into_iter().enumerate())
            .filter(|(_, f)| keeper || *f != Family::Goalkeeping)
            .map(|(i, f)| format!("{} {}", family_text(f), of(i)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut lines = vec![format!(
        "Progression : {} par an au rythme actuel",
        trend_text(found.yearly(keeper))
    )];
    let mut factors = vec![
        format!("temps de jeu {}", times(found.playing_time)),
        format!("niveau de ses partenaires {}", times(found.company)),
        format!("enchaînement des matchs {}", times(found.load)),
        format!("sérieux {}", times(found.earnest)),
    ];
    if found.free != 1_000 {
        factors = vec![
            format!("sans club {}", times(found.free)),
            format!("sérieux {}", times(found.earnest)),
        ];
    }
    // not what he has left to gain: with his level, it would give his potential away
    lines.push(format!(
        "  à son âge, {} % de ce qui reste à gagner vient en un an",
        (found.pace + 5) / 10
    ));
    lines.push(format!("  {}", factors.join(", ")));
    if found.free == 1_000 {
        lines.push(format!(
            "  entraînement : {}",
            families(&|i| times(found.training[i]))
        ));
        lines.push(format!(
            "  encadrement : {}",
            families(&|i| times(found.staff[i]))
        ));
    }
    if found.out {
        lines.push("  blessé : aucun progrès, le physique baisse après quatre semaines".into());
    }
    lines.push(format!(
        "  par attribut et par an : {}",
        families(&|i| points_text(found.points[i], Family::ALL[i].attrs().len()))
    ));
    lines
}

/// "0 but", "1 but", "2 buts".
fn count(n: u32, one: &str) -> String {
    format!("{n} {one}{}", if n > 1 { "s" } else { "" })
}

/// Matches, goals, assists and mean rating of each season, club by club.
fn career_lines(w: &World, person: PersonId) -> Vec<String> {
    let mut rows = BTreeMap::new();
    for s in w.club_seasons_of(person) {
        let season = &w.seasons[w.editions[s.edition.index()].season.index()];
        let row = (rows.entry((season.start, s.team)))
            .or_insert_with(|| (season_label(season), [0u32; 5]));
        let own = [
            s.matches.into(),
            s.minutes.into(),
            s.goals.into(),
            s.assists.into(),
            s.ratings,
        ];
        row.1.iter_mut().zip(own).for_each(|(sum, n)| *sum += n);
    }
    let mut lines = vec!["Carrière".to_owned()];
    if rows.is_empty() {
        lines.push("  aucun match".into());
    }
    for ((_, team), (season, [matches, minutes, goals, assists, ratings])) in rows {
        lines.push(format!(
            "  {season:<7}  {} : {}, {minutes} min, {}, {}, note {}",
            team_name(w, team),
            count(matches, "match"),
            count(goals, "but"),
            count(assists, "passe"),
            hundredths((ratings / matches.max(1)) as i32)
        ));
    }
    lines.extend(career_text(w, person).map(|text| format!("  sélection  {text}")));
    lines
}

pub(crate) fn rhythm_text(w: &World, person: PersonId) -> &'static str {
    match character(w, person).ahead {
        ..-6 => "mûrit tard",
        7.. => "mûrit tôt",
        _ => "mûrit à l'âge habituel",
    }
}

pub fn player_lines(w: &World, person: PersonId) -> Vec<String> {
    let today = w.meta.today;
    let (p, keeper) = (&w.persons[person.index()], is_keeper(w, person));
    let foot = match p.foot {
        Foot::Left => "gaucher",
        Foot::Right => "droitier",
        Foot::Both => "deux pieds",
    };
    let positions: Vec<&str> = (Position::ALL.into_iter())
        .filter(|&at| p.positions[at as usize] >= 15 && at != p.best_position())
        .map(position_text)
        .collect();
    let also = if positions.is_empty() {
        String::new()
    } else {
        format!(" (aussi {})", positions.join(", "))
    };
    let mut lines = vec![
        format!(
            "{} — {} ans, né le {}, {}",
            person_name(w, person),
            p.birth.age_on(today),
            p.birth,
            name_of(w, w.nations[p.nation.index()].name)
        ),
        format!(
            "  {}{also}, {foot}, {} cm, {} kg",
            position_text(p.best_position()),
            p.height_cm,
            p.weight_kg
        ),
    ];
    match w.owner_contract(person, today) {
        Some(id) => {
            let c = &w.contracts[id.index()];
            let loan = (w.contracts_of_person(person).iter())
                .map(|c| &w.contracts[c.index()])
                .find(|c| c.kind == ContractKind::Loan && (c.start..=c.end).contains(&today))
                .map(|c| format!(", prêté à {}", team_name(w, c.team)))
                .unwrap_or_default();
            lines.push(format!(
                "  {}{loan}, {} par semaine jusqu'au {}, valeur {}",
                team_name(w, c.team),
                money(c.weekly_wage.into()),
                c.end,
                money(player_value(w, person, today))
            ));
        }
        None => lines.push("  sans club".into()),
    }
    lines.push(format!(
        "  niveau {}, potentiel estimé par les clubs {}",
        level_text(p.ability()),
        level_text(outlook(w, person, today))
    ));

    let mut state = format!(
        "État : forme {} %, fatigue des derniers matchs {}, risque de blessure {} % de la normale",
        energy_at(p, today, &w.rules) / 10,
        hundredths(load_at(p, today, &w.rules.development.load).into()),
        injury_risk(w, person)
    );
    let absent = absence(w, person);
    if !absent.is_empty() {
        state += &format!(", {absent}");
    }
    lines.push(state);
    let ailment = p.last_ailment().map(|row| &w.rules.matches.ailments[row]);
    if let (Some(ailment), None) = (ailment, expected_return(w, person)) {
        lines.push(format!(
            "  dernière blessure : {}, de retour le {}",
            ailment.name, p.fit_from
        ));
    }

    lines.extend(mind_lines(w, person));

    for family in Family::ALL {
        if family == Family::Goalkeeping && !keeper {
            continue;
        }
        let list: Vec<String> = (family.attrs().iter())
            .map(|&a| format!("{} {}", attr_text(a), p.attr(a)))
            .collect();
        lines.push(format!(
            "  {:<9} : {}",
            family_text(family),
            list.join(", ")
        ));
    }
    lines.extend(progress_lines(&progress(w, person), keeper));
    lines.push(format!("  {}", rhythm_text(w, person)));
    lines.extend(career_lines(w, person));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::rules;
    use ofm_core::Date;
    use ofm_sim::new_game;
    use ofm_world::{GenParams, WorldSize};

    #[test]
    fn a_single_goal_is_not_a_plural() {
        let texts = [0, 1, 2].map(|n| count(n, "but"));
        assert_eq!(texts, ["0 but", "1 but", "2 buts"]);
    }

    #[test]
    fn texts() {
        assert_eq!(trend_text(4), "+0,4");
        assert_eq!(trend_text(-12), "−1,2");
        assert_eq!(trend_text(0), "0,0");
        assert_eq!(points_text(-7 * POINT / 2, 7), "−0,50");
        assert_eq!(times(1_050), "×1,05");
    }

    #[test]
    fn a_player_is_shown_with_his_state_the_reasons_of_his_progress_and_his_career() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.advance_until(Date::from_ymd(2026, 12, 1).unwrap());
        let mut w = sim.into_world();
        let today = w.meta.today;
        let club = ClubId(0);
        let squad: Vec<PersonId> = (w.squad_at(w.senior_team(club), today))
            .filter(|p| w.persons[p.index()].is_player())
            .collect();
        let played = |p: &&PersonId| !w.player_seasons_of(**p).is_empty();
        let field = *(squad.iter().filter(played))
            .find(|p| !is_keeper(&w, **p) && w.persons[p.index()].fit_from <= today)
            .unwrap();
        let says = |lines: &[String], text: &str| lines.iter().any(|l| l.contains(text));

        let shown = player_lines(&w, field);
        assert!(shown[0].starts_with(&person_name(&w, field)));
        for text in [
            "potentiel estimé",
            "temps de jeu ×",
            "encadrement :",
            "vitesse",
            "2026-27",
        ] {
            assert!(says(&shown, text), "{text} :\n{}", shown.join("\n"));
        }
        assert!(!says(&shown, "prise de balle"));
        // his true potential is nobody's to know: the same lines whatever it is, but for the rate
        let reasons = |lines: &[String]| -> Vec<String> {
            let hidden = ["Progression", "par attribut", "potentiel estimé"];
            let told = |l: &&String| !hidden.iter().any(|h| l.contains(h));
            lines.iter().filter(told).cloned().collect()
        };
        let mut other = w.clone();
        let potential = &mut other.persons[field.index()].potential;
        *potential = if *potential == 20 { 19 } else { *potential + 1 };
        assert_eq!(reasons(&player_lines(&other, field)), reasons(&shown));
        let keeper = *squad.iter().find(|p| is_keeper(&w, **p)).unwrap();
        assert!(says(&player_lines(&w, keeper), "prise de balle"));

        // hurt for two months: the injury is named and the date is about right
        let p = &mut w.persons[field.index()];
        (p.fit_from, p.ailment) = (today.add_days(60), 1);
        let name = w.rules.matches.ailments[0].name.clone();
        let back = expected_return(&w, field).unwrap();
        assert!((45..=75).contains(&(back.days() - today.days())));
        let hurt = player_lines(&w, field);
        assert!(says(
            &hurt,
            &format!("{name}, retour vers le {}", crate::short(back))
        ));
        assert!(says(&hurt, "aucun progrès"));

        assert_eq!(
            find_player(&w, &person_name(&w, field), Some(club), None),
            Ok(field)
        );
        assert!(find_player(&w, "Zzz", None, None).is_err());
        let free = (0..w.persons.len())
            .map(PersonId::from_index)
            .find(|p| w.persons[p.index()].is_player() && w.owner_contract(*p, today).is_none())
            .unwrap();
        assert!(says(&player_lines(&w, free), "sans club ×"));
    }
}
