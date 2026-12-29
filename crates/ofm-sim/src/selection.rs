//! Who plays: the players a coach can field, the eleven and the bench a coach run by the computer
//! picks, and his orders.

use ofm_core::Date;
use ofm_match::aptitude;
use ofm_rules::{ELEVEN, Formation, MAX_SQUAD, MatchRules, Orders, Position, RuleSet};
use ofm_world::{
    Cause, CompetitionKind, FixtureId, NationId, Person, PersonId, Pledge, Promise, Role, TeamId,
    TeamKind, TeamSheet, World,
};

use crate::knockout::competition;
use crate::life::{Group, drive};
use crate::medical::{care, comes_back, load_at, risk, weak_spot};

/// Days after which a player is as fresh as he can be.
const FULL_REST: i32 = 40;

/// Energy of a player on `on`, in thousandths: a share of what he lacks comes back each day, as far
/// as the matches of the last weeks, or a long absence, allow.
pub fn energy_at(person: &Person, on: Date, rules: &RuleSet) -> u16 {
    let days = (on.days() - person.played_on.days()).clamp(0, FULL_REST);
    let mut lacking = f32::from(1_000 - person.energy);
    for _ in 0..days {
        lacking *= 1.0 - rules.matches.recovery.share;
    }
    let (load, medical) = (&rules.development.load, &rules.development.medical);
    let most = load.energy.at(load_at(person, on, load).into()) as u16;
    let most = if comes_back(person, on, rules) {
        most.min(medical.comeback_energy)
    } else {
        most
    };
    (1_000 - lacking as u16).min(most)
}

/// Where a suspension is served: the championship and what goes with it, the cup, or all the
/// continental competitions.
fn discipline_scope(world: &World, fixture: FixtureId) -> (Option<NationId>, bool) {
    let c = competition(world, world.fixtures[fixture.index()].edition);
    (c.nation, c.kind == CompetitionKind::Cup)
}

/// Whether a card shown in `card` keeps a player out of `fixture`.
pub(crate) fn same_discipline(world: &World, card: FixtureId, fixture: FixtureId) -> bool {
    discipline_scope(world, card) == discipline_scope(world, fixture)
}

struct Candidate {
    person: PersonId,
    /// Per cent.
    energy: u8,
    /// Worth to the coach in each position: his aptitude, less his fatigue.
    worth: [f32; Position::COUNT],
}

impl Candidate {
    fn new(world: &World, person: PersonId, on: Date) -> Candidate {
        let rules = &world.rules.matches;
        let p = &world.persons[person.index()];
        let energy = energy_at(p, on, &world.rules);
        let mut fresh = 1.0 - rules.coach.rest * f32::from(1_000 - energy) / 1_000.0;
        // a coach keeps his word when he can
        let promised = |p: &Promise| matches!(p.pledge, Pledge::PlayingTime { .. });
        if world.promises_of(person).iter().any(promised) {
            fresh *= 1.0 + f32::from(world.rules.life.words.promise.kept_by) / 1_000.0;
        }
        let mut worth = Position::ALL.map(|at| aptitude(&p.attrs, &p.positions, at, rules));
        for w in &mut worth {
            *w *= fresh;
        }
        Candidate {
            person,
            energy: (energy / 10) as u8,
            worth,
        }
    }

    fn best(&self) -> f32 {
        self.worth.iter().copied().fold(0.0, f32::max)
    }
}

/// A team ready to play.
pub(crate) struct Pick {
    /// Without orders: they depend on the opponent.
    pub sheet: TeamSheet,
    /// Mean worth of the eleven.
    pub level: f32,
    /// Players of the club this match is served by.
    pub suspended: Vec<PersonId>,
}

/// Index of the best of `items`, the first one on a tie.
fn best_by<T>(items: &[T], worth: impl Fn(&T) -> Option<f32>) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, item) in items.iter().enumerate() {
        if let Some(w) = worth(item).filter(|w| best.is_none_or(|(_, b)| *w > b)) {
            best = Some((i, w));
        }
    }
    best.map(|(i, _)| i)
}

