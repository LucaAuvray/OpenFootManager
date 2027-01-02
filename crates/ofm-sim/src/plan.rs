//! A season's calendar: league fixtures on planned days, the cup and the supercup scheduled,
//! and the feasibility check run when a game is created.

use std::collections::{BTreeMap, BTreeSet};

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{
    Boundary, CalendarModel, CupRules, FullRound, LastResort, NationProfile, PlayoffRound, RuleSet,
    SeasonDates, Side, SupercupFormat, SupercupTiming, assign_days, check_nation,
    check_nation_without, continental_weeks, cup_fill, cup_shape, most_engaged, plan_league,
    round_robin, season_dates,
};
use ofm_world::content::{FixtureContent, NationContent};
use ofm_world::{
    CompetitionKind, EditionId, Fixture, FixtureId, NationId, Outcome, Reason, SeasonId, TeamId,
    World,
};

use crate::knockout::{self, DRAW_LEAD_DAYS, competition};
use crate::league::RETURN_DAYS;
use crate::rest::ensure_rest;
use crate::{Due, Simulation};

/// The continental weeks (`continental_weeks`) that meet a national season from `start` to
/// `end`; none without continental rules.
pub fn national_continental_weeks(rules: &RuleSet, start: Date, end: Date) -> Vec<(Date, Date)> {
    let Some(conf) = &rules.continental else {
        return Vec::new();
    };
    (start.ymd().0 - 1..=end.ymd().0)
        .flat_map(|year| continental_weeks(conf, year))
        .filter(|&(a, b)| b >= start && a <= end)
        .collect()
}

/// The dates division `tier` (0 = top) of a season keeps free of league rounds, in both its stages.
pub(crate) fn specials(world: &World, season: SeasonId, tier: usize) -> Vec<Date> {
    let s = &world.seasons[season.index()];
    let nation = &world.nations[world.season_nation(season).index()];
    let sizes = division_sizes(world, season);
    let own = (usize::from(nation.profile), usize::from(nation.calendar));
    let weeks = division_weeks(&world.rules, own.1, tier, s.start, s.end);
    reserved(&world.rules, own, &weeks, s.start.ymd().0, &sizes, tier)
}

/// The continental weeks a division keeps free: none when it has dates of its own.
fn division_weeks(
    rules: &RuleSet,
    calendar: usize,
    tier: usize,
    start: Date,
    end: Date,
) -> Vec<(Date, Date)> {
    if rules.calendars[calendar].is_lower(tier) {
        return Vec::new();
    }
    national_continental_weeks(rules, start, end)
}

/// Spec §5.5: the rounds of both cups from the division's entry round (only the divisions playing a
/// round lose its weekend), save those in one of its `weeks`, those after the league of a division with dates of its own, and the final of the cup of the leagues, the
/// supercup (and, three days later, the final of a supercup of
/// four), the decider when the division may have one, and the first play-off dates, as many as the
/// longest play-off of the divisions with its dates has legs. The supercup dates follow its format, not its
/// participants (a supercup of four may end up with two): a season reserves exactly what the
/// feasibility check reserved.
fn reserved(
    rules: &RuleSet,
    (profile, calendar): (usize, usize),
    weeks: &[(Date, Date)],
    year: i32,
    sizes: &[u32],
    tier: usize,
) -> Vec<Date> {
    let p = &rules.profiles[profile];
    let model = &rules.calendars[calendar];
    let dates = season_dates(&model.division(tier), year);
    let rounds = |cup: &CupRules, dates: &[Date]| -> Vec<Date> {
        let shape = cup_shape(sizes, cup);
        let Some(&entry) = shape.entry_round.get(tier).filter(|_| cup.takes(tier)) else {
            return Vec::new();
        };
        let rounds = cup.round_dates(shape.rounds, dates);
        let rounds = rounds.expect("enough cup dates: checked when the game is created");
        rounds[usize::from(entry) - 1..].concat()
    };
    let mut days = rounds(&p.cup, &dates.cup);
    if let Some(cup) = &p.league_cup {
        let mut own = rounds(cup, &dates.league_cup);
        own.pop();
        days.extend(own);
    }
    days.retain(|day| !weeks.iter().any(|(a, b)| (a..=b).contains(&day)));
    if model.is_lower(tier) {
        // its league is over before the last rounds, which one of its clubs seldom plays: its play-offs do not wait for them
        days.retain(|day| *day <= dates.league_end);
    }
    let kickoff = match p.supercup.timing {
        SupercupTiming::Opening => dates.supercup_opening,
        SupercupTiming::Midseason => dates.supercup_midseason,
    };
    // on the days of a round of the cup, two clubs at most miss it: they have another date
    if late_round(rules, &dates, &days, kickoff).is_none() {
        days.push(kickoff);
    }
    if p.supercup.format == SupercupFormat::Four {
        days.push(kickoff.add_days(3));
    }
    let deciders = deciders(p, tier);
    days.extend((0..i32::from(deciders)).map(|leg| dates.decider.add_days(RETURN_DAYS * leg)));
    // the play-outs are between the same days: nobody plays both
    let [playoffs, _] = playoff_legs(rules, profile, model, sizes.len(), tier);
    days.extend(dates.playoffs.iter().take(playoffs));
    days
}

/// The day of a cup round its clubs cannot play for the supercup of the same days, when the calendar has another date for
/// them. `days`: those of the cup.
pub(crate) fn late_round(
    rules: &RuleSet,
    dates: &SeasonDates,
    days: &[Date],
    supercup: Date,
) -> Option<Date> {
    let rest = i32::from(rules.defaults.min_rest_days);
    let near = |day: &Date| (day.days() - supercup.days()).abs() < rest;
    dates.late_cup.and(days.iter().copied().find(near))
}

/// The most legs a decider of division `tier` is played over.
fn deciders(profile: &NationProfile, tier: usize) -> u8 {
    let level = profile.level_on_points.filter(|_| tier == 0);
    let level = level.map_or(0, |legs| legs.title.max(legs.relegation));
    level.max(u8::from(profile.last_resort == LastResort::Decider))
}

