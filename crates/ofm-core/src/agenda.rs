use crate::Date;
use std::collections::{BTreeMap, BTreeSet};

/// Due items by day: a simulated day pops only its own items, never scans the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agenda<E: Ord> {
    days: BTreeMap<Date, BTreeSet<E>>,
}

impl<E: Ord> Default for Agenda<E> {
    fn default() -> Self {
        Agenda {
            days: BTreeMap::new(),
        }
    }
}

impl<E: Ord> Agenda<E> {
    /// Pushing the same item twice on a day keeps one copy.
    pub fn push(&mut self, on: Date, item: E) {
        self.days.entry(on).or_default().insert(item);
    }

    /// Removes `item` from `on`; false if it was not there.
    pub fn remove(&mut self, on: Date, item: &E) -> bool {
        let Some(day) = self.days.get_mut(&on) else {
            return false;
        };
        let removed = day.remove(item);
        if day.is_empty() {
            self.days.remove(&on);
        }
        removed
    }

    /// Removes and returns the items of `on`, sorted.
    pub fn take_day(&mut self, on: Date) -> Vec<E> {
        self.days.remove(&on).into_iter().flatten().collect()
    }

    pub fn next_day(&self) -> Option<Date> {
        self.days.keys().next().copied()
    }

    pub fn len(&self) -> usize {
        self.days.values().map(BTreeSet::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.days.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agenda_returns_a_day_sorted_once() {
        let (d1, d2) = (Date::from_days(10), Date::from_days(12));
        let mut a = Agenda::default();
        a.push(d2, 5);
        a.push(d1, 3);
        a.push(d1, 1);
        a.push(d1, 3);
        assert_eq!((a.len(), a.next_day()), (3, Some(d1)));
        assert_eq!(a.take_day(d1), [1, 3]);
        assert_eq!(a.take_day(d1), Vec::<i32>::new());
        assert_eq!(a.next_day(), Some(d2));
        assert!(!a.is_empty());
    }

    #[test]
    fn agenda_removes_one_item() {
        let (d1, d2) = (Date::from_days(10), Date::from_days(12));
        let mut a = Agenda::default();
        a.push(d1, 1);
        a.push(d1, 3);
        assert!(a.remove(d1, &3));
        assert!(!a.remove(d1, &3) && !a.remove(d2, &1));
        assert!(a.remove(d1, &1));
        assert_eq!(a, Agenda::default()); // an emptied day leaves no trace
    }
}
