/// Compact key → values index (CSR layout): values of key `k` are `values[offsets[k]..offsets[k + 1]]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupIndex<V> {
    offsets: Vec<u32>,
    values: Vec<V>,
}

// Written by hand: a derive would require `V: Default`.
impl<V> Default for GroupIndex<V> {
    fn default() -> Self {
        GroupIndex {
            offsets: Vec::new(),
            values: Vec::new(),
        }
    }
}

impl<V: Copy> GroupIndex<V> {
    /// Counting sort: values sharing a key keep their input order. Panics if a key is `>= key_count`.
    pub fn build(key_count: usize, pairs: impl IntoIterator<Item = (usize, V)>) -> GroupIndex<V> {
        let pairs: Vec<(usize, V)> = pairs.into_iter().collect();
        let mut offsets = vec![0u32; key_count + 1];
        for &(key, _) in &pairs {
            assert!(key < key_count, "key {key} out of range ({key_count} keys)");
            offsets[key + 1] += 1;
        }
        for k in 0..key_count {
            offsets[k + 1] += offsets[k];
        }
        let mut next = offsets.clone();
        let mut order = vec![0u32; pairs.len()];
        for (i, &(key, _)) in pairs.iter().enumerate() {
            order[next[key] as usize] = i as u32;
            next[key] += 1;
        }
        let values = order.iter().map(|&i| pairs[i as usize].1).collect();
        GroupIndex { offsets, values }
    }
}

impl<V> GroupIndex<V> {
    /// Empty slice for a key out of range.
    pub fn get(&self, key: usize) -> &[V] {
        if key >= self.key_count() {
            return &[];
        }
        &self.values[self.offsets[key] as usize..self.offsets[key + 1] as usize]
    }

    pub fn key_count(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    pub fn heap_bytes(&self) -> usize {
        self.offsets.capacity() * 4 + self.values.capacity() * size_of::<V>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_values_by_key_in_input_order() {
        let idx = GroupIndex::build(4, [(2, 'a'), (0, 'b'), (2, 'c'), (3, 'd'), (2, 'e')]);
        assert_eq!(idx.get(0), &['b']);
        assert_eq!(idx.get(1), &[] as &[char]);
        assert_eq!(idx.get(2), &['a', 'c', 'e']);
        assert_eq!(idx.get(3), &['d']);
        assert_eq!(idx.get(99), &[] as &[char]);
        assert_eq!(idx.key_count(), 4);
    }

    #[test]
    fn empty_index_has_no_groups() {
        let idx = GroupIndex::<u32>::build(0, []);
        assert_eq!(idx.get(0), &[] as &[u32]);
    }

    #[test]
    #[should_panic]
    fn key_out_of_range_panics() {
        GroupIndex::build(1, [(1, 0u32)]);
    }
}
