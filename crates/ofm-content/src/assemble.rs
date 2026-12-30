//! Contents laid over the game together: what they refer to is there, and the seasons they ask for can be played.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_rules::RuleSet;
use ofm_sim::{FEASIBILITY_SEASONS, NewGameError, Simulation, check_feasibility, new_game_with};
use ofm_world::content::{Content, DivisionContent, NationContent, PackRef};
use ofm_world::{GenParams, WorldSize};

use crate::table::code;
use crate::{NationFile, Pack, Problem};

/// Ages of the players of a content on the first day.
const AGES: std::ops::RangeInclusive<i32> = 15..=45;

/// The rules and the content of a new game.
#[derive(Clone, Debug)]
pub struct Setup {
    pub rules: RuleSet,
    pub content: Content,
}

impl Setup {
    pub fn new_game(self, params: &GenParams, seed: u64) -> Result<Simulation, NewGameError> {
        new_game_with(params, self.rules, &self.content, seed)
    }
}

/// Lays the contents, in order, over the rules of `data`. Every mistake is told at once.
pub fn assemble(data: &Path, packs: &[Pack]) -> Result<Setup, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut content = Content::default();
    for (i, pack) in packs.iter().enumerate() {
        let m = &pack.manifest;
        if packs[..i].iter().any(|p| p.manifest.id == m.id) {
            problems.push(Problem::new("pack.toml", "contenu présent deux fois").of(&m.id));
        }
        content.packs.push(PackRef {
            id: m.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
        });
    }
    let shipped = RuleSet::load_dir(data)
        .map_err(|e| vec![Problem::new(data.display().to_string(), e.to_string())])?;
    let layers: Vec<_> = packs.iter().map(|p| p.rules.clone()).collect();
    let rules = match RuleSet::load_layers(data, &layers) {
        Ok(rules) => {
            content.own_profiles = rules.profiles.len() - shipped.profiles.len();
            content.own_calendars = rules.calendars.len() - shipped.calendars.len();
            Some(rules)
        }
        Err(e) => {
            let has = |p: &&Pack| p.rules.iter().any(|(file, _)| *file == e.file);
            let owner = packs.iter().rfind(has).map_or("", |p| &p.manifest.id);
            let key = Some(&e.key).filter(|k| !k.is_empty());
            let key = key.map_or(String::new(), |k| format!("clé {k}, "));
            let say = format!("{key}{}", e.problem);
            problems.push(Problem::new(format!("rules/{}", e.file), say).of(owner));
            None
        }
    };
    // nations by code, then clubs by nation and name
    let mut codes: BTreeMap<&str, usize> = BTreeMap::new();
    for pack in packs {
        for (file, n) in &pack.nations {
            let mut wrong = |say| problems.push(Problem::new(file, say).of(&pack.manifest.id));
            if codes.contains_key(n.code.as_str()) {
                wrong(format!("le code {} est déjà celui d'un autre pays", n.code));
                continue;
            }
            if content.nations.iter().any(|o| o.name == n.name) {
                wrong(format!("il y a déjà un pays « {} »", n.name));
            }
            // the problem of the rules is already told
            let found = match rules.as_ref().map(|r| rules_of(r, n)) {
                Some(Err(say)) => {
                    wrong(say);
                    None
                }
                Some(Ok(found)) => Some(found),
                None => None,
            };
            codes.insert(&n.code, content.nations.len());
            content.nations.push(nation(n, found.unwrap_or_default()));
            if let (Some((profile, calendar)), Some(rules)) = (found, &rules)
                && let Err(say) = feasible(rules, n, profile, calendar)
            {
                wrong(format!("{} : {say}", n.name));
            }
        }
    }
    let mut clubs: BTreeMap<(usize, &str), (usize, usize)> = BTreeMap::new();
    for pack in packs {
        for l in &pack.clubs {
            let problem = |say| {
                let p = Problem::new("clubs.csv", say).of(&pack.manifest.id);
                if l.line > 0 { p.at(l.line) } else { p }
            };
            let Some(&n) = codes.get(l.nation.as_str()) else {
                problems.push(problem(format!("aucun pays de code {}", l.nation)));
                continue;
            };
            let d = usize::from(l.division).wrapping_sub(1);
            let Some(division) = content.nations[n].divisions.get_mut(d) else {
                let say = format!("{} n'a pas de division {}", l.nation, l.division);
                problems.push(problem(say));
                continue;
            };
            if division.given.len() as u32 >= division.clubs {
                let say = format!("{} n'a que {} places", division.name, division.clubs);
                problems.push(problem(say));
                continue;
            }
            if clubs
                .insert((n, &l.club.name), (d, division.given.len()))
                .is_some()
            {
                let say = format!("{} a déjà un club « {} »", l.nation, l.club.name);
                problems.push(problem(say));
                continue;
            }
            division.given.push(l.club.clone());
        }
    }
    let start = GenParams::preset(WorldSize::Demo).start;
    for pack in packs {
        for l in &pack.players {
            let mut wrong = |say| {
                let p = Problem::new("players.csv", say).of(&pack.manifest.id);
                problems.push(if l.line > 0 { p.at(l.line) } else { p });
            };
            let n = codes.get(l.nation.as_str());
            let club = n.and_then(|n| Some((*n, *clubs.get(&(*n, l.club.as_str()))?)));
            let Some((n, (d, c))) = club else {
                wrong(format!("aucun club « {} » dans {}", l.club, l.nation));
                continue;
            };
            let age = l.player.birth.age_on(start);
            if !AGES.contains(&age) {
                let (low, high) = AGES.into_inner();
                wrong(format!(
                    "né le {} : il aurait {age} ans au début, il en faut de {low} à {high}",
                    l.player.birth
                ));
                continue;
            }
            content.nations[n].divisions[d].given[c]
                .players
                .push(l.player.clone());
        }
    }
    match rules {
        Some(rules) if problems.is_empty() => Ok(Setup { rules, content }),
        _ => Err(problems),
    }
}

