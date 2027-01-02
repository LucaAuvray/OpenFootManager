//! The calendar a content gives to a division: every match of its first season, each once.

use std::collections::{BTreeMap, BTreeSet};

use ofm_core::Date;
use ofm_rules::{RuleSet, season_dates};
use ofm_world::content::{FixtureContent, NationContent};

use crate::assemble::first_year;
use crate::pack::{FIXTURES, iso};
use crate::{Pack, Problem};

/// Where a match is written.
type Place<'a> = (&'a str, usize);

fn problem((pack, line): Place, say: String) -> Problem {
    let p = Problem::new(FIXTURES, say).of(pack);
    if line > 0 { p.at(line) } else { p }
}

/// Puts the matches of `packs` in the divisions of `nations`, found by code; clubs are found by nation and name. A
/// calendar is whole or refused. Without `rules`, already refused, its size and its dates are not checked.
pub(crate) fn lay(
    packs: &[Pack],
    rules: Option<&RuleSet>,
    nations: &mut [NationContent],
    codes: &BTreeMap<&str, usize>,
    clubs: &BTreeMap<(usize, &str), (usize, usize)>,
    problems: &mut Vec<Problem>,
) {
    let mut calendars: BTreeMap<(usize, usize), Vec<(Place, FixtureContent)>> = BTreeMap::new();
    for pack in packs {
        for l in &pack.fixtures {
            let at = (pack.manifest.id.as_str(), l.line);
            let Some(&n) = codes.get(l.nation.as_str()) else {
                problems.push(problem(at, format!("aucun pays de code {}", l.nation)));
                continue;
            };
            let d = usize::from(l.division) - 1;
            let [home, away] = [&l.home, &l.away].map(|name| {
                let found = clubs.get(&(n, name.as_str())).filter(|c| c.0 == d);
                if found.is_none() {
                    let division = l.division;
                    let say = format!(
                        "aucun club « {name} » en division {division} de {}",
                        l.nation
                    );
                    problems.push(problem(at, say));
                }
                found.map(|c| c.1)
            });
            let (Some(home), Some(away)) = (home, away) else {
                continue;
            };
            let match_ = FixtureContent {
                round: l.round,
                date: l.date,
                home,
                away,
            };
            calendars.entry((n, d)).or_default().push((at, match_));
        }
    }
    for ((n, d), matches) in calendars {
        let before = problems.len();
        check(rules, &nations[n], d, &matches, problems);
        if problems.len() == before {
            let fixtures = matches.into_iter().map(|m| m.1).collect();
            nations[n].divisions[d].fixtures = fixtures;
        }
    }
}

fn check(
    rules: Option<&RuleSet>,
    nation: &NationContent,
    at: usize,
    matches: &[(Place, FixtureContent)],
    problems: &mut Vec<Problem>,
) {
    let division = &nation.divisions[at];
    let first = matches[0].0;
    let groups = rules.map_or(1, |r| r.profiles[usize::from(nation.profile)].groups(at));
    if (division.given.len() as u32) < division.clubs {
        let say = format!(
            "{} : {} clubs donnés sur {}, un calendrier les demande tous",
            division.name,
            division.given.len(),
            division.clubs
        );
        problems.push(problem(first, say));
        return;
    }
    // where each club plays is known: a full group has no other
    if let Some(club) = (division.given.iter()).find(|c| groups > 1 && c.group.is_none()) {
        let say = format!(
            "{} : {} n'a pas de groupe, un calendrier les demande tous",
            division.name, club.name
        );
        problems.push(problem(first, say));
        return;
    }
    let Some(rules) = rules else { return };
    let calendar = usize::from(nation.calendar);
    // those of its groups, when a second stage follows
    let own = rules.calendars[calendar].division(at).stage(false);
    let dates = season_dates(&own, first_year(rules, calendar));
    let legs = usize::from(rules.profiles[usize::from(nation.profile)].legs());
    let clubs = division.given.len();
    let each = clubs / groups as usize;
    let rounds = legs * (each - 1 + each % 2);
    let name = |club: usize| &division.given[club].name;
    let mut wrong = |at, say| problems.push(problem(at, say));

    let mut met: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut busy = BTreeSet::new();
    let mut days: Vec<Vec<(Date, Place)>> = vec![Vec::new(); clubs];
    let mut sound = true;
    for &(at, m) in matches {
        let mut say = |text| {
            sound = false;
            wrong(at, text);
        };
        if m.home == m.away {
            say(format!("{} joue contre lui-même", name(m.home)));
            continue;
        }
        let [home, away] = [m.home, m.away].map(|club| division.given[club].group);
        if groups > 1 && home != away {
            say(format!(
                "{} et {} ne sont pas du même groupe",
                name(m.home),
                name(m.away)
            ));
            continue;
        }
        let there = met.entry((m.home, m.away)).or_default();
        *there += 1;
        // with an odd number of legs, one more at home than away
        if *there > legs.div_ceil(2) {
            say(format!(
                "{} – {} est donné deux fois",
                name(m.home),
                name(m.away)
            ));
        }
        if usize::from(m.round) > rounds {
            say(format!("journée {} : il y en a {rounds}", m.round));
        }
        if !(dates.start..=dates.league_end).contains(&m.date) {
            say(format!(
                "le {} est hors de la saison, du {} au {}",
                iso(m.date),
                iso(dates.start),
                iso(dates.league_end)
            ));
        }
        for club in [m.home, m.away] {
            days[club].push((m.date, at));
            if !busy.insert((m.round, club)) {
                say(format!(
                    "{} a déjà un match à la journée {}",
                    name(club),
                    m.round
                ));
            }
        }
    }
    let rest = i32::from(rules.defaults.min_rest_days);
    for (club, days) in days.iter_mut().enumerate() {
        days.sort_unstable();
        for pair in days.windows(2) {
            let ((one, _), (other, at)) = (pair[0], pair[1]);
            if other.days() - one.days() < rest {
                sound = false;
                let say = format!(
                    "{} joue le {} et le {} : il faut {rest} jours entre deux matchs",
                    name(club),
                    iso(one),
                    iso(other)
                );
                wrong(at, say);
            }
        }
    }
    let whole = groups as usize * (each * (each - 1) / 2 * legs);
    if sound && matches.len() != whole {
        let say = format!(
            "{} : {} matchs donnés sur {whole}",
            division.name,
            matches.len()
        );
        wrong(first, say);
    }
}