/// The squad of `team` for `fixture`, its best eleven in the formation that suits it best, and
/// `bench` substitutes. Injured and suspended players stay out; a club short of players, or of a
/// goalkeeper, calls up its under-19s.
pub(crate) fn pick(world: &World, team: TeamId, fixture: FixtureId, bench: u8) -> Pick {
    let on = world.fixtures[fixture.index()].date;
    let club = world.teams[team.index()].club;
    let young = world
        .teams_of_club(club)
        .iter()
        .copied()
        .find(|t| *t != team && world.teams[t.index()].kind == TeamKind::Under19);
    let mut suspended = Vec::new();
    let mut fit = |team: TeamId| -> Vec<Candidate> {
        let mut out = Vec::new();
        for p in world.squad_at(team, on) {
            let person = &world.persons[p.index()];
            if person.role != Role::Player {
                continue;
            }
            let banned =
                (world.bans_of(p).iter()).any(|b| same_discipline(world, b.fixture, fixture));
            if banned {
                suspended.push(p);
            } else if world.has_episode(p, Cause::SetAside) {
                // his coach does not want to see him
            } else if person.fit_from <= on {
                out.push(Candidate::new(world, p, on));
            }
        }
        out
    };
    let mut squad = fit(team);
    let mut reserve = young.map_or_else(Vec::new, &mut fit);
    let wanted = ELEVEN + usize::from(bench).min(MAX_SQUAD - ELEVEN);
    let keeps = |c: &Candidate| {
        let p = &world.persons[c.person.index()];
        p.best_position() == Position::Goalkeeper
    };
    if !squad.iter().any(keeps) {
        let keeper = best_by(&reserve, |c| keeps(c).then(|| c.best()));
        squad.extend(keeper.map(|i| reserve.remove(i)));
    }
    while squad.len() < wanted {
        let Some(i) = best_by(&reserve, |c| Some(c.best())) else {
            break;
        };
        squad.push(reserve.remove(i));
    }

    let mut chosen: Option<(usize, Vec<usize>, f32)> = None;
    for (i, formation) in world.rules.tactics.formations.iter().enumerate() {
        let (eleven, worth) = eleven(formation, &squad);
        if chosen.as_ref().is_none_or(|(_, _, best)| worth > *best) {
            chosen = Some((i, eleven, worth));
        }
    }
    let (formation, mut order, worth) = chosen.expect("the rules hold a formation");
    let starters = order.len();
    let slots = &world.rules.tactics.formations[formation].slots;
    // a goalkeeper on the bench, then one player per place, from one line to the next
    let covered = (0..ELEVEN - 1).map(|i| 1 + i * 3 % (ELEVEN - 1));
    for slot in std::iter::once(0).chain(covered.cycle()) {
        if order.len() >= wanted.min(squad.len()) {
            break;
        }
        let at = slots[slot].position;
        let free: Vec<usize> = (0..squad.len()).filter(|c| !order.contains(c)).collect();
        let next = best_by(&free, |&c| {
            let keeper = keeps(&squad[c]);
            // a second goalkeeper on the bench only when no one else is left
            let suits =
                keeper == (at == Position::Goalkeeper) || free.iter().all(|&c| keeps(&squad[c]));
            suits.then(|| squad[c].worth[at as usize])
        });
        order.extend(next.map(|i| free[i]));
    }

    let mut sheet = TeamSheet {
        formation: formation as u8,
        orders: Orders::default(),
        count: order.len() as u8,
        players: [PersonId(0); MAX_SQUAD],
        energy: [0; MAX_SQUAD],
        risk: [0; MAX_SQUAD],
        weak: [0; MAX_SQUAD],
        spirit: 0,
        drive: [0; MAX_SQUAD],
    };
    let care = care(world, club);
    sheet.spirit = Group::new(world, club, on).spirit(world);
    for (place, &c) in order.iter().enumerate() {
        sheet.players[place] = squad[c].person;
        sheet.energy[place] = squad[c].energy;
        sheet.risk[place] = risk(world, squad[c].person, on, care);
        sheet.weak[place] = weak_spot(&world.persons[squad[c].person.index()], on, &world.rules);
        sheet.drive[place] = drive(world, squad[c].person);
    }
    Pick {
        sheet,
        level: worth / starters.max(1) as f32,
        suspended,
    }
}