/// The most legs a play-off of the nation plays, over the boundaries whose lower division has the dates of `tier`, then a
/// play-out, over those whose upper division has them.
fn playoff_legs(
    rules: &RuleSet,
    profile: usize,
    model: &CalendarModel,
    tiers: usize,
    tier: usize,
) -> [usize; 2] {
    let most = |below: usize, of: fn(&Boundary) -> &Vec<PlayoffRound>| {
        (0..tiers.saturating_sub(1))
            .filter(|b| model.dates_of(b + below) == model.dates_of(tier))
            .map(|b| {
                let rounds = of(rules.boundary(profile, b));
                rounds.iter().map(|r| usize::from(r.legs)).sum()
            })
            .max()
            .unwrap_or(0)
    };
    [most(1, |b| &b.playoff), most(0, |b| &b.playout)]
}

/// Rounds of a league of `teams` teams: with an odd count, each team sits out one round a leg.
fn league_rounds(teams: usize, legs: u8) -> usize {
    let per_leg = if teams.is_multiple_of(2) {
        teams - 1
    } else {
        teams
    };
    usize::from(legs) * per_leg
}

/// Writes the league fixtures of the season on their planned days, or on those a content gives in `given`, then
/// schedules the supercup and the cup draws.
pub(crate) fn plan_season(sim: &mut Simulation, season: SeasonId, given: Option<&NationContent>) {
    let w = &sim.world;
    let nation = &w.nations[w.season_nation(season).index()];
    let (profile, calendar) = (usize::from(nation.profile), usize::from(nation.calendar));
    let legs = w.rules.profiles[profile].legs();
    // as a content gives them: in the order of their ids
    let clubs: Vec<Vec<TeamId>> = (divisions(w, season).into_iter())
        .map(|groups| {
            let teams = groups.iter().flat_map(|e| w.teams_in_edition(*e));
            let mut teams: Vec<TeamId> = teams.collect();
            teams.sort_unstable();
            teams
        })
        .collect();
    for (i, edition) in leagues(w, season).into_iter().enumerate() {
        let w = &sim.world;
        let tier = tier_of(w, edition);
        let teams: Vec<TeamId> = w.teams_in_edition(edition).collect();
        let fixtures = given.map_or(&[][..], |g| &g.divisions[tier].fixtures);
        if !fixtures.is_empty() {
            add_given(sim, edition, fixtures, &clubs[tier], legs);
            continue;
        }
        if teams.len() < 2 {
            // No match would ever close it.
            for team in teams {
                sim.world.add_outcome(Outcome {
                    team,
                    edition,
                    position: 1,
                    reason: Reason::Stay,
                });
            }
            continue;
        }
        let dates = w.rules.calendars[calendar].division(tier).stage(false);
        plan_matches(sim, edition, &dates, i as u64);
    }
    let nation = sim.world.season_nation(season);
    let continental = continental_fixtures(&sim.world, nation);
    ensure_rest(sim, &continental);
    if let Some(&supercup) = editions(&sim.world, season, CompetitionKind::Supercup).first() {
        knockout::schedule_supercup(sim, supercup);
    }
    let ranks = (given.iter().flat_map(|g| &g.divisions).zip(&clubs))
        .flat_map(|(d, teams)| d.given.iter().zip(teams))
        .filter_map(|(club, team)| Some((*team, club.cup_rank?)))
        .collect();
    // the numbers are those of a cup of the leagues for the best clubs, or else of the national cup
    let (national, best) = match &sim.world.rules.profiles[profile].league_cup {
        Some(cup) if !cup.best.is_empty() => (BTreeMap::new(), ranks),
        _ => (ranks, BTreeMap::new()),
    };
    knockout::enter_bracket(&mut sim.world, season, &national);
    knockout::enter_pots(&mut sim.world, season, &national);
    knockout::enter_best(&mut sim.world, season, &best);
    for cup in editions(&sim.world, season, CompetitionKind::Cup) {
        knockout::schedule_cup(sim, cup);
    }
}

/// Every match between the teams of a league, or of a pool, on the planned days of `dates`; `draw` tells its draw from those
/// of the other tables of the season. Their rest is up to the caller.
pub(crate) fn plan_matches(
    sim: &mut Simulation,
    edition: EditionId,
    dates: &CalendarModel,
    draw: u64,
) {
    let w = &sim.world;
    let season = w.editions[edition.index()].season;
    let s = &w.seasons[season.index()];
    let nation = &w.nations[w.season_nation(season).index()];
    let legs = w.rules.profiles[usize::from(nation.profile)].legs();
    let tier = tier_of(w, edition);
    let weeks = division_weeks(&w.rules, nation.calendar.into(), tier, s.start, s.end);
    let mut teams: Vec<TeamId> = w.teams_in_edition(edition).collect();
    teams.sort_unstable();
    let slots = plan_league(
        dates,
        &w.rules.defaults,
        s.start.ymd().0,
        league_rounds(teams.len(), legs),
        &specials(w, season, tier),
        &weeks,
    )
    .expect("league dates: feasibility is checked when the game is created");
    let key = (u64::from(season.0) << 8) | draw;
    let mut rng = Rng::substream(w.meta.seed, Stream::Calendar, key);
    let schedule = round_robin(teams.len(), legs, &one_ground(w, &teams), &mut rng);
    let per_leg = schedule.len() / usize::from(legs);
    for (k, (matches, slot)) in schedule.iter().zip(&slots).enumerate() {
        let days = assign_days(slot, matches.len(), k);
        for (&(h, a), date) in matches.iter().zip(days) {
            let (home, away) = (teams[usize::from(h)], teams[usize::from(a)]);
            let f = sim.world.add_fixture(Fixture {
                edition,
                round: u8::try_from(k + 1).expect("a season holds fewer than 256 rounds"),
                leg: u8::try_from(k / per_leg + 1).expect("at most 4 legs"),
                date,
                home,
                away,
                venue: sim.world.home_stadium(home),
                score: None,
                moved_from: None,
            });
            sim.agenda.push(date, Due::Fixture(f));
        }
    }
}

