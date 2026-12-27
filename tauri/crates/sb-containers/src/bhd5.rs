//! BHD5, the header of the archives all of a PC game's files are packed in. The files themselves are in a BDT.

use crate::crypto::decrypt_aes_ecb_in_place;
use sb_io::{encoding, Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// The layout of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Game {
    /// Dark Souls 1, both PC and console versions.
    DarkSouls1,
    /// Dark Souls 2 and Scholar of the First Sin on PC.
    DarkSouls2,
    /// Dark Souls 3 and Sekiro on PC.
    DarkSouls3,
    /// Elden Ring and later on PC.
    EldenRing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bhd5 {
    pub format: Game,
    pub big_endian: bool,
    /// Unknown; possibly whether crypto is allowed? Offsets are present regardless.
    pub unk05: bool,
    /// A salt used to calculate SHA hashes for file data. Not in Dark Souls 1.
    pub salt: String,
    /// The files, grouped by the remainder of their hash for faster lookup.
    pub buckets: Vec<Vec<FileHeader>>,
}

/// Where a file is in the BDT.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHeader {
    /// Hash of the full path, as [`crate::BhdDictionary::compute_hash`] makes it.
    pub file_name_hash: u64,
    /// Size of the data in the BDT.
    pub padded_file_size: i32,
    /// Size after decryption, or -1 in the games before Dark Souls 3.
    pub unpadded_file_size: i64,
    pub file_offset: i64,
    pub sha_hash: Option<ShaHash>,
    pub aes_key: Option<AesKey>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaHash {
    /// Salted SHA hash.
    pub hash: [u8; 32],
    /// The parts of the file that are hashed.
    pub ranges: Vec<Range>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AesKey {
    pub key: [u8; 16],
    /// The parts of the file that are encrypted.
    pub ranges: Vec<Range>,
}

/// A part of a file. Both offsets are -1 when it is unused.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub start_offset: i64,
    /// Exclusive
    pub end_offset: i64,
}

impl Bhd5 {
    /// Creates an empty header. As in SoulsFormats it is little-endian unless changed.
    pub fn new(game: Game) -> Self {
        Self { format: game, big_endian: false, unk05: false, salt: String::new(), buckets: Vec::new() }
    }

    /// Reads a header, which must be decrypted already if the game encrypts it.
    pub fn read(data: &[u8], game: Game) -> Result<Self> {
        Self::read_from(&mut Reader::new(false, data), game)
    }

    pub fn read_from(br: &mut Reader, game: Game) -> Result<Self> {
        br.assert_ascii(&["BHD5"])?;
        let big_endian = br.assert_i8(&[0, -1])? == 0;
        br.big_endian = big_endian;
        let unk05 = br.read_bool()?;
        br.assert_u8(&[0])?;
        br.assert_u8(&[0])?;
        br.assert_i32(&[1])?;
        br.read_i32()?; // File size
        let bucket_count = br.read_i32()?;
        let buckets_offset = br.read_i32()?;

        let mut salt = String::new();
        if game >= Game::DarkSouls2 {
            let length = read_count(br)?;
            salt = br.read_ascii_len(length)?;
        }

        br.set_position(buckets_offset.into());
        let mut buckets = Vec::new();
        for _ in 0..checked_count(bucket_count)? {
            let count = read_count(br)?;
            let offset = br.read_i32()?;
            let bucket = br.at(offset.into(), |br| (0..count).map(|_| FileHeader::read(br, game)).collect())?;
            buckets.push(bucket);
        }
        Ok(Self { format: game, big_endian, unk05, salt, buckets })
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let game = self.format;
        let mut bw = Writer::new(self.big_endian);
        bw.write_ascii("BHD5", false);
        bw.write_i8(if self.big_endian { 0 } else { -1 });
        bw.write_bool(self.unk05);
        bw.write_u8(0);
        bw.write_u8(0);
        bw.write_i32(1);
        bw.reserve_i32("FileSize")?;
        bw.write_i32(size_i32(self.buckets.len())?);
        bw.reserve_i32("BucketsOffset")?;

        if game >= Game::DarkSouls2 {
            let salt = encoding::encode_ascii(&self.salt);
            bw.write_i32(size_i32(salt.len())?);
            bw.write_bytes(&salt);
        }

        bw.fill_i32("BucketsOffset", offset_i32(&bw)?)?;
        for (i, bucket) in self.buckets.iter().enumerate() {
            bw.write_i32(size_i32(bucket.len())?);
            bw.reserve_i32(format!("FileHeadersOffset{i}"))?;
        }
        for (i, bucket) in self.buckets.iter().enumerate() {
            bw.fill_i32(format!("FileHeadersOffset{i}"), offset_i32(&bw)?)?;
            for (j, file) in bucket.iter().enumerate() {
                file.write(&mut bw, game, &format!("{i}:{j}"))?;
            }
        }
        if game >= Game::DarkSouls2 {
            for (i, bucket) in self.buckets.iter().enumerate() {
                for (j, file) in bucket.iter().enumerate() {
                    file.write_hash_and_key(&mut bw, &format!("{i}:{j}"))?;
                }
            }
        }

        bw.fill_i32("FileSize", offset_i32(&bw)?)?;
        bw.finish()
    }
}

impl FileHeader {
    fn read(br: &mut Reader, game: Game) -> Result<Self> {
        let mut file = Self { unpadded_file_size: -1, ..Self::default() };
        let mut sha_hash_offset = 0;
        let mut aes_key_offset = 0;

        if game >= Game::EldenRing {
            file.file_name_hash = br.read_u64()?;
            file.padded_file_size = br.read_i32()?;
            file.unpadded_file_size = br.read_i32()?.into();
            file.file_offset = br.read_i64()?;
            sha_hash_offset = br.read_i64()?;
            aes_key_offset = br.read_i64()?;
        } else {
            file.file_name_hash = br.read_u32()?.into();
            file.padded_file_size = br.read_i32()?;
            file.file_offset = br.read_i64()?;
            if game >= Game::DarkSouls2 {
                sha_hash_offset = br.read_i64()?;
                aes_key_offset = br.read_i64()?;
            }
            if game >= Game::DarkSouls3 {
                file.unpadded_file_size = br.read_i64()?;
            }
        }

        if sha_hash_offset != 0 {
            file.sha_hash =
                Some(br.at(sha_hash_offset, |br| Ok(ShaHash { hash: read_array(br)?, ranges: read_ranges(br)? }))?);
        }
        if aes_key_offset != 0 {
            file.aes_key =
                Some(br.at(aes_key_offset, |br| Ok(AesKey { key: read_array(br)?, ranges: read_ranges(br)? }))?);
        }
        Ok(file)
    }

    fn write(&self, bw: &mut Writer, game: Game, index: &str) -> Result<()> {
        if game >= Game::EldenRing {
            bw.write_u64(self.file_name_hash);
            bw.write_i32(self.padded_file_size);
            bw.write_i32(self.unpadded_file_size as i32);
            bw.write_i64(self.file_offset);
            // SoulsFormats writes these two the other way round than it reads them, so an Elden Ring header with
            // hashes or keys can't be read back. Kept as it is: nothing in Smithbox writes these headers
            bw.reserve_i64(format!("AESKeyOffset{index}"))?;
            bw.reserve_i64(format!("SHAHashOffset{index}"))
        } else {
            bw.write_u32(self.file_name_hash as u32);
            bw.write_i32(self.padded_file_size);
            bw.write_i64(self.file_offset);
            if game >= Game::DarkSouls2 {
                bw.reserve_i64(format!("SHAHashOffset{index}"))?;
                bw.reserve_i64(format!("AESKeyOffset{index}"))?;
            }
            if game >= Game::DarkSouls3 {
                bw.write_i64(self.unpadded_file_size);
            }
            Ok(())
        }
    }

    fn write_hash_and_key(&self, bw: &mut Writer, index: &str) -> Result<()> {
        bw.fill_i64(format!("SHAHashOffset{index}"), if self.sha_hash.is_some() { bw.position() } else { 0 })?;
        if let Some(sha_hash) = &self.sha_hash {
            bw.write_bytes(&sha_hash.hash);
            write_ranges(bw, &sha_hash.ranges)?;
        }
        bw.fill_i64(format!("AESKeyOffset{index}"), if self.aes_key.is_some() { bw.position() } else { 0 })?;
        if let Some(aes_key) = &self.aes_key {
            bw.write_bytes(&aes_key.key);
            write_ranges(bw, &aes_key.ranges)?;
        }
        Ok(())
    }

    /// The file's data in the BDT as it is, encrypted or not.
    pub fn stored_bytes<'a>(&self, bdt: &'a [u8]) -> Result<&'a [u8]> {
        Reader::new(false, bdt).get_bytes(self.file_offset, checked_count(self.padded_file_size)?)
    }

    /// Reads the file from the BDT and decrypts it if necessary. The padding of encrypted files stays in the result.
    pub fn read_file(&self, bdt: &[u8]) -> Result<Vec<u8>> {
        let mut data = self.stored_bytes(bdt)?.to_vec();
        if let Some(aes_key) = &self.aes_key {
            aes_key.decrypt(&mut data)?;
        }
        Ok(data)
    }

    /// Reads a part of the file and decrypts what of it is encrypted, for files that are too large to be read whole.
    pub fn read_part(&self, bdt: &[u8], offset: usize, length: usize) -> Result<Vec<u8>> {
        let data = self.stored_bytes(bdt)?;
        let end = offset.checked_add(length).filter(|end| *end <= data.len()).ok_or_else(|| {
            Error::invalid_data(format!("The part at 0x{offset:X} of 0x{length:X} bytes is outside the file."))
        })?;
        let mut part = data[offset..end].to_vec();
        if let Some(aes_key) = &self.aes_key {
            aes_key.decrypt_part(data, offset, &mut part)?;
        }
        Ok(part)
    }
}