/// The places of its profile and of its calendar.
fn rules_of(rules: &RuleSet, n: &NationFile) -> Result<(usize, usize), String> {
    let profiles: Vec<&str> = rules.profiles.iter().map(|p| p.name.as_str()).collect();
    let calendars: Vec<&str> = rules.calendars.iter().map(|c| c.name.as_str()).collect();
    let find = |key: &str, all: &[&str], name: &str| {
        let at = all.iter().position(|a| *a == name);
        at.ok_or_else(|| format!("{key} « {name} » : il faut l'un de {}", all.join(", ")))
    };
    Ok((
        find("profile", &profiles, &n.profile)?,
        find("calendar", &calendars, &n.calendar)?,
    ))
}

fn nation(n: &NationFile, (profile, calendar): (usize, usize)) -> NationContent {
    let index = |i: usize| u16::try_from(i).expect("at most 65 536 rules of a kind");
    let division = |d: &crate::DivisionFile| DivisionContent {
        name: d.name.clone(),
        clubs: d.clubs,
        given: Vec::new(),
    };
    NationContent {
        code: code(&n.code).unwrap_or_default(),
        name: n.name.clone(),
        profile: index(profile),
        calendar: index(calendar),
        strength: n.strength,
        first_names: distinct(&n.first_names),
        last_names: distinct(&n.last_names),
        cup: n.cup.clone(),
        supercup: n.supercup.clone(),
        divisions: n.divisions.iter().map(division).collect(),
    }
}

fn distinct(names: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    names.iter().filter(|n| seen.insert(*n)).cloned().collect()
}

/// Whether every season to come can be played.
fn feasible(
    rules: &RuleSet,
    n: &NationFile,
    profile: usize,
    calendar: usize,
) -> Result<(), String> {
    let sizes: Vec<u32> = n.divisions.iter().map(|d| d.clubs).collect();
    let start = GenParams::preset(WorldSize::Demo).start;
    let year = start.ymd().0;
    let opening = rules.calendars[calendar].season_start.resolve(year);
    let first = year - i32::from(opening > start);
    check_feasibility(rules, profile, calendar, &sizes, first, FEASIBILITY_SEASONS)
}
