//! .NET's `HashSet` and `Dictionary` with their iteration order, which shows in the decompiled text: items come in the
//! order they were added, except that a new item takes the place of the one removed last.
//!
//! The structure is .NET 10's own (prime sized buckets, a free list through the removed entries), because copying a set
//! keeps its gaps or closes them depending on its capacity. Only the hash of a key is another one; it has no influence on
//! the order.

use super::{Exception, Result};
use std::fmt::Display;

/// A key of a [`NetHashSet`] or [`NetDictionary`].
pub trait NetKey: Copy + Eq {
    fn key_hash(self) -> u32;
}

impl NetKey for u32 {
    fn key_hash(self) -> u32 {
        // The bucket comes from the high bits
        self.wrapping_mul(0x9E37_79B1)
    }
}

const PRIMES: [usize; 72] = [
    3, 7, 11, 17, 23, 29, 37, 47, 59, 71, 89, 107, 131, 163, 197, 239, 293, 353, 431, 521, 631, 761, 919, 1103, 1327,
    1597, 1931, 2333, 2801, 3371, 4049, 4861, 5839, 7013, 8419, 10103, 12143, 14591, 17519, 21023, 25229, 30293, 36353,
    43627, 52361, 62851, 75431, 90523, 108631, 130363, 156437, 187751, 225307, 270371, 324449, 389357, 467237, 560689,
    672827, 807403, 968897, 1162687, 1395263, 1674319, 2009191, 2411033, 2893249, 3471899, 4166287, 4999559, 5999471,
    7199369,
];

/// `HashHelpers.GetPrime`
fn get_prime(min: usize) -> usize {
    if let Some(&prime) = PRIMES.iter().find(|&&prime| prime >= min) {
        return prime;
    }
    let is_prime = |candidate: usize| {
        let mut divisor = 3;
        while divisor * divisor <= candidate {
            if candidate.is_multiple_of(divisor) {
                return false;
            }
            divisor += 2;
        }
        true
    };
    let mut candidate = min | 1;
    while !is_prime(candidate) || (candidate - 1).is_multiple_of(101) {
        candidate += 2;
    }
    candidate
}

fn expand_prime(old_size: usize) -> usize {
    get_prime(old_size * 2)
}

const END: u32 = u32::MAX;

#[derive(Debug, Clone)]
struct Entry<K, V> {
    /// The next entry of the bucket, or of the free list if the entry is free
    next: u32,
    key: K,
    /// None if the entry is free
    value: Option<V>,
}

#[derive(Debug, Clone)]
struct Table<K, V> {
    buckets: Vec<u32>,
    entries: Vec<Entry<K, V>>,
    free_list: u32,
    free_count: usize,
}

impl<K: NetKey, V> Table<K, V> {
    fn new(capacity: usize) -> Self {
        // A capacity of zero allocates nothing until the first item comes, which then asks for the smallest prime
        let buckets = if capacity == 0 { Vec::new() } else { vec![END; get_prime(capacity)] };
        Self { buckets, entries: Vec::new(), free_list: END, free_count: 0 }
    }

    fn len(&self) -> usize {
        self.entries.len() - self.free_count
    }

    fn bucket(&self, key: K) -> usize {
        ((u64::from(key.key_hash()) * self.buckets.len() as u64) >> 32) as usize
    }

    fn find(&self, key: K) -> Option<usize> {
        if self.buckets.is_empty() {
            return None;
        }
        let mut index = self.buckets[self.bucket(key)];
        while index != END {
            let entry = &self.entries[index as usize];
            if entry.key == key {
                return Some(index as usize);
            }
            index = entry.next;
        }
        None
    }

    /// Adds a key that isn't in the table.
    fn insert_new(&mut self, key: K, value: V) {
        let index = if self.free_count > 0 {
            let index = self.free_list;
            self.free_count -= 1;
            self.free_list = self.entries[index as usize].next;
            index
        } else {
            if self.entries.len() == self.buckets.len() {
                self.resize();
            }
            self.entries.push(Entry { next: END, key, value: None });
            (self.entries.len() - 1) as u32
        };
        let bucket = self.bucket(key);
        self.entries[index as usize] = Entry { next: self.buckets[bucket], key, value: Some(value) };
        self.buckets[bucket] = index;
    }

    fn resize(&mut self) {
        let size = if self.buckets.is_empty() { get_prime(0) } else { expand_prime(self.entries.len()) };
        self.buckets = vec![END; size];
        for index in 0..self.entries.len() {
            let bucket = self.bucket(self.entries[index].key);
            self.entries[index].next = std::mem::replace(&mut self.buckets[bucket], index as u32);
        }
    }

