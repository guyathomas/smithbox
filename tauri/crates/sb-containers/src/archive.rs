use crate::{
    bhd5::{Bhd5, FileHeader},
    crypto::{decrypt_rsa, RsaKey},
    keys, Game,
};
use memmap2::Mmap;
use sb_io::{Error, Result};
use std::{
    collections::HashMap,
    fs::File,
    path::{Path, PathBuf},
};

/// One of a PC game's archives: a header (`.bhd`) and the data of its files (`.bdt`).
#[derive(Debug)]
pub struct BinderArchive {
    bhd: Bhd5,
    bdt: Mmap,
    bhd_was_encrypted: bool,
    /// Bucket and position within it of the first file with each hash.
    hashes: HashMap<u64, (usize, usize)>,
}

impl BinderArchive {
    /// The archives of a game, relative to its folder and without extension. Empty for games without archives
    /// Smithbox can read.
    pub fn archive_names(game: Game) -> &'static [&'static str] {
        match game {
            Game::Ds1 | Game::Ds1r => &["dvdbnd0", "dvdbnd1", "dvdbnd2", "dvdbnd3"],
            Game::Ds2 | Game::Ds2s => &["GameDataEbl", "LqChrEbl", "LqMapEbl", "LqObjEbl", "LqPartsEbl"],
            Game::Ds3 => &["Data1", "Data2", "Data3", "Data4", "Data5", "DLC1", "DLC2"],
            Game::Sdt => &["Data1", "Data2", "Data3", "Data4", "Data5"],
            Game::Er => &["Data0", "Data1", "Data2", "Data3", "DLC", "sd/sd", "sd/sd_dlc02"],
            Game::Ac6 => &["Data0", "Data1", "Data2", "Data3", "sd/sd"],
            Game::Nr => &["data0", "data1", "data2", "data3", "dlc01", "sd/sd", "sd/sd_dlc01"],
            Game::Des | Game::Bb | Game::DbNt | Game::Db => &[],
        }
    }

    /// The archive headers that are in a game's folder.
    pub fn find_bhds(game_root: &Path, game: Game) -> Vec<PathBuf> {
        let extension = if game == Game::Ds1 { "bhd5" } else { "bhd" };
        Self::archive_names(game)
            .iter()
            .map(|name| game_root.join(format!("{name}.{extension}")))
            .filter(|path| path.is_file())
            .collect()
    }

    pub fn is_bhd_encrypted(bhd: &[u8]) -> bool {
        !bhd.starts_with(b"BHD5")
    }

    /// Decrypts a header read from the given path, which decides the key. Slow: up to several seconds for the largest.
    pub fn decrypt_bhd(encrypted: &[u8], bhd_path: &Path, game: Game) -> Result<Vec<u8>> {
        decrypt_rsa(encrypted, &RsaKey::from_pem(&keys::archive_key(bhd_path, game)?)?)
    }

    /// Opens an archive, decrypting the header if necessary.
    pub fn open(bhd_path: &Path, bdt_path: &Path, game: Game) -> Result<Self> {
        let bhd_game =
            game.bhd_game().ok_or_else(|| Error::unsupported(format!("{game:?} has no archives of this kind.")))?;
        let bhd = std::fs::read(bhd_path)?;
        if Self::is_bhd_encrypted(&bhd) {
            let bhd = Bhd5::read(&Self::decrypt_bhd(&bhd, bhd_path, game)?, bhd_game)?;
            Self::new(bhd, &File::open(bdt_path)?, true)
        } else {
            Self::new(Bhd5::read(&bhd, bhd_game)?, &File::open(bdt_path)?, false)
        }
    }

    pub fn new(bhd: Bhd5, bdt: &File, bhd_was_encrypted: bool) -> Result<Self> {
        if bdt.metadata()?.len() == 0 {
            return Err(Error::invalid_data("The archive's data file is empty."));
        }
        // SAFETY: archives are gigabytes, so they can't be read into memory. Smithbox never writes to them, and unpacking
        // or updating the game while it is open isn't supported
        let bdt = unsafe { Mmap::map(bdt)? };
        let mut hashes = HashMap::with_capacity(bhd.buckets.iter().map(Vec::len).sum());
        for (i, bucket) in bhd.buckets.iter().enumerate() {
            for (j, file) in bucket.iter().enumerate() {
                hashes.entry(file.file_name_hash).or_insert((i, j));
            }
        }
        Ok(Self { bhd, bdt, bhd_was_encrypted, hashes })
    }

    pub fn bhd(&self) -> &Bhd5 {
        &self.bhd
    }

    pub fn bhd_was_encrypted(&self) -> bool {
        self.bhd_was_encrypted
    }

    pub fn files(&self) -> impl Iterator<Item = &FileHeader> {
        self.bhd.buckets.iter().flatten()
    }

    pub fn file_from_hash(&self, hash: u64) -> Option<&FileHeader> {
        self.hashes.get(&hash).map(|&(bucket, index)| &self.bhd.buckets[bucket][index])
    }

    /// Reads and decrypts a file. Can be called from several threads.
    pub fn read_file(&self, file: &FileHeader) -> Result<Vec<u8>> {
        file.read_file(&self.bdt)
    }

    /// Reads and decrypts a part of a file.
    pub fn read_part(&self, file: &FileHeader, offset: usize, length: usize) -> Result<Vec<u8>> {
        file.read_part(&self.bdt, offset, length)
    }

    /// The file's data as it is, encrypted or not.
    pub fn stored_bytes(&self, file: &FileHeader) -> Result<&[u8]> {
        file.stored_bytes(&self.bdt)
    }
}
