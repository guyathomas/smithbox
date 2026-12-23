use super::text;
use indexmap::IndexMap;
use std::collections::BTreeMap;

const HEADER_SIZE: usize = 32;

/// A table of Dark Souls II with a record for each effect: `sfxParameter.sfxparam` and `sfxDebugParameter.sfxparam`.
///
/// The game doesn't need them all: some effects have no record, and some records no effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectTable {
    header: [u8; HEADER_SIZE],
    record_size: usize,
    /// By the id of the effect, which is also in the first four bytes.
    records: BTreeMap<i32, Vec<u8>>,
}

impl EffectTable {
    /// Whether a file in a binder is one, by its name.
    pub fn is_table(name: &str) -> bool {
        text::ends_with(name, ".sfxparam")
    }

    /// None if it isn't one of the two known tables, is damaged, or has two records for an effect.
    pub fn read(data: &[u8]) -> Option<Self> {
        let header: [u8; HEADER_SIZE] = data.get(..HEADER_SIZE)?.try_into().ok()?;
        let record_size = match &header[..4] {
            b"sfxp" => 64,
            b"sfxd" => 8,
            _ => return None,
        };
        let number = |at: usize| i32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
        let count = usize::try_from(number(8)).ok()?;
        let body = &data[HEADER_SIZE..];
        if number(12) != HEADER_SIZE as i32 || Some(body.len()) != count.checked_mul(record_size) {
            return None;
        }
        let mut records = BTreeMap::new();
        for record in body.chunks_exact(record_size) {
            if records.insert(record_id(record), record.to_vec()).is_some() {
                return None;
            }
        }
        Some(Self { header, record_size, records })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut data = self.header.to_vec();
        data[8..12].copy_from_slice(&(self.records.len() as i32).to_le_bytes());
        self.records.values().for_each(|record| data.extend_from_slice(record));
        data
    }

    /// The bytes of each record.
    pub fn record_size(&self) -> usize {
        self.record_size
    }

    pub fn records(&self) -> &BTreeMap<i32, Vec<u8>> {
        &self.records
    }

    /// The record that most effects have, but for the id in it. All zero in an empty table.
    pub fn commonest(&self) -> Vec<u8> {
        let mut counts: IndexMap<&[u8], (usize, &Vec<u8>)> = IndexMap::new();
        for record in self.records.values() {
            counts.entry(&record[4..]).or_insert((0, record)).0 += 1;
        }
        // The first one of those that are equally common
        let best = counts.values().rev().max_by_key(|(count, _)| *count);
        best.map_or_else(|| vec![0; self.record_size], |(_, record)| (*record).clone())
    }

    /// Gives an effect a copy of this record, unless it has one or the record is of another size. Tells whether it did.
    pub fn add(&mut self, id: i32, record: &[u8]) -> bool {
        if self.records.contains_key(&id) || record.len() != self.record_size {
            return false;
        }
        let mut record = record.to_vec();
        record[..4].copy_from_slice(&id.to_le_bytes());
        self.records.insert(id, record);
        true
    }

    pub fn remove(&mut self, id: i32) -> Option<Vec<u8>> {
        self.records.remove(&id)
    }
}

fn record_id(record: &[u8]) -> i32 {
    i32::from_le_bytes([record[0], record[1], record[2], record[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(records: &[(i32, u32)]) -> Vec<u8> {
        let mut data = b"sfxd\x01\0\0\0".to_vec();
        data.extend((records.len() as i32).to_le_bytes());
        data.extend(32i32.to_le_bytes());
        data.resize(HEADER_SIZE, 0);
        for (id, value) in records {
            data.extend(id.to_le_bytes());
            data.extend(value.to_le_bytes());
        }
        data
    }

    #[test]
    fn a_record_is_added_removed_and_put_back() {
        let data = table(&[(1, 5), (2, 6), (4, 6)]);
        let mut read = EffectTable::read(&data).unwrap();
        assert_eq!(read.to_bytes(), data);
        assert_eq!(read.commonest()[4..], 6u32.to_le_bytes());
        let removed = read.remove(1).unwrap();
        assert!(read.remove(1).is_none());
        assert!(read.add(3, &removed) && !read.add(3, &removed) && !read.add(5, &removed[..7]));
        assert_eq!(read.to_bytes(), table(&[(2, 6), (3, 5), (4, 6)]));
    }

    #[test]
    fn what_is_no_table_is_none() {
        let data = table(&[(1, 5), (2, 6)]);
        for length in 0..data.len() {
            assert!(EffectTable::read(&data[..length]).is_none(), "{length}");
        }
        assert!(EffectTable::read(&table(&[(1, 5), (1, 6)])).is_none());
        for (at, value) in [(0, b'x'), (8, 3), (11, 0x80), (12, 31)] {
            let mut data = data.clone();
            data[at] = value;
            assert!(EffectTable::read(&data).is_none(), "{at}");
        }
        assert_eq!(EffectTable::read(&table(&[])).unwrap().commonest(), [0; 8]);
    }
}