/// The pairs of `teams` that play on one ground: the same name in the same city.
fn one_ground(w: &World, teams: &[TeamId]) -> Vec<(u16, u16)> {
    let ground = |t: TeamId| {
        let stadium = &w.stadiums[w.home_stadium(t).index()];
        (stadium.name, stadium.city)
    };
    let mut alone: Vec<(_, u16)> = Vec::new();
    let mut pairs = Vec::new();
    for (i, team) in (0..).zip(teams) {
        let own = ground(*team);
        match alone.iter().position(|(other, _)| *other == own) {
            Some(at) => pairs.push((alone.swap_remove(at).1, i)),
            None => alone.push((own, i)),
        }
    }
    pairs
}

/// The matches a content gives to an edition, between the `teams` of its division, in the order of its clubs: all of
/// them are there.
fn add_given(
    sim: &mut Simulation,
    edition: EditionId,
    given: &[FixtureContent],
    teams: &[TeamId],
    legs: u8,
) {
    let own: BTreeSet<TeamId> = sim.world.teams_in_edition(edition).collect();
    let per_leg = (league_rounds(own.len(), legs) / usize::from(legs)).max(1);
    let mut given = given.to_vec();
    given.retain(|g| own.contains(&teams[g.home]));
    given.sort_by_key(|g| (g.round, g.date)); // stable
    for g in given {
        let (home, away) = (teams[g.home], teams[g.away]);
        let leg = (usize::from(g.round) - 1) / per_leg + 1;
        let f = sim.world.add_fixture(Fixture {
            edition,
            round: g.round,
            leg: u8::try_from(leg).expect("at most 4 legs"),
            date: g.date,
            home,
            away,
            venue: sim.world.home_stadium(home),
            score: None,
            moved_from: None,
        });
        sim.agenda.push(g.date, Due::Fixture(f));
    }
}

/// Continental matches still to play with a team of `nation`.
fn continental_fixtures(w: &World, nation: NationId) -> Vec<FixtureId> {
    (w.continental_seasons().iter())
        .filter(|s| !w.seasons[s.index()].closed)
        .flat_map(|&s| w.editions_of_season(s))
        .flat_map(|&e| w.fixtures_of(e))
        .copied()
        .filter(|f| {
            let f = &w.fixtures[f.index()];
            f.score.is_none()
                && [f.home, f.away]
                    .iter()
                    .any(|&t| w.nation_of_team(t) == nation)
        })
        .collect()
}

/// Seasons checked when a game is created. A season's dates depend only on the weekday of its
/// first 1 January and on which of its two years are leap years: 21 combinations, all met within
/// 28 consecutive years with no skipped leap year (from 2026: 2026-2053). Division sizes never
/// change, so every later season, after 2100 too, plans like one of these.
pub const FEASIBILITY_SEASONS: u32 = 28;

