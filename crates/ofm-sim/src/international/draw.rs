//! Who meets whom, when and where: groups, play-offs, brackets.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ofm_core::{Date, Rng, Stream};
use ofm_rules::{NationsFormat, Played, Ranking, Row, Stage, rank_from, round_robin};
use ofm_world::{EditionId, Entry, NationId, Outcome, Reason, StadiumId, TeamId, World};

use super::{ranking::world_ranking, rules_of, start_of, team_of};
use crate::Simulation;
use crate::continental::{legs_of, losers, matches_of, shuffle};
use crate::knockout::{create_match, tie_winner};

/// Stadiums a final tournament is played in, at most.
const GROUNDS: usize = 8;

fn rng(w: &World, edition: EditionId, stage: Stage) -> Rng {
    let key = (u64::from(edition.0) << 8) | u64::from(stage.round());
    Rng::substream(w.meta.seed, Stream::Draw, key)
}

/// The teams of all the nations, the best ranked first.
fn by_rank(w: &World, on: Date) -> Vec<TeamId> {
    let nations = world_ranking(w, on).into_iter();
    nations.map(|(n, _)| team_of(w, n)).collect()
}

/// `teams`, the best first, in `count` groups: one of each pot in each group.
fn spread(teams: &[TeamId], count: usize, rng: &mut Rng) -> Vec<Vec<TeamId>> {
    let mut groups = vec![Vec::new(); count];
    for pot in teams.chunks(count) {
        let mut order: Vec<usize> = (0..count).collect();
        shuffle(&mut order, rng);
        for (&team, g) in pot.iter().zip(order) {
            groups[g].push(team);
        }
    }
    groups
}

fn enter(w: &mut World, edition: EditionId, team: TeamId, stage: Stage, seed: usize) {
    w.add_entry(Entry {
        team,
        edition,
        round: stage.round(),
        seed: seed as u16,
        cards: 0,
    });
}

/// Creates the matches of groups: home and away, or once each in the country of `host`, who always plays at
/// home. A group keeps its day from one matchday to the next, so that its teams have as much rest.
fn play_groups(
    sim: &mut Simulation,
    edition: EditionId,
    stage: Stage,
    groups: &[Vec<TeamId>],
    host: Option<TeamId>,
) {
    let w = &sim.world;
    let (c, year) = (rules_of(w, edition).expect("rules"), start_of(w, edition));
    let grounds = grounds(w, host, GROUNDS);
    let key = (1 << 41) | u64::from(edition.0) << 8 | u64::from(stage.round());
    let mut rng = Rng::substream(w.meta.seed, Stream::Calendar, key);
    let legs = if host.is_some() { 1 } else { 2 };
    let mut matches = Vec::new();
    for (g, teams) in groups.iter().enumerate() {
        let rounds = round_robin(teams.len(), legs, &[], &mut rng);
        for (day, pairs) in rounds.into_iter().enumerate() {
            let days = c.days(stage, day, year);
            for (a, b) in pairs {
                let (a, b) = (teams[usize::from(a)], teams[usize::from(b)]);
                let pair = if Some(b) == host { (b, a) } else { (a, b) };
                let venue = match grounds.len() {
                    0 => w.home_stadium(pair.0),
                    n => grounds[matches.len() % n],
                };
                let round = (stage.round(), day as u8 + 1);
                matches.push((round, days[g % days.len()], pair, venue));
            }
        }
    }
    for (round, day, pair, venue) in matches {
        create_match(sim, edition, round, day, pair, venue);
    }
}

/// The biggest stadiums of the country of a host, at most `count`; none without a host.
fn grounds(w: &World, host: Option<TeamId>, count: usize) -> Vec<StadiumId> {
    let mut all = host.map_or_else(Vec::new, |h| w.stadiums_in(w.nation_of_team(h)));
    all.truncate(count.max(1));
    all
}

