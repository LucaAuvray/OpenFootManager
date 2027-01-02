//! Contents laid over the game together: what they refer to is there, and the seasons they ask for can be played.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::Path;

use ofm_rules::{CupRules, RuleSet};
use ofm_sim::{
    FEASIBILITY_SEASONS, NewGameError, Simulation, check_feasibility, check_reserves, new_game_with,
};
use ofm_world::content::{
    ClubContent, Content, CountryContent, DivisionContent, NationContent, PackRef,
};
use ofm_world::{GenParams, WorldSize};

use crate::table::{code, date};
use crate::{NationFile, Pack, Problem, fixtures};

/// Ages of the players and of the coaches of a content on the first day.
const AGES: RangeInclusive<i32> = 15..=45;
const COACH_AGES: RangeInclusive<i32> = 20..=90;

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
            if let (Some((profile, calendar)), Some(rules)) = (found, &rules) {
                if let Err(say) = feasible(rules, n, profile, calendar) {
                    wrong(format!("{} : {say}", n.name));
                } else if rules.profiles[profile].league_cup.is_none() {
                    let given = [
                        ("league_cup", n.league_cup.is_some()),
                        ("league_cup_stadium", n.league_cup_stadium.is_some()),
                    ];
                    for (key, _) in given.into_iter().filter(|g| g.1) {
                        let say = "n'a pas de coupe de la ligue";
                        wrong(format!("{key} : le profil « {} » {say}", n.profile));
                    }
                }
            }
        }
    }
    // several contents may tell of the same country
    let mut names: BTreeMap<[u8; 3], &str> = BTreeMap::new();
    let nations = packs.iter().flat_map(|p| &p.nations);
    names.extend(nations.filter_map(|(_, n)| Some((code(&n.code)?, n.name.as_str()))));
    for pack in packs {
        for l in &pack.countries {
            let c = &l.country;
            let label = String::from_utf8_lossy(&c.code);
            let taken = names.values().any(|name| *name == c.name);
            let say = match names.get(&c.code) {
                Some(name) if *name == c.name => continue,
                Some(name) => format!("le code {label} est déjà celui de « {name} »"),
                None if taken => format!("il y a déjà un pays « {} »", c.name),
                None => {
                    names.insert(c.code, &c.name);
                    // the game invents its divisions, and made its own rules for divisions of any size
                    let profiles = shipped.profiles.iter().map(|p| p.name.as_str()).collect();
                    let calendars = shipped.calendars.iter().map(|c| c.name.as_str()).collect();
                    let place = |key, all, name: &Option<String>| -> Result<Option<u16>, String> {
                        let at = name.as_deref().map(|name| place_of(key, all, name));
                        Ok(at.transpose()?.map(index))
                    };
                    let found = place("profile", profiles, &l.profile)
                        .and_then(|p| Ok((p, place("calendar", calendars, &l.calendar)?)));
                    match found {
                        Ok((profile, calendar)) => {
                            content.countries.push(CountryContent {
                                profile,
                                calendar,
                                ..c.clone()
                            });
                            continue;
                        }
                        Err(say) => say,
                    }
                }
            };
            let p = Problem::new("countries.csv", say).of(&pack.manifest.id);
            problems.push(if l.line > 0 { p.at(l.line) } else { p });
        }
    }
    // without a list of countries, a code no nation has is accepted
    let stateless = |nationality: Option<[u8; 3]>| {
        let unknown =
            nationality.filter(|n| !content.countries.is_empty() && !names.contains_key(n));
        unknown.map(|n| {
            let label = String::from_utf8_lossy(&n).into_owned();
            format!("aucun pays de code {label}, ni dans nations/ ni dans countries.csv")
        })
    };
    let start = GenParams::preset(WorldSize::Demo).start;
    let mut clubs: BTreeMap<(usize, &str), (usize, usize)> = BTreeMap::new();
    let mut places = BTreeSet::new();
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
            let top = content.nations[n].divisions.first().map_or(0, |d| d.clubs);
            let club = &l.club;
            let profile =
                (rules.as_ref()).map(|r| &r.profiles[usize::from(content.nations[n].profile)]);
            let second = profile.is_none_or(|p| p.league_cup.is_some());
            let cup = profile.map(|p| &p.cup);
            // a cup of the leagues for the best clubs has the numbers instead
            let best = profile.and_then(|p| p.league_cup.as_ref());
            let best = best.filter(|cup| !cup.best.is_empty());
            // each club of a cup with two pots has a number, reserve teams aside
            let drawn = |cup: &CupRules| {
                let divisions = content.nations[n].divisions.iter().enumerate();
                let taken = divisions.filter(|(d, _)| cup.takes(*d));
                let own = packs.iter().flat_map(|p| &p.clubs);
                let own = own.filter(|o| o.nation == l.nation && o.club.reserve_of.is_some());
                let reserves = own.filter(|o| cup.takes(usize::from(o.division).wrapping_sub(1)));
                let clubs = taken.map(|(_, d)| d.clubs).sum::<u32>();
                clubs.saturating_sub(reserves.count() as u32)
            };
            let bracket = |cup: &CupRules| best.unwrap_or(cup).bracket.clone();
            let numbers = cup.map_or(u32::MAX, |cup| match bracket(cup) {
                Some(bracket) => bracket.clubs(),
                None => cup.pots.map_or(0, |_| drawn(cup)),
            });
            let continental = rules.as_ref().map_or(u32::MAX, |r| {
                (r.continental.as_ref()).map_or(0, |c| c.competitions.len() as u32)
            });
            // a continental competition has one winner, whatever the nation
            for (of, what, place, last) in [
                (n, "last_season", club.last_season, top),
                (n, "last_cup", club.last_cup, 2),
                (
                    n,
                    "last_league_cup",
                    club.last_league_cup,
                    if second { 2 } else { 0 },
                ),
                (
                    usize::MAX,
                    "last_continental",
                    club.last_continental,
                    continental,
                ),
                (n, "cup_rank", club.cup_rank, numbers),
            ] {
                let Some(place) = place else { continue };
                if u32::from(place) > last {
                    let say = format!("{what} : {place}, il n'y a que {last} places");
                    problems.push(problem(say));
                } else if !places.insert((of, what, place)) {
                    let say = format!("{what} : un autre club a déjà la place {place}");
                    problems.push(problem(say));
                }
            }
            let groups = |division: usize| {
                let profile = usize::from(content.nations[n].profile);
                (rules.as_ref()).map_or(u32::MAX, |r| r.profiles[profile].groups(division))
            };
            let most = (0..content.nations[n].divisions.len()).map(groups).max();
            let most = most.unwrap_or(1);
            if let Some(group) = club.group.filter(|g| u32::from(*g) > most) {
                let say = format!("group : {group}, les divisions ont {most} groupe(s) au plus");
                problems.push(problem(say));
            }
            let here = groups(d);
            // the divisions of the cup, and the one whose best clubs are invited
            let plays = |cup: &CupRules| {
                let most = cup.divisions.filter(|_| best.is_none());
                most.is_none_or(|most| d <= usize::from(most))
            };
            if club.cup_rank.is_some() && (club.reserve_of.is_some() || !cup.is_none_or(plays)) {
                let say = format!("cup_rank : {} ne joue pas la coupe", club.name);
                problems.push(problem(say));
            }
            if let Some(coach) = &club.coach {
                problems.extend(stateless(coach.nationality).map(problem));
                let age = coach.birth.map(|b| b.age_on(start));
                if age.is_some_and(|a| !COACH_AGES.contains(&a)) {
                    let (low, high) = COACH_AGES.into_inner();
                    let say = format!("coach_birth : il faut un entraîneur de {low} à {high} ans");
                    problems.push(problem(say));
                }
            }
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
            let same = |c: &&ClubContent| c.group.is_some() && c.group == l.club.group;
            let others = division.given.iter().filter(same).count() as u32;
            if rules.is_some() && here > 1 && others >= division.clubs / here {
                let (group, room) = (l.club.group.unwrap_or(0), division.clubs / here);
                let say = format!(
                    "{}, groupe {group} : il n'a que {room} places",
                    division.name
                );
                problems.push(problem(say));
            }
            division.given.push(l.club.clone());
        }
    }
    for pack in packs {
        for l in pack.clubs.iter().filter(|l| l.club.reserve_of.is_some()) {
            let n = codes.get(l.nation.as_str());
            let Some((n, &(d, _))) = n.and_then(|n| Some((*n, clubs.get(&(*n, &l.club.name))?)))
            else {
                continue; // already told
            };
            let highest = rules.as_ref().map_or(1, |r| {
                r.profiles[usize::from(content.nations[n].profile)].reserves_from()
            });
            if let Err(say) = reserve(&content.nations[n], &l.club, d, highest) {
                let p = Problem::new("clubs.csv", format!("reserve_of : {say}"));
                let p = p.of(&pack.manifest.id);
                problems.push(if l.line > 0 { p.at(l.line) } else { p });
            }
        }
    }
    if let Some(rules) = rules.as_ref().filter(|_| problems.is_empty()) {
        for (file, n, owner) in
            (packs.iter()).flat_map(|p| p.nations.iter().map(|(f, n)| (f, n, &p.manifest.id)))
        {
            let Some(own) = codes.get(n.code.as_str()).map(|n| &content.nations[*n]) else {
                continue;
            };
            let sizes: Vec<u32> = own.divisions.iter().map(|d| d.clubs).collect();
            let given = own.divisions.iter().flat_map(|d| &d.given);
            let reserves = given.filter(|c| c.reserve_of.is_some()).count() as u32;
            if let Err(say) = check_reserves(rules, own.profile.into(), &sizes, reserves) {
                problems.push(Problem::new(file, format!("{} : {say}", n.name)).of(owner));
            }
            let cup = &rules.profiles[usize::from(own.profile)].cup;
            if let (Some(bracket), Some(most)) = (&cup.bracket, cup.divisions) {
                let (inside, below) = own.divisions.split_at(own.divisions.len().min(most.into()));
                let given = |ranked: fn(&ClubContent) -> bool, among: &[DivisionContent]| {
                    let clubs = among.iter().flat_map(|d| &d.given);
                    clubs.filter(|c| ranked(c)).count() as u32
                };
                let teams: u32 = inside.iter().map(|d| d.clubs).sum();
                let teams = teams - given(|c| c.reserve_of.is_some(), inside);
                let (room, invited) = (
                    bracket.clubs().saturating_sub(teams),
                    given(|c| c.cup_rank.is_some(), below),
                );
                if invited > room {
                    let say = format!(
                        "cup_rank : {invited} clubs invités sous la division {most} de {}, il n'y a que {room} places",
                        n.name
                    );
                    problems.push(Problem::new("clubs.csv", say).of(owner));
                }
            }
        }
    }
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
            if let Some(say) = stateless(l.player.nationality) {
                wrong(say);
                continue;
            }
            content.nations[n].divisions[d].given[c]
                .players
                .push(l.player.clone());
        }
    }
    let nations = &mut content.nations;
    fixtures::lay(
        packs,
        rules.as_ref(),
        nations,
        &codes,
        &clubs,
        &mut problems,
    );
    match rules {
        Some(rules) if problems.is_empty() => Ok(Setup { rules, content }),
        _ => Err(problems),
    }
}