/// Refuses a nation of `clubs` clubs whose rules cannot hold `seasons` seasons from
/// `first_year`: division zones, cup and play-off dates (the decider and the play-off legs after
/// the league, in order), and the league rounds of each division around the same reserved dates
/// as a planned season (`specials`).
pub fn check_feasibility(
    rules: &RuleSet,
    profile: usize,
    calendar: usize,
    sizes: &[u32],
    first_year: i32,
    seasons: u32,
) -> Result<(), String> {
    let p = &rules.profiles[profile];
    let model = &rules.calendars[calendar];
    check_nation(sizes, rules, profile)?;
    check_entrants(rules, profile, sizes)?;
    for tier in 0..sizes.len() {
        let twice = p.stage_of(tier).is_some();
        if model.division(tier).stages.is_some() != twice {
            let stages = if twice {
                "deux phases"
            } else {
                "une seule phase"
            };
            return Err(format!(
                "division {} : elle se joue en {stages}, et son calendrier dit l'inverse (clé stages)",
                tier + 1
            ));
        }
    }
    let cups: Vec<(&str, &CupRules)> = (std::iter::once(("coupe", &p.cup)))
        .chain((p.league_cup.iter()).map(|cup| ("coupe de la ligue", cup)))
        .collect();
    // the first division of each set of dates
    let groups: Vec<usize> = (0..sizes.len())
        .filter(|&tier| tier == 0 || model.dates_of(tier) != model.dates_of(tier - 1))
        .collect();
    // a play-off has the dates of its lower division: those of the upper one, when it has others, have to be over
    let joined: Vec<usize> = (0..sizes.len().saturating_sub(1))
        .filter(|&b| model.dates_of(b) != model.dates_of(b + 1))
        .filter(|&b| {
            let seats = rules.boundary(profile, b).playoff.iter();
            let mut seats = seats.flat_map(|r| &r.seats);
            seats.any(|s| s.side == Side::Upper)
        })
        .collect();
    for year in first_year..first_year + seasons as i32 {
        let dates = season_dates(model, year);
        let fail = |problem: String| Err(format!("saison {} : {problem}", label(&dates)));
        let next = model.season_start.resolve(year + 1);
        if next <= dates.end {
            return fail(format!(
                "la saison suivante commence le {next}, avant la fin de celle-ci ({})",
                dates.end
            ));
        }
        let weeks = national_continental_weeks(rules, dates.start, dates.end);
        for &(name, cup) in &cups {
            let all = match name {
                "coupe" => &dates.cup,
                _ => &dates.league_cup,
            };
            let rounds = cup_shape(sizes, cup).rounds;
            let Some(used) = cup.round_dates(rounds, all) else {
                return fail(format!(
                    "{rounds} tours de {name} pour {} dates de {name}",
                    all.len()
                ));
            };
            // the clubs engaged in Europe play from their round of entry on
            let late = match name {
                "coupe" => usize::from(rounds),
                _ => usize::from(cup.continental_round.unwrap_or(1)) - 1,
            };
            // the next round of a bracket is known without a draw
            let rest = (cup.bracket.as_ref()).map(|_| i32::from(rules.defaults.min_rest_days));
            if let Err(e) = check_cup_dates(name, &used, dates.start, &weeks, late, rest) {
                return fail(e);
            }
        }
        let kickoff = match p.supercup.timing {
            SupercupTiming::Opening => dates.supercup_opening,
            SupercupTiming::Midseason => dates.supercup_midseason,
        };
        if let (Some(late), Some(round)) = (
            dates.late_cup,
            late_round(rules, &dates, &dates.cup, kickoff),
        ) {
            let rest = i32::from(rules.defaults.min_rest_days);
            let next = dates.cup.iter().find(|day| **day > round);
            let last = next.map_or(dates.end, |next| next.add_days(-DRAW_LEAD_DAYS - 1));
            if !(kickoff.add_days(rest)..=last).contains(&late) {
                return fail(format!(
                    "supercup.late_cup, le {late} : il faut {rest} jours après la supercoupe ({kickoff}) et le tour suivant de la coupe une semaine plus tard"
                ));
            }
        }
        for &tier in &groups {
            let own = season_dates(&model.division(tier), year);
            let legs = playoff_legs(rules, profile, model, sizes.len(), tier);
            if let Err(e) = check_league_dates(&own, legs, deciders(p, tier)) {
                return fail(e);
            }
        }
        for &b in &joined {
            let [upper, lower] = [b, b + 1].map(|d| season_dates(&model.division(d), year));
            let last = match deciders(p, b) {
                0 => upper.league_end,
                legs => upper.decider.add_days(RETURN_DAYS * (i32::from(legs) - 1)),
            };
            if let Some(first) = lower.playoffs.first().filter(|first| **first <= last) {
                return fail(format!(
                    "le barrage entre les divisions {} et {} commence le {first}, avant la fin du championnat de la première ({last})",
                    b + 1,
                    b + 2
                ));
            }
        }
        // a seat for the winner of the cup of a division: known once its league is over
        for b in 0..sizes.len().saturating_sub(1) {
            let mut rounds = rules.boundary(profile, b).playoff.iter();
            let end = season_dates(&model.division(b + 1), year).league_end;
            let last = dates.league_cup.last().filter(|last| **last >= end);
            if let Some(last) = last.filter(|_| rounds.any(|r| r.league_cup_seat.is_some())) {
                return fail(format!(
                    "la coupe de la ligue finit le {last}, après le championnat de la division {} ({end}) : son vainqueur a une place en barrage",
                    b + 2
                ));
            }
        }
        for (tier, &teams) in sizes.iter().enumerate().filter(|&(_, &n)| n >= 2) {
            let weeks = division_weeks(rules, calendar, tier, dates.start, dates.end);
            let days = reserved(rules, (profile, calendar), &weeks, year, sizes, tier);
            let own = model.division(tier);
            // its groups, then the pools of its second stage
            let pools = p.stage_of(tier).into_iter().flat_map(|s| &s.pools);
            let pools = pools.map(|pool| (pool.seats.len(), true));
            for (teams, second) in [((teams / p.groups(tier)) as usize, false)]
                .into_iter()
                .chain(pools)
            {
                let rounds = league_rounds(teams, p.legs());
                let own = own.stage(second);
                if let Err(e) = plan_league(&own, &rules.defaults, year, rounds, &days, &weeks) {
                    return fail(format!("division {}, {e}", tier + 1));
                }
            }
        }
    }
    Ok(())
}

/// Refuses a nation of divisions of `sizes` clubs that cannot do with `reserves` reserve teams among them, wherever they
/// play below the top one; and one whose national cup, without them, does not have its whole number of clubs at its round.
pub fn check_reserves(
    rules: &RuleSet,
    profile: usize,
    sizes: &[u32],
    reserves: u32,
) -> Result<(), String> {
    if reserves == 0 {
        return check_cup_entrants(rules, profile, sizes, 0);
    }
    let p = &rules.profiles[profile];
    for (wrong, say) in [
        (
            sizes.len() <= p.reserves_from(),
            "il lui faut au moins deux divisions, et celles de la clé reserves_from",
        ),
        (
            (p.league_cup.as_ref()).is_some_and(|c| c.division.is_none() && c.best.is_empty()),
            "il ne peut pas avoir de coupe de la ligue, sauf celle d'une seule division ou des meilleurs de chacune (clé best)",
        ),
        (
            p.cup.full.is_none() && p.cup.bracket.is_none(),
            "sa coupe doit dire à quel tour elle est pleine (clé cup.full)",
        ),
    ] {
        if wrong {
            return Err(format!("pays à équipes réserves : {say}"));
        }
    }
    let best = p.league_cup.iter().flat_map(|c| &c.best);
    for (d, (&best, &size)) in best.zip(sizes).enumerate().skip(p.reserves_from()) {
        let left = size.saturating_sub(reserves);
        if left < best.into() {
            return Err(format!(
                "coupe de la ligue : {best} clubs de la division {}, qui peut n'en avoir que {left} sans les équipes réserves",
                d + 1
            ));
        }
    }
    check_bracket(&p.cup, sizes, reserves)?;
    check_cup_entrants(rules, profile, sizes, reserves)?;
    // whoever they stop, the places of each division find other clubs
    check_nation_without(reserves, sizes, rules, profile)
        .map_err(|e| format!("sans les {reserves} équipes réserves : {e}"))
}