/// Creates the matches of a knockout round, all in the country of `host` if there is one. Of a pair, the first
/// team has the last leg at home.
fn play_ties(
    sim: &mut Simulation,
    edition: EditionId,
    stage: Stage,
    pairs: &[(TeamId, TeamId)],
    host: Option<TeamId>,
) {
    let w = &sim.world;
    let (c, year) = (rules_of(w, edition).expect("rules"), start_of(w, edition));
    let grounds = grounds(w, host, pairs.len());
    let legs = c.stage(stage).expect("a round of this format").legs.len();
    let mut matches = Vec::new();
    for leg in 0..legs {
        let days = c.days(stage, leg, year);
        for (i, &(a, b)) in pairs.iter().enumerate() {
            let turned = leg + 1 < legs || Some(b) == host;
            let pair = if turned { (b, a) } else { (a, b) };
            let venue = match grounds.len() {
                0 => w.home_stadium(pair.0),
                n => grounds[i % n],
            };
            let round = (stage.round(), leg as u8 + 1);
            matches.push((round, days[i % days.len()], pair, venue));
        }
    }
    for (round, day, pair, venue) in matches {
        create_match(sim, edition, round, day, pair, venue);
    }
}

/// The groups of a round, in the order they were drawn; one of a single team when it is alone in its division.
pub fn nations_groups(w: &World, edition: EditionId, stage: Stage) -> Vec<Vec<TeamId>> {
    let mut groups: Vec<Vec<TeamId>> = Vec::new();
    for f in matches_of(w, edition, stage) {
        let mut group = vec![f.home, f.away];
        groups.retain(|g| {
            let other = !g.contains(&f.home) && !g.contains(&f.away);
            if !other {
                group.extend(g);
            }
            other
        });
        group.sort_unstable();
        group.dedup();
        groups.push(group);
    }
    for e in w.entries_of(edition).iter().map(|e| &w.entries[e.index()]) {
        if e.round == stage.round() && !groups.iter().any(|g| g.contains(&e.team)) {
            groups.push(vec![e.team]);
        }
    }
    groups
}

/// The table of a group.
pub fn nations_table(w: &World, edition: EditionId, stage: Stage, group: &[TeamId]) -> Ranking {
    let entries = w.entries_of(edition).iter().map(|e| &w.entries[e.index()]);
    let rows = (entries.filter(|e| group.contains(&e.team)))
        .map(|e| Row {
            team: e.team.0,
            cards: e.cards,
            ..Row::default()
        })
        .collect();
    let played: Vec<Played> = matches_of(w, edition, stage)
        .filter(|f| group.contains(&f.home))
        .filter_map(|f| {
            let score = f.score.as_ref()?;
            Some(Played {
                home: f.home.0,
                away: f.away.0,
                home_goals: score.home,
                away_goals: score.away,
            })
        })
        .collect();
    let start = w.seasons[w.editions[edition.index()].season.index()].start;
    let coefficients: Vec<(u32, u32)> = (world_ranking(w, start).into_iter())
        .map(|(n, points)| (team_of(w, n).0, points.max(0) as u32))
        .collect();
    rank_from(
        rows,
        &played,
        w.rules.defaults.points,
        &rules_of(w, edition).expect("rules").tie_breakers,
        &[],
        &coefficients,
        &mut Rng::substream(w.meta.seed, Stream::Lots, u64::from(edition.0)),
    )
}

/// A team in the final table of its group.
struct Placed {
    team: TeamId,
    /// From 0.
    place: usize,
    last: bool,
}

/// The teams of some groups, the winners first, then the runners-up...; at the same place, by what they did in a match,
/// since groups differ in size.
fn placed(w: &World, edition: EditionId, stage: Stage, groups: &[Vec<TeamId>]) -> Vec<Placed> {
    let mut all = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        let rows = nations_table(w, edition, stage, group).rows;
        let size = rows.len();
        for (place, r) in rows.into_iter().enumerate() {
            let mean = |n: i32| Reverse(n * 1_000 / i32::from(r.played.max(1)));
            let gap = i32::from(r.goals_for) - i32::from(r.goals_against);
            let worth = (mean(r.points.into()), mean(gap), mean(r.goals_for.into()));
            let team = TeamId(r.team);
            let last = place + 1 == size;
            all.push(((place, worth, g), Placed { team, place, last }));
        }
    }
    all.sort_by_key(|(key, _)| *key);
    all.into_iter().map(|(_, p)| p).collect()
}

/// The winners of a round, in the order of its ties.
fn winners(w: &World, edition: EditionId, stage: Stage) -> Vec<TeamId> {
    let ties = legs_of(w, edition, stage);
    ties.iter().map(|legs| tie_winner(w, legs)).collect()
}