/// The players of `squad` in the slots of `formation`, and their total worth: the best for each
/// slot in turn, then every exchange that improves the team.
fn eleven(formation: &Formation, squad: &[Candidate]) -> (Vec<usize>, f32) {
    let slots = &formation.slots[..ELEVEN.min(squad.len())];
    let worth = |c: usize, slot: usize| squad[c].worth[slots[slot].position as usize];
    let mut place = vec![None; squad.len()];
    let mut order = Vec::with_capacity(MAX_SQUAD);
    for slot in 0..slots.len() {
        let mut best = None;
        for c in (0..squad.len()).filter(|&c| place[c].is_none()) {
            if best.is_none_or(|b| worth(c, slot) > worth(b, slot)) {
                best = Some(c);
            }
        }
        let best = best.expect("as many players as slots");
        place[best] = Some(slot);
        order.push(best);
    }
    let mut better = true;
    while better {
        better = false;
        for slot in 0..slots.len() {
            for c in 0..squad.len() {
                let now = order[slot];
                let gain = match place[c] {
                    _ if c == now => continue,
                    None => worth(c, slot) - worth(now, slot),
                    Some(other) => {
                        worth(c, slot) + worth(now, other) - worth(now, slot) - worth(c, other)
                    }
                };
                // more than rounding, or two equal teams would be exchanged for ever
                if gain > 0.001 {
                    if let Some(other) = place[c] {
                        order[other] = now;
                    }
                    place[now] = place[c];
                    place[c] = Some(slot);
                    order[slot] = c;
                    better = true;
                }
            }
        }
    }
    let total = (0..slots.len()).map(|slot| worth(order[slot], slot)).sum();
    (order, total)
}

/// Mean level, in tenths of a level (at most 200), of the best goalkeeper and the ten best
/// outfield players under contract on `on`; a missing slot counts level 1.
pub fn team_strength(world: &World, team: TeamId, on: Date) -> u8 {
    let mut keeper = 1u32;
    let mut outfield = Vec::new();
    for p in world.squad_at(team, on) {
        let person = &world.persons[p.index()];
        if person.role != Role::Player {
            continue;
        }
        let level = u32::from(person.level());
        if person.best_position() == Position::Goalkeeper {
            keeper = keeper.max(level);
        } else {
            outfield.push(level);
        }
    }
    outfield.sort_unstable_by(|a, b| b.cmp(a));
    outfield.resize(10, 1);
    ((keeper + outfield.iter().sum::<u32>()) * 10 / 11) as u8
}