impl AesKey {
    /// Puts what is encrypted of the file into a part of it that begins at `offset`, decrypted.
    fn decrypt_part(&self, data: &[u8], offset: usize, part: &mut [u8]) -> Result<()> {
        const BLOCK: usize = 16;
        let end = offset + part.len();
        for range in &self.ranges {
            // A range that isn't used has -1 for both
            let (Ok(first), Ok(last)) = (usize::try_from(range.start_offset), usize::try_from(range.end_offset)) else {
                continue;
            };
            let (from, to) = (first.max(offset), last.min(end));
            if from >= to {
                continue;
            }
            // Each block is encrypted for itself, so those that the part touches are enough
            let start = from - (from - first) % BLOCK;
            let stop = (first + (to - first).next_multiple_of(BLOCK)).min(last);
            let mut blocks = data
                .get(start..stop)
                .ok_or_else(|| Error::invalid_data(format!("The encrypted part to 0x{last:X} is outside the file.")))?
                .to_vec();
            decrypt_aes_ecb_in_place(&mut blocks, &self.key)?;
            part[from - offset..to - offset].copy_from_slice(&blocks[from - start..to - start]);
        }
        Ok(())
    }

    /// Decrypts a file's data in place.
    pub fn decrypt(&self, data: &mut [u8]) -> Result<()> {
        let used = |r: &&Range| r.start_offset != -1 && r.end_offset != -1 && r.start_offset != r.end_offset;
        for range in self.ranges.iter().filter(used) {
            let part = usize::try_from(range.start_offset)
                .ok()
                .zip(usize::try_from(range.end_offset).ok())
                .and_then(|(start, end)| data.get_mut(start..end))
                .ok_or_else(|| {
                    Error::invalid_data(format!(
                        "The encrypted part from 0x{:X} to 0x{:X} is outside the file.",
                        range.start_offset, range.end_offset
                    ))
                })?;
            decrypt_aes_ecb_in_place(part, &self.key)?;
        }
        Ok(())
    }
}

fn read_array<const N: usize>(br: &mut Reader) -> Result<[u8; N]> {
    let mut array = [0; N];
    array.copy_from_slice(br.read_bytes(N)?);
    Ok(array)
}

fn read_ranges(br: &mut Reader) -> Result<Vec<Range>> {
    (0..read_count(br)?).map(|_| Ok(Range { start_offset: br.read_i64()?, end_offset: br.read_i64()? })).collect()
}

fn write_ranges(bw: &mut Writer, ranges: &[Range]) -> Result<()> {
    bw.write_i32(size_i32(ranges.len())?);
    for range in ranges {
        bw.write_i64(range.start_offset);
        bw.write_i64(range.end_offset);
    }
    Ok(())
}

fn read_count(br: &mut Reader) -> Result<usize> {
    checked_count(br.read_i32()?)
}

fn checked_count(count: i32) -> Result<usize> {
    usize::try_from(count).map_err(|_| Error::invalid_data(format!("Unexpected negative size in BHD5: {count}")))
}

fn size_i32(size: usize) -> Result<i32> {
    i32::try_from(size).map_err(|_| Error::invalid_operation("The BHD5 is too large."))
}

fn offset_i32(bw: &Writer) -> Result<i32> {
    size_i32(bw.position() as usize)
}
