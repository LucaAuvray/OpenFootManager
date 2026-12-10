use std::collections::HashMap;

use crate::ids::NameId;

/// Interned strings: one copy of each name, referenced by `NameId`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    strings: Vec<String>,
    lookup: HashMap<String, NameId>,
}

impl Names {
    /// Same string, same id.
    pub fn intern(&mut self, s: &str) -> NameId {
        if let Some(&id) = self.lookup.get(s) {
            return id;
        }
        let id = NameId::from_index(self.strings.len());
        self.strings.push(s.to_owned());
        self.lookup.insert(s.to_owned(), id);
        id
    }

    pub fn get(&self, id: NameId) -> &str {
        &self.strings[id.index()]
    }

    pub fn len(&self) -> usize {
        self.strings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }

    pub fn as_slice(&self) -> &[String] {
        &self.strings
    }

    /// Rebuilds the lookup; on duplicates, the first occurrence wins.
    pub fn from_strings(strings: Vec<String>) -> Names {
        let mut lookup = HashMap::with_capacity(strings.len());
        for (i, s) in strings.iter().enumerate() {
            lookup.entry(s.clone()).or_insert(NameId::from_index(i));
        }
        Names { strings, lookup }
    }

    pub fn heap_bytes(&self) -> usize {
        // Each string's text is held twice: in `strings` and as a lookup key.
        let text: usize = self.strings.iter().map(String::capacity).sum();
        let entry = size_of::<String>() + size_of::<NameId>() + 1;
        self.strings.capacity() * size_of::<String>() + self.lookup.capacity() * entry + 2 * text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intern_deduplicates() {
        let mut n = Names::default();
        let a = n.intern("Valdor");
        assert_eq!(n.intern("Valdor"), a);
        assert_ne!(n.intern("Brem"), a);
        assert_eq!((n.get(a), n.len()), ("Valdor", 2));
    }

    #[test]
    fn from_strings_rebuilds_lookup() {
        let mut n = Names::from_strings(vec!["A".into(), "B".into()]);
        assert_eq!(n.intern("B"), NameId(1));
        assert_eq!(n.len(), 2);
    }
}