/// Whether the divisions of a cup with a bracket, and the next one, have clubs for all its numbers without `reserves` of them;
/// and whether a cup with two pots has a number for each.
fn check_bracket(cup: &CupRules, sizes: &[u32], reserves: u32) -> Result<(), String> {
    let all = |sizes: &[u32]| sizes.iter().sum::<u32>();
    if cup.pots.is_some() && all(sizes) > u8::MAX.into() {
        return Err(format!(
            "coupe à deux chapeaux : {} clubs, 255 au plus",
            all(sizes)
        ));
    }
    let Some(bracket) = &cup.bracket else {
        return Ok(());
    };
    let (own, next): (Vec<_>, Vec<_>) =
        (sizes.iter().enumerate()).partition(|(d, _)| cup.takes(*d));
    let own: u32 = own.into_iter().map(|(_, n)| n).sum();
    let all = own + next.first().map_or(0, |(_, n)| **n);
    let places = bracket.clubs();
    if own > places || all.saturating_sub(reserves) < places {
        return Err(format!(
            "coupe : {places} numéros pour {own} clubs, et {all} avec la division suivante"
        ));
    }
    Ok(())
}

/// Whether the national cup has its whole number of clubs at its round, wherever its `reserves` reserve teams, which do
/// not enter, and the clubs of the supercup play. How many clubs enter at each round follows from it in a straight line:
/// when the extreme cases are sound, so are the others.
fn check_cup_entrants(
    rules: &RuleSet,
    profile: usize,
    sizes: &[u32],
    reserves: u32,
) -> Result<(), String> {
    let p = &rules.profiles[profile];
    let Some(full) = p.cup.full else {
        return Ok(());
    };
    let pair = match p.supercup.format {
        SupercupFormat::Two => 1,
        SupercupFormat::Four => 2,
    };
    let rounds = cup_shape(sizes, &p.cup).entry_round;
    let homes = match reserves {
        0 => 0..1,
        _ => p.reserves_from()..sizes.len(),
    };
    for home in homes {
        for winners in 0..sizes.len() {
            let mut clubs = sizes.to_vec();
            clubs[home] = clubs[home].saturating_sub(reserves);
            let mut entrants = vec![0; usize::from(full.round)];
            if let Some(round) = p.cup.supercup_round {
                // the best two of the league are in the top division, those of the cup anywhere
                for division in [0, winners] {
                    let late = clubs[division].min(pair);
                    clubs[division] -= late;
                    entrants[usize::from(round) - 1] += late;
                }
            }
            for (round, clubs) in rounds.iter().zip(&clubs) {
                entrants[usize::from(*round) - 1] += clubs;
            }
            for (engaged, entrants) in with_engaged(rules, &p.cup, &clubs, &rounds, &entrants) {
                let say = match engaged {
                    0 => "coupe".to_owned(),
                    _ => format!("coupe, {engaged} clubs engagés en coupe continentale"),
                };
                // nobody plays before the round of his division
                let fill = cup_fill(&entrants, full).map_err(|e| format!("{say} : {e}"))?;
                if fill.preliminary > 0 {
                    return Err(format!("{say} : trop de clubs au premier tour"));
                }
            }
        }
    }
    Ok(())
}

/// The `entrants` of each round of a cup, whose divisions of `clubs` enter at `rounds`, for every number of clubs engaged in the
/// continental competitions, from the top division and from another one: those enter at their own round.
fn with_engaged(
    rules: &RuleSet,
    cup: &CupRules,
    clubs: &[u32],
    rounds: &[u8],
    entrants: &[u32],
) -> Vec<(u32, Vec<u32>)> {
    let most = match (&rules.continental, cup.continental_round) {
        (Some(conf), Some(_)) => most_engaged(conf) as u32,
        _ => 0,
    };
    let mut cases = Vec::new();
    for (tier, &round) in rounds.iter().enumerate() {
        for top in 0..=most.min(clubs[0]) {
            for others in 0..=(most - top).min(if tier == 0 { 0 } else { clubs[tier] }) {
                let mut entrants = entrants.to_vec();
                entrants[usize::from(rounds[0]) - 1] -= top;
                entrants[usize::from(round) - 1] -= others;
                let late = usize::from(cup.continental_round.unwrap_or(1)) - 1;
                entrants[late] += top + others;
                cases.push((top + others, entrants));
            }
        }
    }
    cases
}

/// Whether the cups with a whole number of clubs at a round always reach it, however many clubs are engaged in the
/// continental competitions.
fn check_entrants(rules: &RuleSet, profile: usize, sizes: &[u32]) -> Result<(), String> {
    let p = &rules.profiles[profile];
    let entrants = |cup: &CupRules, full: FullRound| {
        let mut entrants = vec![0; usize::from(full.round)];
        let divisions = (0..).zip(cup_shape(sizes, cup).entry_round).zip(sizes);
        for ((_, round), clubs) in divisions.filter(|((tier, _), _)| cup.takes(*tier)) {
            entrants[usize::from(round) - 1] += clubs;
        }
        entrants
    };
    check_bracket(&p.cup, sizes, 0)?;
    let Some((cup, full)) = (p.league_cup.as_ref()).and_then(|cup| Some((cup, cup.full?))) else {
        return Ok(());
    };
    let rounds = cup_shape(sizes, cup).entry_round;
    for (engaged, entrants) in with_engaged(rules, cup, sizes, &rounds, &entrants(cup, full)) {
        cup_fill(&entrants, full).map_err(|e| {
            format!("coupe de la ligue, {engaged} clubs engagés en coupe continentale : {e}")
        })?;
    }
    Ok(())
}

