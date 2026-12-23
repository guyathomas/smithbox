//! Names for sounds and banks: `SoundNames.cs`.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use sb_contract::{InFile, Result};
use sb_project::project_model::{AliasType, Aliases};
use sb_settings::Assets;
use sb_sound::{bank_alias, file_stem, BankAlias, SoundId, WwiseBank};

/// The names behind the numbers in Wwise banks. They are those of Elden Ring's Wwise project; the later games have many of
/// the same numbers.
#[derive(Debug, Default)]
pub struct WwiseNames {
    events: HashMap<u32, String>,
    media: HashMap<u32, String>,
}

impl WwiseNames {
    /// Reads `Assets/SOUND/Wwise`. A list that isn't there is empty.
    pub fn load() -> Result<Self> {
        let folder = Assets::path("SOUND/Wwise");
        let mut names = Self::default();
        for name in lines(&read(&folder.join("Events.txt"))?) {
            names.events.entry(WwiseBank::hash(name)).or_insert_with(|| name.to_owned());
        }
        for line in lines(&read(&folder.join("Media.txt"))?) {
            let Some((id, file)) = line.split_once('\t') else { continue };
            if let Ok(id) = id.trim().parse() {
                names.media.entry(id).or_insert_with(|| file.to_owned());
            }
        }
        Ok(names)
    }

    /// `Play_c800001000`
    pub fn event(&self, id: u32) -> Option<&str> {
        self.events.get(&id).map(String::as_str)
    }

    /// `c325006008_01`
    pub fn media(&self, id: u32) -> Option<&str> {
        self.media_file(id).map(file_stem)
    }

    /// The file it was made from: `cs_c3250\c325006008_01.wav`.
    pub fn media_file(&self, id: u32) -> Option<&str> {
        self.media.get(&id).map(String::as_str)
    }
}

fn read(path: &Path) -> Result<String> {
    match fs::read(path) {
        Ok(data) => Ok(String::from_utf8_lossy(&data).into_owned()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).in_file(path),
    }
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.trim_start_matches('\u{FEFF}').lines().filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// The character, asset or map that a bank is for.
pub fn name_of_bank<'a>(aliases: &'a Aliases, bank: &str) -> Option<&'a str> {
    match bank_alias(bank)? {
        BankAlias::Character(id) => aliases.name(AliasType::Characters, &id),
        BankAlias::Asset(id) => aliases.name(AliasType::Assets, &id),
        BankAlias::Map { exact_id, prefix } => {
            let maps = aliases.list(AliasType::MapNames);
            let starts = |id: &str| id.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(&prefix));
            let found = maps.iter().find(|map| map.id == exact_id).or_else(|| maps.iter().find(|map| starts(&map.id)));
            found.map(|map| map.name.as_str()).filter(|name| !name.is_empty())
        }
    }
}

/// The name the user or the app's list gave a sound.
pub fn name_of_sound(aliases: &Aliases, id: SoundId) -> Option<&str> {
    aliases.name(AliasType::Sounds, &id.to_string())
}