/// The groups of each division, the first one first.
pub fn nations_divisions(w: &World, edition: EditionId) -> Vec<Vec<Vec<TeamId>>> {
    let mut divisions: BTreeMap<u16, Vec<Vec<TeamId>>> = BTreeMap::new();
    let seeds: BTreeMap<TeamId, u16> = (w.entries_of(edition).iter())
        .map(|e| &w.entries[e.index()])
        .map(|e| (e.team, e.seed))
        .collect();
    for group in nations_groups(w, edition, Stage::League) {
        divisions.entry(seeds[&group[0]]).or_default().push(group);
    }
    divisions.into_values().collect()
}

/// Opens an edition: the entries and the matches of its first groups.
pub(super) fn first_round(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    let rules = w.rules.international.as_ref().expect("rules");
    let format = rules_of(w, edition).expect("rules").format;
    let teams = by_rank(w, w.meta.today);
    let size = usize::from(rules.group);
    if format == NationsFormat::Divisions {
        let full = rules.division(teams.len());
        let mut rng = rng(w, edition, Stage::League);
        let divisions = divisions(w, edition, &teams, full);
        let mut groups = Vec::new();
        for teams in &divisions {
            groups.extend(spread(teams, teams.len().div_ceil(size), &mut rng));
        }
        for (d, teams) in divisions.iter().enumerate() {
            for &team in teams {
                enter(&mut sim.world, edition, team, Stage::League, d + 1);
            }
        }
        play_groups(sim, edition, Stage::League, &groups, None);
        return;
    }
    let mut rng = rng(w, edition, Stage::Q1);
    let host = draw_host(w, &teams, &mut rng);
    let others: Vec<TeamId> = teams.iter().copied().filter(|t| *t != host).collect();
    let groups = spread(&others, others.len().div_ceil(size), &mut rng);
    for (i, &team) in teams.iter().enumerate() {
        let stage = if team == host {
            Stage::League
        } else {
            Stage::Q1
        };
        enter(&mut sim.world, edition, team, stage, i + 1);
    }
    play_groups(sim, edition, Stage::Q1, &groups, None);
}

/// The divisions of a new edition, each in the order of `teams`: those of the last one after its promotions and
/// relegations, or the order itself the first time.
fn divisions(w: &World, edition: EditionId, teams: &[TeamId], full: usize) -> Vec<Vec<TeamId>> {
    let held = w.editions_of_competition(w.editions[edition.index()].competition);
    let last = held.iter().rev().find(|e| **e < edition);
    let level: BTreeMap<TeamId, usize> = (last.into_iter())
        .flat_map(|e| w.outcomes_of(*e))
        .map(|o| &w.outcomes[o.index()])
        .map(|o| {
            let entries = w.entries_of(o.edition).iter();
            let mut own = entries.map(|e| &w.entries[e.index()]);
            let seed = own.find(|e| e.team == o.team).map_or(1, |e| e.seed.into());
            let now = match o.reason {
                Reason::Promoted { .. } => seed - 1,
                Reason::Relegated { .. } => seed + 1,
                _ => seed,
            };
            (o.team, now)
        })
        .collect();
    let mut order = teams.to_vec();
    order.sort_by_key(|t| level.get(t).copied().unwrap_or(usize::MAX)); // stable
    order.chunks(full).map(<[TeamId]>::to_vec).collect()
}

/// A nation among the best half that has not held a tournament yet, or the longest ago.
fn draw_host(w: &World, teams: &[TeamId], rng: &mut Rng) -> TeamId {
    let able = &teams[..teams.len().div_ceil(2)];
    let held = |team: TeamId| {
        (w.entries_of_team(team).iter())
            .map(|e| &w.entries[e.index()])
            .filter(|e| e.round == Stage::League.round())
            .filter(|e| {
                rules_of(w, e.edition).is_some_and(|c| c.format == NationsFormat::Qualified)
            })
            .map(|e| e.edition)
            .max()
    };
    let oldest = able.iter().map(|t| held(*t)).min().expect("nations");
    let free: Vec<TeamId> = (able.iter().copied())
        .filter(|t| held(*t) == oldest)
        .collect();
    free[rng.below(free.len() as u32) as usize]
}