/// A round is drawn once the one before is played: `rounds` has the days of each, one per leg. From `late` on, a match
/// of one of the continental `weeks` may be put back. In a bracket, the next round only waits for its `rest`.
fn check_cup_dates(
    name: &str,
    rounds: &[Vec<Date>],
    start: Date,
    weeks: &[(Date, Date)],
    late: usize,
    rest: Option<i32>,
) -> Result<(), String> {
    for (i, pair) in rounds.windows(2).enumerate() {
        let (last, next) = (pair[0][pair[0].len() - 1], pair[1][0]);
        let days = next.days() - last.days();
        let moved = i >= late && weeks.iter().any(|(a, b)| (a..=b).contains(&&last));
        // `rest::LATE_SHIFTS`
        let least = rest.unwrap_or(DRAW_LEAD_DAYS + 1) + if moved { 7 } else { 0 };
        if days < least {
            let why = match rest {
                Some(_) => "repos".to_owned(),
                None => format!("tirage {DRAW_LEAD_DAYS} jours avant"),
            };
            return Err(format!(
                "tours de {name} du {last} et du {next} : {days} jour(s) d'écart, il en faut au moins {least} ({why})"
            ));
        }
    }
    if let Some(legs) = rounds.iter().find(|r| r.len() > 1 && r[1] <= r[0]) {
        return Err(format!(
            "matchs aller et retour de {name} : le retour, le {}, ne suit pas l'aller",
            legs[1]
        ));
    }
    let draw = rounds.first().map(|r| r[0].add_days(-DRAW_LEAD_DAYS));
    match draw {
        Some(draw) if draw < start => Err(format!(
            "tirage du premier tour de {name} le {draw}, avant le début de la saison ({start})"
        )),
        _ => Ok(()),
    }
}

/// A fixture outside its season, or a season closed after the next one opened, makes a world that `World::validate`
/// refuses. Each match that follows the league is created once the one before is over.
fn check_league_dates(
    dates: &SeasonDates,
    [playoffs, playouts]: [usize; 2],
    deciders: u8,
) -> Result<(), String> {
    if dates.league_start < dates.start {
        return Err(format!(
            "le championnat commence le {}, avant le début de la saison ({})",
            dates.league_start, dates.start
        ));
    }
    if dates.league_end > dates.end {
        return Err(format!(
            "le championnat finit le {}, après la fin de la saison ({})",
            dates.league_end, dates.end
        ));
    }
    for (name, legs, dates) in [
        ("barrage", playoffs, &dates.playoffs),
        ("barrage de maintien", playouts, &dates.playouts),
    ] {
        if legs > dates.len() {
            return Err(format!(
                "{legs} manches de {name} pour {} dates de {name}",
                dates.len()
            ));
        }
    }
    // the decider, then the play-off legs
    let mut chain = vec![("la fin du championnat".to_owned(), dates.league_end)];
    if deciders > 0 {
        chain.push(("le match d'appui".to_owned(), dates.decider));
    }
    if deciders > 1 {
        let back = dates.decider.add_days(RETURN_DAYS);
        chain.push(("le match d'appui retour".to_owned(), back));
    }
    for (name, legs) in [
        ("barrage", &dates.playoffs[..playoffs]),
        ("barrage de maintien", &dates.playouts[..playouts]),
    ] {
        let legs = (1..).zip(legs);
        let legs = legs.map(|(i, &d)| (format!("la manche de {name} {i}"), d));
        let chain: Vec<_> = chain.iter().cloned().chain(legs).collect();
        if let Some(w) = chain.windows(2).find(|w| w[1].1 <= w[0].1) {
            return Err(format!(
                "{} le {} ne suit pas {} le {}",
                w[1].0, w[1].1, w[0].0, w[0].1
            ));
        }
        if let Some((name, day)) = chain.last().filter(|last| last.1 > dates.end) {
            let end = dates.end;
            return Err(format!(
                "{name} le {day}, après la fin de la saison ({end})"
            ));
        }
    }
    Ok(())
}

/// "2026-27" for a season over two years, "2026" for a calendar year.
fn label(dates: &SeasonDates) -> String {
    let (first, last) = (dates.start.ymd().0, dates.end.ymd().0);
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{:02}", last.rem_euclid(100))
    }
}

/// Editions of `kind` in the season, in edition order.
pub(crate) fn editions(world: &World, season: SeasonId, kind: CompetitionKind) -> Vec<EditionId> {
    let kind_of =
        |e: &EditionId| world.competitions[world.editions[e.index()].competition.index()].kind;
    world
        .editions_of_season(season)
        .iter()
        .copied()
        .filter(|e| kind_of(e) == kind)
        .collect()
}

/// League editions of the season, top division first: a division in groups has one for each, in order.
pub(crate) fn leagues(world: &World, season: SeasonId) -> Vec<EditionId> {
    let mut leagues = editions(world, season, CompetitionKind::League);
    leagues.sort_by_key(|e| world.competitions[world.editions[e.index()].competition.index()].tier);
    leagues
}

/// The division of a league, 0 for the top one.
pub(crate) fn tier_of(world: &World, league: EditionId) -> usize {
    usize::from(competition(world, league).tier) - 1
}

/// The leagues of each division of the season, top division first.
pub(crate) fn divisions(world: &World, season: SeasonId) -> Vec<Vec<EditionId>> {
    let mut divisions: Vec<Vec<EditionId>> = Vec::new();
    for league in leagues(world, season) {
        let tier = tier_of(world, league);
        divisions.resize(divisions.len().max(tier + 1), Vec::new());
        divisions[tier].push(league);
    }
    divisions
}

