use crate::bank::continue_hash;
use crate::WwiseBank;
use indexmap::{IndexMap, IndexSet};
use regex::Regex;
use sb_io::encoding::to_lower_invariant;
use serde::Serialize;
use std::collections::HashSet;
use std::fmt::{self, Display, Formatter};
use std::sync::LazyLock;

/// A sound as params and animation events have it: a type and a number. In the name of a sample, wem or event the number has
/// up to 10 digits (`Play_s000806100` is type s, 806100).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct SoundId {
    pub kind: char,
    pub number: u64,
}

/// What a bank belongs to, for the name shown with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum BankAlias {
    /// Such as `c2010`.
    Character(String),
    /// Such as `aeg027_002`.
    Asset(String),
    Map {
        /// The ID with 00 for the parts the bank's name doesn't have, such as `m10_00_00_00`.
        exact_id: String,
        /// What the IDs of all its maps start with, such as `m10_`.
        prefix: String,
    },
}

/// The names of events whose IDs were the hash of a name that follows the rules.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventNameMatches {
    pub names: IndexMap<u32, String>,
    /// The events whose name is only a guess: some of the many names that are tried have the hash of another by chance.
    pub guessed: IndexSet<u32>,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the pattern is right")
}

// As in C#, a line feed at the end is let through and \d is any digit (in C# only those up to U+FFFF)

/// A letter and 6 to 10 digits, then letters (b, dummy) or anything after an underscore (_01, _stereo). Shorter numbers are
/// characters (c3471_attack_swing).
static SOUND_ID: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?i-u:(?:(?:Play|Stop)_)?([a-z])([0-9]{6,10})(?:[a-z]+|_[a-z0-9_]*)?)\n?$"));
static CHARACTER: LazyLock<Regex> = LazyLock::new(|| regex(r"^c(\d{4})\n?$"));
static ASSET: LazyLock<Regex> = LazyLock::new(|| regex(r"^aeg\d{3}_\d{3}\n?$"));
static MAP: LazyLock<Regex> = LazyLock::new(|| regex(r"^m(\d{2})(?:_(\d{2}))?(?:_(\d{2}))?(?:_(\d{2}))?\n?$"));
static CUTSCENE: LazyLock<Regex> = LazyLock::new(|| regex(r"^s(\d{2})_(\d{2})_\d{4}\n?$"));
static CHARACTER_BANK: LazyLock<Regex> = LazyLock::new(|| regex(r"^(?:cs_)?c(\d{4})\n?$"));
static VOICE_BANK: LazyLock<Regex> = LazyLock::new(|| regex(r"^vc(\d{3})\n?$"));

const BANK_PREFIXES: [&str; 6] = ["cs_", "fdp_", "frpg2_", "frpg_", "sprj_", "fdlc_"];

impl SoundId {
    /// The name FMOD's events have, such as `c107001001`.
    pub fn name(&self) -> String {
        format!("{}{:09}", self.kind, self.number)
    }
}

impl Display for SoundId {
    /// The number, as params have it.
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        self.number.fmt(f)
    }
}

/// The name of a sample or source file without its folder (after `/` or `\\`) and extension. Names of samples and what
/// refers to them are compared by it.
pub fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The sound a sample, wem or event is, from its name.
pub fn parse_sound_id(name: &str) -> Option<SoundId> {
    let stem = name.len().checked_sub(4).and_then(|end| name.split_at_checked(end));
    let name = stem.filter(|(_, extension)| extension.eq_ignore_ascii_case(".wav")).map_or(name, |(stem, _)| stem);
    let groups = SOUND_ID.captures(name)?;
    let kind = groups[1].chars().next()?.to_ascii_lowercase();
    Some(SoundId { kind, number: groups[2].parse().ok()? })
}

/// What a bank belongs to, from its name: cs_c2010 and fdp_c1070 to a character, aeg027_002 to an asset, and cs_m10, fdp_m30
/// and s10_00_0030 to maps.
pub fn bank_alias(bank_name: &str) -> Option<BankAlias> {
    let without = |prefix: &&str| {
        let (start, stem) = bank_name.split_at_checked(prefix.len())?;
        start.eq_ignore_ascii_case(prefix).then_some(stem)
    };
    let stem = to_lower_invariant(BANK_PREFIXES.iter().find_map(without).unwrap_or(bank_name));

    if let Some(groups) = CHARACTER.captures(&stem) {
        return Some(BankAlias::Character(format!("c{}", &groups[1])));
    }
    if ASSET.is_match(&stem) {
        return Some(BankAlias::Asset(stem));
    }
    let groups = MAP.captures(&stem).or_else(|| CUTSCENE.captures(&stem))?;
    let mut exact_id = format!("m{}", &groups[1]);
    let mut prefix = format!("m{}_", &groups[1]);
    for i in 2..=4 {
        let part = groups.get(i).map(|part| part.as_str());
        exact_id += &format!("_{}", part.unwrap_or("00"));
        // The last part ends the ID
        prefix += &part.map_or_else(String::new, |part| format!("{part}{}", if i < 4 { "_" } else { "" }));
    }
    Some(BankAlias::Map { exact_id, prefix })
}

/// The name of the Wwise event that starts (`Play`) or ends (`Stop`) a sound, such as `Play_s000806100`.
pub fn event_name(prefix: &str, id: SoundId) -> String {
    format!("{prefix}_{}", id.name())
}

/// Finds the names of a bank's events that no list has a name for, by trying names.
///
/// The sounds are those the bank's own wems are named by. Then all numbers are tried that a character's bank (cs_cXXXX) or a
/// voice bank (vcXXX) can have; those that match are guessed.
pub fn match_event_names(unnamed: &HashSet<u32>, sounds: &[SoundId], bank_name: &str) -> EventNameMatches {
    let mut found = EventNameMatches::default();
    for &id in sounds {
        for prefix in ["Play", "Stop"] {
            let name = event_name(prefix, id);
            let hash = WwiseBank::hash(&name);
            if unnamed.contains(&hash) {
                found.names.entry(hash).or_insert(name);
            }
        }
    }

    let stem = to_lower_invariant(bank_name);
    let (start, digits) = if let Some(groups) = CHARACTER_BANK.captures(&stem) {
        (format!("c{}", &groups[1]), 5)
    } else if let Some(groups) = VOICE_BANK.captures(&stem) {
        (format!("v{}", &groups[1]), 6)
    } else {
        return found;
    };
    if found.names.len() == unnamed.len() {
        return found;
    }
    for prefix in ["Play_", "Stop_"] {
        // The hash of the start is the same for all of them
        let start = format!("{prefix}{start}");
        let start_hash = WwiseBank::hash(&start);
        let mut number = vec![b'0'; digits];
        for n in 0..10u32.pow(digits as u32) {
            let mut rest = n;
            for digit in number.iter_mut().rev() {
                *digit = b'0' + (rest % 10) as u8;
                rest /= 10;
            }
            let hash = continue_hash(start_hash, &number);
            if unnamed.contains(&hash) && !found.names.contains_key(&hash) {
                found.names.insert(hash, format!("{start}{n:0digits$}"));
                found.guessed.insert(hash);
            }
        }
    }
    found
}
