use crate::util::{count, len32};
use sb_containers::{DcxType, ReadOptions};
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// A list of files to preload when the player enters a map, used from BB onwards. Extension: .entryfilelist
///
/// Files named e{ID} belong to the SpawnPoint region with that entity ID, and e{map}999 to the map itself. The entries
/// form a hash table: each string is kept in the bucket of its hash, and `struct1s` gives the extent of each bucket.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enfl {
    /// The buckets of the hash table, which are rebuilt when the file is written.
    pub struct1s: Vec<EnflBucket>,
    /// The hash of each string, in the same order as `strings`.
    pub struct2s: Vec<EnflEntry>,
    /// The paths of the files to load, written as device:/path.
    pub strings: Vec<String>,
}

/// A run of entries whose hashes belong together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnflBucket {
    /// The number of entries.
    pub step: i16,
    /// The index of the first entry.
    pub index: i16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnflEntry {
    /// The low 32 bits are a hash of the string, the same in every file, which picks its bucket. The high bits differ
    /// between files for the same string and look like an offset; they aren't understood.
    pub unk1: i64,
}

impl EnflEntry {
    fn bucket(self, bucket_count: usize) -> usize {
        self.unk1 as u32 as usize % bucket_count
    }
}

impl SoulsFile for Enfl {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 4 && br.get_ascii_len(0, 4)? == "ENFL")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["ENFL"])?;
        br.assert_i32(&[0x10415])?; // Probably 4 bytes
        let compressed_size = br.read_i32()?;
        br.read_i32()?; // Uncompressed size
        let ignore_asserts = br.ignore_asserts;
        let options = ReadOptions { ignore_asserts, dcx_fallback: ignore_asserts.then_some(DcxType::Zlib) };
        let (data, dcx_type) = sb_containers::decompress_with(br.read_bytes(count(compressed_size)?)?, &options)?;
        if dcx_type != DcxType::Zlib {
            return Err(Error::invalid_data(format!(
                "ENFL compression is expected to be zlib, but it was {dcx_type:?}"
            )));
        }

        let br = &mut Reader::new(false, &data);
        br.ignore_asserts = ignore_asserts;
        br.assert_i32(&[0])?;
        let bucket_count = count(br.read_i32()?)?;
        let entry_count = count(br.read_i32()?)?;
        br.assert_i32(&[0])?;

        let read_bucket = |_| Ok(EnflBucket { step: br.read_i16()?, index: br.read_i16()? });
        let struct1s = (0..bucket_count).map(read_bucket).collect::<Result<_>>()?;
        br.pad(0x10)?;
        let struct2s = br.read_i64s(entry_count)?.into_iter().map(|unk1| EnflEntry { unk1 }).collect();
        br.pad(0x10)?;
        br.assert_i16(&[0])?;
        let strings = (0..entry_count).map(|_| br.read_utf16()).collect::<Result<_>>()?;
        Ok(Self { struct1s, struct2s, strings })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let mut table = self.clone();
        table.rebuild_hash_table()?;

        let mut data = Writer::new(false);
        data.write_i32(0);
        data.write_i32(len32(&table.struct1s)?);
        data.write_i32(len32(&table.struct2s)?);
        data.write_i32(0);
        for bucket in &table.struct1s {
            data.write_i16s(&[bucket.step, bucket.index]);
        }
        data.pad(0x10)?;
        for entry in &table.struct2s {
            data.write_i64(entry.unk1);
        }
        data.pad(0x10)?;
        data.write_i16(0);
        for string in &table.strings {
            data.write_utf16(string, true);
        }
        data.pad(0x10)?;
        let data = data.finish()?;
        let compressed = sb_containers::compress(&data, DcxType::Zlib)?;

        bw.big_endian = false;
        bw.write_ascii("ENFL", false);
        bw.write_i32(0x10415);
        bw.write_i32(len32(&compressed)?);
        bw.write_i32(len32(&data)?);
        bw.write_bytes(&compressed);
        bw.pad(0x10)?;
        Ok(())
    }
}

impl Enfl {
    /// Sorts the entries into the buckets of their hashes and rebuilds the buckets to match. Entries keep their order
    /// within a bucket, so an unchanged file is written as it was read.
    pub fn rebuild_hash_table(&mut self) -> Result<()> {
        if self.struct2s.len() != self.strings.len() {
            return Err(Error::invalid_operation(format!(
                "There are {} hashes for {} strings",
                self.struct2s.len(),
                self.strings.len()
            )));
        }
        // The table keeps its size while the entries fit, as the game's files do
        let bucket_count = if self.strings.len() < self.struct1s.len() {
            self.struct1s.len()
        } else {
            Self::bucket_count(self.strings.len())
        };

        let mut entries: Vec<_> = self.struct2s.iter().copied().zip(std::mem::take(&mut self.strings)).collect();
        entries.sort_by_key(|(entry, _)| entry.bucket(bucket_count));
        (self.struct2s, self.strings) = entries.into_iter().unzip();

        self.struct1s.clear();
        let mut index = 0;
        for bucket in 0..bucket_count {
            let start = index;
            while self.struct2s.get(index).is_some_and(|entry| entry.bucket(bucket_count) == bucket) {
                index += 1;
            }
            self.struct1s.push(EnflBucket { step: (index - start) as i16, index: start as i16 });
        }
        Ok(())
    }

    /// The size of the hash table for the number of entries: the smallest size above it, where the sizes are the
    /// largest primes within 256, 512, 1024, 2048 and each multiple of 1024 after it (251, 509, 1021, 2039, 3067,
    /// 4093...). This matches every file of DS3 and SDT.
    pub fn bucket_count(entry_count: usize) -> usize {
        let is_prime = |n: usize| (2..).take_while(|i| i * i <= n).all(|i| !n.is_multiple_of(i));
        let mut capacity = 256;
        loop {
            let size = (2..=capacity).rev().find(|&n| is_prime(n)).unwrap_or(2);
            if size > entry_count {
                return size;
            }
            capacity = if capacity < 2048 { capacity * 2 } else { capacity + 1024 };
        }
    }
}