/// Clubs of each division of the season, top division first.
pub(crate) fn division_sizes(world: &World, season: SeasonId) -> Vec<u32> {
    let clubs = |groups: Vec<EditionId>| {
        let sizes = groups.iter().map(|e| world.entries_of(*e).len() as u32);
        sizes.sum()
    };
    divisions(world, season).into_iter().map(clubs).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use ofm_core::Weekday;
    use ofm_rules::{DateRule, Interval, blocked_ranges, pyramid_sizes};
    use ofm_world::{GenParams, NationId, WorldSize, generate};

    use super::*;

    /// Of a nation of so many clubs, spread as its profile says.
    fn feasible(
        rules: &RuleSet,
        profile: usize,
        calendar: usize,
        clubs: u32,
        first_year: i32,
        seasons: u32,
    ) -> Result<(), String> {
        let sizes = pyramid_sizes(clubs, &rules.profiles[profile].pyramid);
        check_feasibility(rules, profile, calendar, &sizes, first_year, seasons)
    }
    use crate::test_support::{edition_of_kind, rules};
    use crate::{NewGameError, new_game};

    #[test]
    fn league_fixtures_cover_every_pair_on_planned_days() {
        let sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let w = sim.world();
        let season = w.season_at(NationId(0), w.meta.today).unwrap();
        for e in w.editions_of_season(season).iter().copied().filter(|e| {
            w.competitions[w.editions[e.index()].competition.index()].kind
                == CompetitionKind::League
        }) {
            let n = w.entries_of(e).len();
            assert_eq!(w.fixtures_of(e).len(), n * (n - 1)); // deux manches
            let pairs: BTreeSet<(TeamId, TeamId)> = w
                .fixtures_of(e)
                .iter()
                .map(|f| (w.fixtures[f.index()].home, w.fixtures[f.index()].away))
                .collect();
            assert_eq!(pairs.len(), n * (n - 1)); // each pair once at home, once away
        }
    }

    /// Every team rests at least three days between two matches; no match in a blocked period.
    fn assert_rested_and_unblocked(w: &World) {
        let mut by_team: BTreeMap<TeamId, Vec<Date>> = BTreeMap::new();
        for f in &w.fixtures {
            by_team.entry(f.home).or_default().push(f.date);
            by_team.entry(f.away).or_default().push(f.date);
        }
        for dates in by_team.values_mut() {
            dates.sort_unstable();
            assert!(
                dates.windows(2).all(|p| p[1].days() - p[0].days() >= 3),
                "{dates:?}"
            );
        }
        for f in &w.fixtures {
            let season = w.editions[f.edition.index()].season;
            if w.seasons[season.index()].nation.is_none() {
                continue; // on the dates of the confederation
            }
            let nation = &w.nations[w.season_nation(season).index()];
            let blocked = blocked_ranges(
                &w.rules.calendars[nation.calendar as usize],
                &w.rules.defaults,
                w.seasons[season.index()].start.ymd().0,
            );
            assert!(
                !blocked.iter().any(|&(a, b)| a <= f.date && f.date <= b),
                "{:?}",
                f.date
            );
        }
    }

    #[test]
    fn first_season_respects_rest_blocks_and_specials() {
        let sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
        assert_rested_and_unblocked(sim.world());
    }

    #[test]
    fn a_played_season_keeps_every_team_rested() {
        let mut r = rules();
        for p in &mut r.profiles {
            // level on points is level on everything: deciders come up on decisive lines
            p.tie_breakers.clear();
            p.last_resort = LastResort::Decider;
        }
        let mut sim = new_game(&GenParams::preset(WorldSize::Standard), r, 42).unwrap();
        sim.advance_until(Date::from_ymd(2027, 6, 1).unwrap());
        let w = sim.world();
        // cups drawn round by round, a supercup of four with its final, play-offs and
        // deciders are covered
        let kind = |f: &ofm_world::Fixture| {
            w.competitions[w.editions[f.edition.index()].competition.index()].kind
        };
        assert!(w.fixtures.iter().any(|f| kind(f) == CompetitionKind::Cup));
        assert!(
            w.fixtures
                .iter()
                .any(|f| kind(f) == CompetitionKind::Supercup && f.round == 2)
        );
        for k in [CompetitionKind::Playoff, CompetitionKind::Decider] {
            assert!(w.fixtures.iter().any(|f| kind(f) == k), "{k:?}");
        }
        assert_rested_and_unblocked(w);
    }

    #[test]
    fn new_game_starts_on_july_first_with_calendar_year_nations_already_playing() {
        let params = GenParams::preset(WorldSize::Standard);
        let sim = new_game(&params, rules(), 42).unwrap();
        let w = sim.world();
        assert_eq!(w.meta.today, params.start);
        for (n, nation) in w.nations.iter().enumerate() {
            let calendar_year = w.rules.calendars[nation.calendar as usize].name == "calendar-year";
            let season = w.season_at(NationId::from_index(n), params.start).unwrap();
            let played = w
                .editions_of_season(season)
                .iter()
                .flat_map(|e| w.fixtures_of(*e))
                .filter(|f| w.fixtures[f.index()].score.is_some())
                .count();
            assert_eq!(played > 0, calendar_year, "nation {n}");
        }
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn specials_follow_the_division_entry_and_the_profile() {
        let mut r = rules();
        for p in &mut r.profiles {
            p.last_resort = LastResort::Decider;
            p.supercup.format = SupercupFormat::Two;
        }
        let mut w = generate(&GenParams::preset(WorldSize::Demo), &r, 7);
        // A supercup of four drawn with two clubs keeps its final's date: the format decides,
        // as in the feasibility check.
        for p in &mut w.rules.profiles {
            p.supercup.format = SupercupFormat::Four;
        }
        let season = *w.seasons_of(NationId(0)).last().unwrap();
        let sc = edition_of_kind(&w, season, CompetitionKind::Supercup);
        assert_eq!(w.entries_of(sc).len(), 2);
        let cup = knockout::cup_round_dates(&w, edition_of_kind(&w, season, CompetitionKind::Cup));
        let nation = &w.nations[0];
        let model = &w.rules.calendars[nation.calendar as usize];
        let dates = season_dates(model, w.seasons[season.index()].start.ymd().0);
        let profile = nation.profile as usize;
        let supercup = match w.rules.profiles[profile].supercup.timing {
            SupercupTiming::Opening => dates.supercup_opening,
            SupercupTiming::Midseason => dates.supercup_midseason,
        };
        let legs: usize = (w.rules.boundary(profile, 0).playoff.iter())
            .map(|round| usize::from(round.legs))
            .sum();
        // Demo: 12 + 12 clubs, the elite enters the cup one played round after division 2
        let (elite, lower) = (specials(&w, season, 0), specials(&w, season, 1));
        assert!(lower.contains(&cup[0]) && !elite.contains(&cup[0]));
        for s in [&elite, &lower] {
            let expected = [
                cup[cup.len() - 1],
                supercup,
                supercup.add_days(3),
                dates.decider,
            ];
            assert!(expected.iter().all(|d| s.contains(d)), "{s:?}");
            assert!(dates.playoffs[..legs].iter().all(|d| s.contains(d)));
            if let Some(next) = dates.playoffs.get(legs) {
                assert!(!s.contains(next), "only the first {legs} play-off dates");
            }
        }
    }

    #[test]
    fn shipped_data_is_feasible_over_a_full_calendar_cycle() {
        let r = rules();
        for p in 0..r.profiles.len() {
            for c in 0..r.calendars.len() {
                for clubs in [24, 62, 63, 150] {
                    assert_eq!(
                        feasible(&r, p, c, clubs, 2026, FEASIBILITY_SEASONS),
                        Ok(()),
                        "{} / {} / {clubs}",
                        r.profiles[p].name,
                        r.calendars[c].name
                    );
                }
            }
        }
    }

    #[test]
    fn infeasible_calendar_is_reported_at_creation() {
        let mut r = rules();
        for c in &mut r.calendars {
            c.league_end = c.league_start;
        }
        let w = generate(&GenParams::preset(WorldSize::Demo), &r, 7);
        let e = new_game(&GenParams::preset(WorldSize::Demo), r, 7)
            .err()
            .unwrap();
        assert!(matches!(e, NewGameError::Nation { .. }), "{e}");
        // the rule files, the nation, the faulty season and division are named
        let n = &w.nations[0];
        let named = format!(
            "nations/{}.toml et calendars/{}.toml, nation {} : saison 2026",
            w.rules.profiles[usize::from(n.profile)].name,
            w.rules.calendars[usize::from(n.calendar)].name,
            w.names.get(n.name)
        );
        assert!(e.to_string().starts_with(&named), "{e}");
        assert!(e.to_string().contains("division 1, il manque"), "{e}");
        let mut close = rules();
        for c in &mut close.calendars {
            let last = c.cup_dates.len() - 1;
            c.cup_dates[last - 1] = c.cup_dates[last]; // the semi-final on the day of the final
        }
        let e = feasible(&close, 0, 0, 24, 2026, 1).unwrap_err();
        assert!(e.contains("il en faut au moins 8"), "{e}");
    }

    #[test]
    fn decider_and_playoffs_must_follow_the_league() {
        let r = rules();
        let cal = (r.calendars.iter())
            .position(|c| c.name == "autumn-spring-break")
            .unwrap();
        let profile = |name| r.profiles.iter().position(|p| p.name == name).unwrap();
        let early = DateRule {
            year: 1,
            month: 4,
            day: 20,
            ..DateRule::default()
        };
        let mut decider = r.clone();
        decider.calendars[cal].decider_date = early;
        let e = feasible(&decider, profile("broad"), cal, 63, 2026, 1).unwrap_err();
        assert!(
            e.contains("saison 2026-27 : le match d'appui le 2027-04-20"),
            "{e}"
        );
        // without a decider as last resort, its date does not matter
        assert_eq!(
            feasible(&decider, profile("compact"), cal, 63, 2026, 1),
            Ok(())
        );
        let mut playoff = r.clone();
        playoff.calendars[cal].playoff_dates[0] = early;
        let e = feasible(&playoff, profile("compact"), cal, 63, 2026, 1).unwrap_err();
        assert!(
            e.contains("saison 2026-27 : la manche de barrage 1 le 2027-04-20"),
            "{e}"
        );
    }

    #[test]
    fn league_and_seasons_must_fit_their_season() {
        let r = rules();
        let cal = (r.calendars.iter())
            .position(|c| c.name == "autumn-spring-break")
            .unwrap();
        let compact = r.profiles.iter().position(|p| p.name == "compact").unwrap();
        let rule = |year, month, day| DateRule {
            year,
            month,
            day,
            ..DateRule::default()
        };
        // One division of 15 clubs: no play-off nor decider orders the league end.
        let check = |r: &RuleSet| feasible(r, compact, cal, 15, 2026, 1).unwrap_err();
        let mut late = r.clone();
        late.calendars[cal].league_end = rule(1, 7, 10);
        let e = check(&late);
        assert!(
            e.contains("saison 2026-27 : le championnat finit le 2027-07-10, après la fin de la saison (2027-06-30)"),
            "{e}"
        );
        let mut early = r.clone();
        early.calendars[cal].league_start = rule(0, 6, 20);
        let e = check(&early);
        assert!(
            e.contains("saison 2026-27 : le championnat commence le 2026-06-20, avant le début de la saison (2026-07-01)"),
            "{e}"
        );
        let mut overlap = r.clone();
        overlap.calendars[cal].season_end = rule(1, 7, 15);
        let e = check(&overlap);
        assert!(
            e.contains("saison 2026-27 : la saison suivante commence le 2027-07-01, avant la fin de celle-ci (2027-07-15)"),
            "{e}"
        );
    }

    #[test]
    fn a_supercup_of_four_is_checked_whatever_the_elite_size() {
        let mut r = rules();
        let quartet = r.profiles.iter().position(|p| p.name == "quartet").unwrap();
        let calendar = (r.calendars.iter())
            .position(|c| c.name == "autumn-spring-break")
            .unwrap();
        // An elite of 3: the cup finalists can come from division 2, so four clubs can qualify.
        r.profiles[quartet].pyramid.top = 3;
        assert_eq!(pyramid_sizes(20, &r.profiles[quartet].pyramid), [3, 17]);
        assert_eq!(feasible(&r, quartet, calendar, 20, 2026, 1), Ok(()));
        // The final of four, three days after the midseason semi-finals (Wed 2027-01-06).
        r.calendars[calendar].breaks.push(Interval {
            start: DateRule {
                year: 1,
                month: 1,
                day: 9,
                weekday: Some(Weekday::Sat),
                ..DateRule::default()
            },
            days: 1,
        });
        let e = feasible(&r, quartet, calendar, 20, 2026, 1).unwrap_err();
        assert!(e.contains("2027-01-09 dans une période bloquée"), "{e}");
    }
}