/// Whether `club`, of division `at`, may be the reserve team of the one it names; `highest`: where they may play.
fn reserve(
    nation: &NationContent,
    club: &ClubContent,
    at: usize,
    highest: usize,
) -> Result<(), String> {
    let name = club.reserve_of.as_ref().expect("a reserve team");
    let all = || {
        let divisions = nation.divisions.iter().enumerate();
        divisions.flat_map(|(d, division)| division.given.iter().map(move |c| (d, c)))
    };
    let Some((d, parent)) = all().find(|(_, c)| c.name == *name) else {
        return Err(format!("aucun club « {name} » dans {}", nation.name));
    };
    if parent.reserve_of.is_some() {
        return Err(format!("{name} est déjà une équipe réserve"));
    }
    let first = all().find(|(_, c)| c.reserve_of.as_ref() == Some(name));
    if first.is_some_and(|(_, c)| c.name != club.name) {
        return Err(format!("{name} aurait deux équipes réserves"));
    }
    if d > at || d == at && at + 1 < nation.divisions.len() {
        return Err(format!(
            "{} doit jouer dans une division plus basse que {name}",
            club.name
        ));
    }
    if at < highest {
        return Err(format!(
            "{} : une équipe réserve ne joue pas au-dessus de la division {}",
            club.name,
            highest + 1
        ));
    }
    Ok(())
}