    fn remove(&mut self, key: K) -> Option<V> {
        if self.buckets.is_empty() {
            return None;
        }
        let bucket = self.bucket(key);
        let mut last = END;
        let mut index = self.buckets[bucket];
        while index != END {
            let entry = &self.entries[index as usize];
            let next = entry.next;
            if entry.key == key {
                if last == END {
                    self.buckets[bucket] = next;
                } else {
                    self.entries[last as usize].next = next;
                }
                let entry = &mut self.entries[index as usize];
                entry.next = self.free_list;
                self.free_list = index;
                self.free_count += 1;
                return entry.value.take();
            }
            last = index;
            index = next;
        }
        None
    }

    fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.entries.clear();
            self.buckets.fill(END);
            self.free_list = END;
            self.free_count = 0;
        }
    }

    fn iter(&self) -> impl Iterator<Item = (K, &V)> + '_ {
        self.entries.iter().filter_map(|entry| Some((entry.key, entry.value.as_ref()?)))
    }
}

/// `HashSet<T>`
#[derive(Debug)]
pub struct NetHashSet<T>(Table<T, ()>);

impl<T: NetKey> Default for NetHashSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// `new HashSet<T>(set)`: an exact copy, gaps included, unless the set is much smaller than its capacity.
impl<T: NetKey> Clone for NetHashSet<T> {
    fn clone(&self) -> Self {
        if self.is_empty() {
            return Self::new();
        }
        if expand_prime(self.len() + 1) >= self.0.buckets.len() {
            return Self(self.0.clone());
        }
        let mut copy = Self::with_capacity(self.len());
        copy.union_with(self.iter());
        copy
    }
}

impl<T: NetKey> NetHashSet<T> {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(Table::new(capacity))
    }

    /// `Add`: whether the item is new
    pub fn insert(&mut self, item: T) -> bool {
        let is_new = self.0.find(item).is_none();
        if is_new {
            self.0.insert_new(item, ());
        }
        is_new
    }

    pub fn remove(&mut self, item: T) -> bool {
        self.0.remove(item).is_some()
    }

    pub fn contains(&self, item: T) -> bool {
        self.0.find(item).is_some()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        self.0.iter().map(|(item, ())| item)
    }

    pub fn union_with(&mut self, items: impl IntoIterator<Item = T>) {
        for item in items {
            self.insert(item);
        }
    }
}

/// `Dictionary<K, V>`
#[derive(Debug)]
pub struct NetDictionary<K, V>(Table<K, V>);

impl<K: NetKey, V> Default for NetDictionary<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

/// `new Dictionary<K, V>(dictionary)`, which closes the gaps.
impl<K: NetKey, V: Clone> Clone for NetDictionary<K, V> {
    fn clone(&self) -> Self {
        let mut copy = Table::new(self.len());
        for (key, value) in self.iter() {
            copy.insert_new(key, value.clone());
        }
        Self(copy)
    }
}

impl<K: NetKey, V> NetDictionary<K, V> {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(Table::new(capacity))
    }

    /// `TryAdd`: whether the key is new
    pub fn try_add(&mut self, key: K, value: V) -> bool {
        let is_new = self.0.find(key).is_none();
        if is_new {
            self.0.insert_new(key, value);
        }
        is_new
    }

    /// `Add`, which throws if the key is there already
    pub fn add(&mut self, key: K, value: V) -> Result<()>
    where
        K: Display,
    {
        if self.try_add(key, value) {
            Ok(())
        } else {
            Err(Exception::duplicate_key(key))
        }
    }

    /// `dictionary[key] = value`
    pub fn set(&mut self, key: K, value: V) {
        match self.0.find(key) {
            Some(index) => self.0.entries[index].value = Some(value),
            None => self.0.insert_new(key, value),
        }
    }

    pub fn get(&self, key: K) -> Option<&V> {
        self.0.find(key).and_then(|index| self.0.entries[index].value.as_ref())
    }

    pub fn get_mut(&mut self, key: K) -> Option<&mut V> {
        self.0.find(key).and_then(|index| self.0.entries[index].value.as_mut())
    }

    pub fn remove(&mut self, key: K) -> Option<V> {
        self.0.remove(key)
    }

    pub fn contains_key(&self, key: K) -> bool {
        self.0.find(key).is_some()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (K, &V)> + '_ {
        self.0.iter()
    }

    /// The items in the order of [`iter`](Self::iter)
    pub fn into_entries(self) -> impl Iterator<Item = (K, V)> {
        self.0.entries.into_iter().filter_map(|entry| Some((entry.key, entry.value?)))
    }

    pub fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.0.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> + '_ {
        self.0.iter().map(|(_, value)| value)
    }
}