/// The team that holds the final tournament of an edition.
pub fn nations_host(w: &World, edition: EditionId) -> Option<TeamId> {
    let c = rules_of(w, edition)?;
    let ground = |stage| {
        let f = matches_of(w, edition, stage).next()?;
        w.national_team(w.nation_of_stadium(f.venue))
    };
    match c.format {
        NationsFormat::Divisions => ground(Stage::Semi),
        NationsFormat::Qualified => (w.entries_of(edition).iter())
            .map(|e| &w.entries[e.index()])
            .find(|e| e.round == Stage::League.round())
            .map(|e| e.team),
    }
}

/// Teams through the qualifying groups without a play-off, and those that play one, the best first.
fn qualifying(w: &World, edition: EditionId) -> (Vec<TeamId>, Vec<TeamId>) {
    let rules = w.rules.international.as_ref().expect("rules");
    let places = rules.places(w.entries_of(edition).len()) - 1;
    let groups = nations_groups(w, edition, Stage::Q1);
    let direct = groups.len().min(places);
    let mut order = (placed(w, edition, Stage::Q1, &groups).into_iter()).map(|p| p.team);
    let through = order.by_ref().take(direct).collect();
    (through, order.take(2 * (places - direct)).collect())
}

/// The round after the one just over. Every match of `stage` is played.
pub(super) fn after(sim: &mut Simulation, edition: EditionId, stage: Stage) {
    let w = &sim.world;
    let qualified = rules_of(w, edition).expect("rules").format == NationsFormat::Qualified;
    match stage {
        Stage::Q1 => {
            let (_, playing) = qualifying(w, edition);
            if playing.is_empty() {
                return finals(sim, edition);
            }
            let (seeded, others) = playing.split_at(playing.len() / 2);
            let mut others = others.to_vec();
            shuffle(&mut others, &mut rng(w, edition, Stage::Playoff));
            let pairs: Vec<_> = seeded.iter().copied().zip(others).collect();
            play_ties(sim, edition, Stage::Playoff, &pairs, None);
        }
        Stage::Playoff => finals(sim, edition),
        Stage::League => {
            let groups = if qualified {
                nations_groups(w, edition, stage)
            } else {
                nations_divisions(w, edition).swap_remove(0)
            };
            let tops: Vec<[TeamId; 2]> = (groups.iter())
                .map(|g| {
                    let rows = nations_table(w, edition, stage, g).rows;
                    [0, 1].map(|i| TeamId(rows[i].team))
                })
                .collect();
            // the two of a group can only meet again in the final
            let cross = |g: usize| (tops[g][0], tops[g ^ 1][1]);
            let halves = (0..groups.len())
                .step_by(2)
                .chain((1..groups.len()).step_by(2));
            let pairs: Vec<_> = halves.map(cross).collect();
            match pairs.len() {
                2 => semis(sim, edition, &pairs),
                _ => {
                    let host = nations_host(w, edition).filter(|_| qualified);
                    play_ties(sim, edition, Stage::Quarter, &pairs, host);
                }
            }
        }
        Stage::Quarter => {
            let pairs = neighbours(&winners(w, edition, stage));
            semis(sim, edition, &pairs);
        }
        Stage::Semi => {
            let pairs = neighbours(&winners(w, edition, stage));
            let host = nations_host(w, edition);
            play_ties(sim, edition, Stage::Final, &pairs, host);
        }
        _ => finish(sim, edition),
    }
}

fn neighbours(teams: &[TeamId]) -> Vec<(TeamId, TeamId)> {
    teams.chunks(2).map(|two| (two[0], two[1])).collect()
}

/// The last four play in the country of the host, or of one of them drawn by lot.
fn semis(sim: &mut Simulation, edition: EditionId, pairs: &[(TeamId, TeamId)]) {
    let w = &sim.world;
    let mut rng = rng(w, edition, Stage::Semi);
    let four: Vec<TeamId> = pairs.iter().flat_map(|p| [p.0, p.1]).collect();
    let one = four[rng.below(four.len() as u32) as usize];
    let qualified = rules_of(w, edition).expect("rules").format == NationsFormat::Qualified;
    let host = nations_host(w, edition)
        .filter(|_| qualified)
        .unwrap_or(one);
    play_ties(sim, edition, Stage::Semi, pairs, Some(host));
}

