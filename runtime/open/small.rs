//! A sorted table for few rows (or ones added in key order): a BTreeMap's order
//! and calls in a fraction of its code. The compiler makes a new copy of
//! BTreeMap (about 6 KB) for every type kept in one. Insert and remove move the
//! rows after theirs, so the file tables, which can grow to thousands in any
//! order, share one tree instead (fs.rs `Paths`).
use alloc::string::String;
use alloc::vec::Vec;
use core::borrow::Borrow;

#[derive(Clone, Debug)]
pub struct Small<V, K = String> {
    rows: Vec<(K, V)>,
}
impl<V, K: Ord> Default for Small<V, K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V, K: Ord> Small<V, K> {
    pub const fn new() -> Self {
        Small { rows: Vec::new() }
    }
    /// Where `key` is, or where it would go.
    fn find<Q: Ord + ?Sized>(&self, key: &Q) -> Result<usize, usize>
    where
        K: Borrow<Q>,
    {
        self.rows.binary_search_by(|(k, _)| k.borrow().cmp(key))
    }
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.find(key).ok().map(|i| &self.rows[i].1)
    }
    pub fn get_mut<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        self.find(key).ok().map(|i| &mut self.rows[i].1)
    }
    pub fn contains_key<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.find(key).is_ok()
    }
    /// The value `key` had.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        match self.find(&key) {
            Ok(i) => Some(core::mem::replace(&mut self.rows[i].1, value)),
            Err(i) => {
                self.rows.insert(i, (key, value));
                None
            }
        }
    }
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        self.find(key).ok().map(|i| self.rows.remove(i).1)
    }
    pub fn clear(&mut self) {
        self.rows.clear();
    }
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.rows.iter().map(|(k, v)| (k, v))
    }
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.rows.iter().map(|(k, _)| k)
    }
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.rows.iter().map(|(_, v)| v)
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.rows.iter_mut().map(|(_, v)| v)
    }
}
impl<V> core::ops::Index<&str> for Small<V> {
    type Output = V;
    fn index(&self, key: &str) -> &V {
        self.get(key).expect("no such row")
    }
}
