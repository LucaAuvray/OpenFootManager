//! Players by nation, position and ability, to search in: derived from the world, never saved.

use ofm_core::{Date, Rng};
use ofm_rules::Position;
use ofm_world::{NationId, PersonId, World};

use crate::in_parallel;

pub(crate) struct Scouting {
    /// One list per nation and position, the weakest first.
    lists: Vec<Vec<(u8, PersonId)>>,
}

impl Scouting {
    /// Every player.
    pub fn new(w: &World) -> Scouting {
        let all = (0..w.persons.len()).map(PersonId::from_index);
        let players = all.filter(|p| w.persons[p.index()].is_player());
        Scouting::of(w, players.map(|p| (w.persons[p.index()].nation, p)))
    }

    /// Some players, each under a nation.
    pub fn of(w: &World, players: impl Iterator<Item = (NationId, PersonId)>) -> Scouting {
        let mut lists = vec![Vec::new(); w.nations.len() * Position::COUNT];
        for (nation, person) in players {
            let p = &w.persons[person.index()];
            let at = nation.index() * Position::COUNT + p.best_position() as usize;
            // at most 200, in tenths of a level
            lists[at].push((p.ability(&w.rules) as u8, person));
        }
        for list in &mut lists {
            list.sort_unstable();
        }
        Scouting { lists }
    }

    /// Those of its players who have no club on `on`.
    pub fn free(&self, w: &World, threads: usize, on: Date) -> Scouting {
        let without = |e: &(u8, PersonId)| w.owner_contract(e.1, on).is_none();
        let kept = |i: usize| self.lists[i].iter().copied().filter(without).collect();
        let lists = in_parallel(threads, self.lists.len(), || (), |(), i| kept(i));
        Scouting { lists }
    }

    /// Adds to `out` at most `count` players of a nation and a position whose ability is in
    /// `range`, drawn at random.
    pub fn sample(
        &self,
        rng: &mut Rng,
        (nation, position): (NationId, Position),
        (low, high): (i32, i32),
        count: usize,
        out: &mut Vec<PersonId>,
    ) {
        let list = &self.lists[nation.index() * Position::COUNT + position as usize];
        let first = list.partition_point(|e| i32::from(e.0) < low);
        let last = list.partition_point(|e| i32::from(e.0) <= high).max(first);
        let found = &list[first..last];
        if found.len() <= count {
            out.extend(found.iter().map(|e| e.1));
        } else {
            out.extend((0..count).map(|_| rng.pick(found).1));
        }
    }
}