/// The final tournament: its groups, or its semi-finals when only four take part. The cards of the
/// qualifying rounds no longer count.
fn finals(sim: &mut Simulation, edition: EditionId) {
    for e in sim.world.entries_of(edition).to_vec() {
        sim.world.entries[e.index()].cards = 0;
    }
    let w = &sim.world;
    let host = nations_host(w, edition).expect("a host");
    let mut teams = qualifying(w, edition).0;
    teams.extend(winners(w, edition, Stage::Playoff));
    let order = by_rank(w, w.meta.today);
    teams.sort_by_key(|t| order.iter().position(|o| o == t));
    teams.insert(0, host);
    let mut rng = rng(w, edition, Stage::League);
    if teams.len() == 4 {
        let pairs: Vec<_> = (spread(&teams, 2, &mut rng).iter())
            .map(|two| (two[0], two[1]))
            .collect();
        return semis(sim, edition, &pairs);
    }
    let size = usize::from(w.rules.international.as_ref().expect("rules").group);
    let mut groups = spread(&teams, teams.len() / size, &mut rng);
    groups.sort_by_key(|g| !g.contains(&host)); // the host opens the tournament
    play_groups(sim, edition, Stage::League, &groups, Some(host));
}

/// The final is over: what became of every team.
fn finish(sim: &mut Simulation, edition: EditionId) {
    let w = &sim.world;
    let mut out: BTreeMap<TeamId, (u16, Reason)> = BTreeMap::new();
    let last = legs_of(w, edition, Stage::Final)[0][0];
    let fixture = Some(last);
    out.insert(tie_winner(w, &[last]), (1, Reason::Won { fixture }));
    for stage in [Stage::Playoff, Stage::Quarter, Stage::Semi, Stage::Final] {
        for (team, fixture) in losers(w, edition, stage) {
            let (round, fixture) = (stage.round(), Some(fixture));
            let position = if stage == Stage::Final { 2 } else { 0 };
            out.insert(team, (position, Reason::Eliminated { round, fixture }));
        }
    }
    if rules_of(w, edition).expect("rules").format == NationsFormat::Divisions {
        moves(w, edition, &mut out);
    } else {
        for stage in [Stage::League, Stage::Q1] {
            for team in nations_groups(w, edition, stage).into_iter().flatten() {
                let (round, fixture) = (stage.round(), None);
                out.entry(team)
                    .or_insert((0, Reason::Eliminated { round, fixture }));
            }
        }
    }
    for (team, (position, reason)) in out {
        sim.world.add_outcome(Outcome {
            team,
            edition,
            position,
            reason,
        });
    }
}

/// Who goes up, who goes down and who stays, for the teams that did not play for the title: between two divisions,
/// as many as the groups of the one that has fewer.
fn moves(w: &World, edition: EditionId, out: &mut BTreeMap<TeamId, (u16, Reason)>) {
    let divisions = nations_divisions(w, edition);
    for (d, groups) in divisions.iter().enumerate() {
        let order = placed(w, edition, Stage::League, groups);
        let with =
            |other: Option<&Vec<Vec<TeamId>>>| other.map_or(0, |o| o.len().min(groups.len()));
        let up = with(d.checked_sub(1).map(|above| &divisions[above]));
        let down = with(divisions.get(d + 1));
        for p in order.iter().filter(|p| p.last).rev().take(down) {
            let places = down as u8;
            out.entry(p.team)
                .or_insert((0, Reason::Relegated { places }));
        }
        for p in order.iter().take(up).filter(|p| p.place == 0) {
            let places = up as u8;
            out.insert(p.team, (0, Reason::Promoted { places }));
        }
        for p in order {
            out.entry(p.team).or_insert((0, Reason::Stay));
        }
    }
}

/// The nation that won an edition.
pub fn nations_winner(w: &World, edition: EditionId) -> Option<NationId> {
    (w.outcomes_of(edition).iter())
        .map(|o| &w.outcomes[o.index()])
        .find(|o| o.position == 1)
        .map(|o| w.nation_of_team(o.team))
}