/// The places of its profile and of its calendar.
fn rules_of(rules: &RuleSet, n: &NationFile) -> Result<(usize, usize), String> {
    let profiles = rules.profiles.iter().map(|p| p.name.as_str()).collect();
    let calendars = rules.calendars.iter().map(|c| c.name.as_str()).collect();
    Ok((
        place_of("profile", profiles, &n.profile)?,
        place_of("calendar", calendars, &n.calendar)?,
    ))
}

fn place_of(key: &str, all: Vec<&str>, name: &str) -> Result<usize, String> {
    let at = all.iter().position(|a| *a == name);
    at.ok_or_else(|| format!("{key} « {name} » : il faut l'un de {}", all.join(", ")))
}

fn index(i: usize) -> u16 {
    u16::try_from(i).expect("at most 65 536 rules of a kind")
}

fn nation(n: &NationFile, (profile, calendar): (usize, usize)) -> NationContent {
    let division = |d: &crate::DivisionFile| DivisionContent {
        name: d.name.clone(),
        clubs: d.clubs,
        given: Vec::new(),
        fixtures: Vec::new(),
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
        league_cup: n.league_cup.clone(),
        stadium: n.stadium.clone(),
        supercup_stadium: n.supercup_stadium.clone(),
        league_cup_stadium: n.league_cup_stadium.clone(),
        transfers_from: n.transfers_from.as_deref().and_then(date),
        performance_place: n.performance_place,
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
    let first = first_year(rules, calendar);
    check_feasibility(rules, profile, calendar, &sizes, first, FEASIBILITY_SEASONS)
}

/// The year the first season of a nation starts in.
pub(crate) fn first_year(rules: &RuleSet, calendar: usize) -> i32 {
    let start = GenParams::preset(WorldSize::Demo).start;
    let year = start.ymd().0;
    let opening = rules.calendars[calendar].season_start.resolve(year);
    year - i32::from(opening > start)
}