/// Orders of a coach whose eleven is `gap` levels above the other: the stronger side plays high,
/// plays wide and presses, the weaker one sits back and goes long. Never more than a step: farther,
/// an order costs more than it brings.
pub(crate) fn orders(gap: f32, rules: &MatchRules) -> Orders {
    let step = ((gap / rules.coach.gap_step) as i8).clamp(-1, 1);
    Orders {
        height: step,
        pressing: step,
        width: step,
        tempo: 0,
        directness: (-step).max(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::new_game;
    use crate::test_support::{demo, leagues_of, rules};
    use ofm_world::{Ban, BanReason, EditionId, GenParams, WorldSize};

    /// A demo world where the cup has started, with a league match still to play and its home team.
    /// Nobody is suspended.
    fn match_ahead() -> (World, FixtureId, TeamId) {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        let in_cup = |w: &World| {
            let kind = |f: &ofm_world::Fixture| competition(w, f.edition).kind;
            w.fixtures.iter().any(|f| kind(f) == CompetitionKind::Cup)
        };
        while !in_cup(sim.world()) {
            sim.advance_day();
        }
        let mut w = sim.into_world();
        w.bans.clear();
        let f = (0..w.fixtures.len())
            .map(FixtureId::from_index)
            .find(|f| {
                let fx = &w.fixtures[f.index()];
                fx.score.is_none() && competition(&w, fx.edition).kind == CompetitionKind::League
            })
            .unwrap();
        let home = w.fixtures[f.index()].home;
        (w, f, home)
    }

    #[test]
    fn energy_comes_back_day_by_day() {
        let (mut w, f, home) = match_ahead();
        let rules = w.rules.clone();
        let p = pick(&w, home, f, 9).sheet.players[0];
        let day = w.meta.today;
        let person = &mut w.persons[p.index()];
        (person.energy, person.played_on) = (500, day);
        let on = |days| energy_at(person, day.add_days(days), &rules);
        assert_eq!(on(0), 500);
        assert_eq!(
            on(1),
            1_000 - (500.0 * (1.0 - rules.matches.recovery.share)) as u16
        );
        assert!((1..30).all(|d| on(d) >= on(d - 1)));
        assert_eq!((on(30), on(300)), (1_000, 1_000));
        assert_eq!(energy_at(person, day.add_days(-3), &rules), 500);
    }

    #[test]
    fn a_team_is_eleven_players_in_their_places_and_a_varied_bench() {
        let (w, f, home) = match_ahead();
        let picked = pick(&w, home, f, 9);
        let sheet = &picked.sheet;
        assert_eq!(sheet.count, 20);
        let mut unique = sheet.players().to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 20);
        let at = |i: usize| w.persons[sheet.players()[i].index()].best_position();
        assert_eq!(at(0), Position::Goalkeeper);
        assert_eq!(at(ELEVEN), Position::Goalkeeper);
        assert!(
            (1..20)
                .filter(|&i| i != ELEVEN)
                .all(|i| at(i) != Position::Goalkeeper)
        );
        let slots = &w.rules.tactics.formations[usize::from(sheet.formation)].slots;
        let known = (0..ELEVEN)
            .filter(|&i| {
                let person = &w.persons[sheet.players()[i].index()];
                person.positions[slots[i].position as usize] >= 10
            })
            .count();
        assert!(known >= 10, "{known} joueurs à un poste qu'ils connaissent");
        assert!(picked.level > 5.0 && picked.suspended.is_empty());
    }

    #[test]
    fn injured_and_suspended_players_stay_out() {
        let (mut w, f, home) = match_ahead();
        let before = pick(&w, home, f, 9).sheet;
        let (keeper, hurt) = (before.players[0], before.players[10]);
        let day = w.fixtures[f.index()].date;
        w.persons[hurt.index()].fit_from = day.add_days(1);
        let ban = |fixture| Ban {
            person: keeper,
            fixture,
            matches: 1,
            reason: BanReason::Red,
        };
        w.add_ban(ban(f));
        let after = pick(&w, home, f, 9);
        assert!(!after.sheet.players().contains(&keeper));
        assert!(!after.sheet.players().contains(&hurt));
        assert_eq!(after.suspended, [keeper]);
        w.persons[hurt.index()].fit_from = day;
        assert!(pick(&w, home, f, 9).sheet.players().contains(&hurt));
        // a card in the cup does not count in the league
        let cup = (0..w.fixtures.len())
            .map(FixtureId::from_index)
            .find(|c| !same_discipline(&w, *c, f))
            .unwrap();
        w.bans.clear();
        w.add_ban(ban(cup));
        assert_eq!(pick(&w, home, f, 9).sheet, before);
    }

    #[test]
    fn a_short_squad_calls_up_its_under_19s() {
        let (mut w, f, home) = match_ahead();
        let day = w.fixtures[f.index()].date;
        let seniors: Vec<PersonId> = (w.squad_at(home, day))
            .filter(|p| w.persons[p.index()].role == Role::Player)
            .collect();
        let mut kept = 0;
        for p in &seniors {
            let keeper = w.persons[p.index()].best_position() == Position::Goalkeeper;
            if keeper || kept == 8 {
                w.persons[p.index()].fit_from = day.add_days(5);
            } else {
                kept += 1;
            }
        }
        let sheet = pick(&w, home, f, 9).sheet;
        assert_eq!(sheet.count, 20);
        let young = |p: &PersonId| !seniors.contains(p);
        assert_eq!(sheet.players().iter().filter(|p| young(p)).count(), 12);
        let keeper = sheet.players[0];
        assert!(young(&keeper));
        assert_eq!(
            w.persons[keeper.index()].best_position(),
            Position::Goalkeeper
        );
        // no one at all: the match will not be played out, but nothing breaks
        for p in &mut w.persons {
            p.fit_from = day.add_days(5);
        }
        assert_eq!(pick(&w, home, f, 9).sheet.count, 0);
    }

    #[test]
    fn a_worn_out_player_is_rested() {
        let (mut w, f, home) = match_ahead();
        let day = w.fixtures[f.index()].date;
        let star = pick(&w, home, f, 9).sheet.players[5];
        let person = &mut w.persons[star.index()];
        (person.energy, person.played_on) = (100, day);
        let sheet = pick(&w, home, f, 9).sheet;
        assert!(!sheet.players()[..ELEVEN].contains(&star));
    }

    #[test]
    fn orders_follow_the_gap_between_the_teams() {
        let rules = rules().matches;
        let step = rules.coach.gap_step;
        assert_eq!(orders(0.0, &rules), Orders::default());
        assert_eq!(orders(step * 0.9, &rules), Orders::default());
        let strong = orders(step * 1.1, &rules);
        assert_eq!((strong.height, strong.directness), (1, 0));
        let weak = orders(-step * 9.0, &rules);
        assert_eq!((weak.height, weak.pressing, weak.directness), (-1, -1, 1));
    }

    #[test]
    fn team_strength_ignores_staff() {
        let mut w = demo();
        let on = GenParams::preset(WorldSize::Demo).start;
        let squad: Vec<_> = w.squad_at(TeamId(0), on).collect();
        assert!(team_strength(&w, TeamId(0), on) > 10 && !squad.is_empty());
        for p in squad {
            let person = &mut w.persons[p.index()];
            person.role = Role::Staff(ofm_world::Job::Doctor);
            person.attrs = [20; ofm_world::Attr::COUNT];
        }
        assert_eq!(team_strength(&w, TeamId(0), on), 10);
    }

    #[test]
    fn team_strength_uses_best_eleven() {
        let w = demo();
        let on = GenParams::preset(WorldSize::Demo).start;
        let season = w.season_at(NationId(0), on).unwrap();
        let tiers: Vec<EditionId> = w
            .editions_of_season(season)
            .iter()
            .copied()
            .filter(|e| {
                w.competitions[w.editions[e.index()].competition.index()].kind
                    == CompetitionKind::League
            })
            .collect();
        let avg = |e: EditionId| {
            let t: Vec<TeamId> = w.teams_in_edition(e).collect();
            t.iter()
                .map(|&x| u32::from(team_strength(&w, x, on)))
                .sum::<u32>()
                / t.len() as u32
        };
        assert!(avg(tiers[0]) > avg(*tiers.last().unwrap()));
        assert_eq!(
            team_strength(&w, TeamId(0), Date::from_ymd(1990, 1, 1).unwrap()),
            10
        );
    }

    #[test]
    fn generated_strength_follows_club_reputation() {
        let w = ofm_world::generate(&GenParams::preset(WorldSize::Standard), &rules(), 42);
        for n in 0..w.nations.len() {
            let season = w.seasons_of(NationId::from_index(n))[1];
            let on = w.seasons[season.index()].start;
            for (d, e) in leagues_of(&w, season).into_iter().enumerate() {
                let reputation = |t: &TeamId| w.clubs[w.teams[t.index()].club.index()].reputation;
                let mut teams: Vec<TeamId> = w.teams_in_edition(e).collect();
                // ties as the generator ranks them: the larger id first
                teams.sort_by_key(|t| std::cmp::Reverse((reputation(t), *t)));
                let strength: Vec<u32> = teams
                    .iter()
                    .map(|&t| u32::from(team_strength(&w, t, on)))
                    .collect();
                let third = strength.len() / 3;
                let (top, bottom) = (
                    strength[..third].iter().sum::<u32>(),
                    strength[strength.len() - third..].iter().sum::<u32>(),
                );
                let distinct: std::collections::BTreeSet<u32> = strength.iter().copied().collect();
                assert!(
                    top > bottom && distinct.len() > 2,
                    "nation {n}, division {} : {strength:?}",
                    d + 1
                );
            }
        }
    }
}
