//! Which bank has an event, without a look into every bank: `SoundIndex.cs`.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{AliasType, Aliases};
use sb_sound::{event_name, parse_sound_id, FevFile, SoundBanksInfo, SoundId, WwiseBank};

use super::files::{named, upper, BankKind, SoundFiles};

/// The events of all banks. Banks are places in `SoundFiles::banks`.
pub(super) enum SoundIndex {
    /// By the hash of its name.
    Wwise(IndexMap<u32, Vec<usize>>),
    /// By its name in lower case.
    Fmod(IndexMap<String, Vec<usize>>),
}

/// An event that was found, and a bank that has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundMatch {
    pub bank: usize,
    /// `Play_s000806100`, or `c107001001` in the FMOD games.
    pub event: String,
    pub sound_id: Option<SoundId>,
}

/// The letters that names of sounds begin with. Params and animations have only the number.
const LETTERS: &str = "abcdefgimopsvwxyz";

impl SoundFiles {
    /// Resolve the numeric ID from a Time Act or cutscene on a worker.
    /// Prefer its category when present, then try the other categories.
    pub fn find_event_number(
        &self,
        check: &dyn Fn() -> Result<()>,
        number: u64,
        letter: Option<char>,
    ) -> Result<Option<SoundMatch>> {
        let index = self.index(check)?;
        let preferred = index.find(number, letter).into_iter().next();
        Ok(if preferred.is_none() && letter.is_some() {
            index.find(number, None).into_iter().next()
        } else {
            preferred
        })
    }

    /// Searches the same lazily built index as the Sound Editor, outside the project lock.
    pub fn search(
        &self,
        check: &dyn Fn() -> Result<()>,
        text: &str,
        aliases: &Aliases,
        limit: usize,
    ) -> Result<Vec<SoundMatch>> {
        Ok(self.index(check)?.search(text, self, aliases, limit))
    }

    pub(super) fn index(&self, check: &dyn Fn() -> Result<()>) -> Result<&SoundIndex> {
        self.index.get_or_build(check, || match self.is_wwise() {
            true => self.wwise_index(),
            false => self.fmod_index(check),
        })
    }

    fn wwise_index(&self) -> Result<SoundIndex> {
        let path = self.banks_info.as_ref();
        let path = path
            .ok_or_else(|| AppError::not_found("The game has no soundbanksinfo.mobnkinfo, the list of its sounds"))?;
        let info = SoundBanksInfo::read(&self.read_existing(path)?)?;
        // Banks in several languages have the same name
        let mut banks: HashMap<u32, Vec<usize>> = HashMap::new();
        for (index, bank) in self.banks.iter().enumerate() {
            banks.entry(WwiseBank::hash(&bank.name)).or_default().push(index);
        }
        let mut events = IndexMap::new();
        for (event, bank_ids) in &info.event_banks {
            let found: Vec<_> = bank_ids.iter().filter_map(|id| banks.get(id)).flatten().copied().collect();
            if !found.is_empty() {
                events.insert(*event, found);
            }
        }
        Ok(SoundIndex::Wwise(events))
    }

    fn fmod_index(&self, check: &dyn Fn() -> Result<()>) -> Result<SoundIndex> {
        let mut events = FmodEvents::default();
        let of_kind = |kind| self.banks.iter().enumerate().filter(move |(_, bank)| bank.kind == kind);

        // A bank's own project is beside it
        for (index, bank) in of_kind(BankKind::Fsb) {
            check()?;
            if let Some(project) = self.read(&bank.beside(&format!("{}.fev", stem(bank.path.file_name())))?)? {
                events.add_all(&event_names(&project)?, index);
            }
        }

        // The banks for the languages have no project. If there is no bank for all languages, one of them stands for the
        // others, or else each event would be found once for every language
        let names: HashSet<_> = of_kind(BankKind::Fsb).map(|(_, bank)| to_lower_invariant(&bank.name)).collect();
        let mut variants: IndexMap<String, (&str, Vec<usize>)> = IndexMap::new();
        for (index, bank) in of_kind(BankKind::Fsb) {
            if let Some(base) = FevFile::language_base(&bank.name) {
                let key = to_lower_invariant(base);
                if !names.contains(&key) {
                    variants.entry(key).or_insert_with(|| (base, Vec::new())).1.push(index);
                }
            }
        }
        for (base, banks) in variants.values() {
            check()?;
            let is_english = |bank: &&usize| {
                let name = to_lower_invariant(&self.banks[**bank].name);
                name.ends_with("_eng") || name.ends_with("_enu")
            };
            let first = || banks.iter().min_by_key(|bank| upper(&self.banks[**bank].name));
            let Some(index) = banks.iter().find(is_english).or_else(first) else { continue };
            if let Some(project) = self.read(&self.banks[*index].beside(&format!("{base}.fev"))?)? {
                events.add_all(&event_names(&project)?, *index);
            }
        }

        // Dark Souls II has the project in the binder. In Scholar of the First Sin all are in one of their own
        let has_binder = self.event_project_files.iter().any(|path| path.key().contains(".fevbnd"));
        for (index, bank) in of_kind(BankKind::FsbBinder).filter(|_| !has_binder) {
            check()?;
            let add = || -> Result<Vec<String>> {
                let Some(data) = self.read(&bank.path)? else { return Ok(Vec::new()) };
                let files = self.read_binder(&data)?;
                let project = files.iter().find(|file| named(file, ".fev").is_some());
                project.map_or_else(|| Ok(Vec::new()), |project| event_names(&project.bytes))
            };
            match add() {
                Ok(names) => events.add_all(&names, index),
                Err(error) => tracing::warn!("The events of {} can't be found: {error}", bank.path.as_str()),
            }
        }

        // Projects for several banks: each event is in the banks whose sounds it plays
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, bank) in self.banks.iter().enumerate() {
            by_name.entry(to_lower_invariant(&bank.name)).or_default().push(index);
        }
        for project in self.event_projects(check)?.all() {
            check()?;
            let project = project.read()?;
            for bank in &project.bank_names {
                let Some(banks) = by_name.get(&to_lower_invariant(bank)) else { continue };
                for event in project.events_for_bank(bank) {
                    banks.iter().for_each(|index| events.add(&event.name, *index));
                }
            }
        }
        Ok(SoundIndex::Fmod(events.0))
    }
}

#[derive(Default)]
struct FmodEvents(IndexMap<String, Vec<usize>>);

impl FmodEvents {
    /// Only names of events count, such as `c107001001`. Banks don't list those with a capital letter.
    fn add(&mut self, name: &str, bank: usize) {
        let number = name.strip_prefix(|letter: char| letter.is_ascii_lowercase());
        let is_name = |number: &str| matches!(number.len(), 9 | 10) && number.bytes().all(|b| b.is_ascii_digit());
        if number.is_some_and(is_name) {
            let banks = self.0.entry(name.to_owned()).or_default();
            if !banks.contains(&bank) {
                banks.push(bank);
            }
        }
    }

    fn add_all(&mut self, names: &[String], bank: usize) {
        names.iter().for_each(|name| self.add(name, bank));
    }
}

/// The names in an event project. In a RIFF file they are in a list of strings, which is quicker to read than the events.
fn event_names(project: &[u8]) -> Result<Vec<String>> {
    if project.starts_with(b"FEV1") {
        Ok(FevFile::read(project)?.events.iter().map(|event| event.name.to_string()).collect())
    } else {
        Ok(FevFile::read_strings(project)?.iter().map(ToString::to_string).collect())
    }
}

fn stem(file: &str) -> &str {
    sb_sound::file_stem(file)
}

impl SoundIndex {
    pub fn event_count(&self) -> usize {
        match self {
            Self::Wwise(events) => events.len(),
            Self::Fmod(events) => events.len(),
        }
    }

    /// The events that play a sound. Without a letter, those of every letter with this number.
    pub fn find(&self, number: u64, letter: Option<char>) -> Vec<SoundMatch> {
        let mut found = Vec::new();
        let letters = letter.map_or_else(|| LETTERS.to_owned(), String::from);
        for kind in letters.chars() {
            let id = SoundId { kind, number };
            let (event, banks) = match self {
                Self::Wwise(events) => {
                    let name = event_name("Play", id);
                    let banks = events.get(&WwiseBank::hash(&name));
                    (name, banks)
                }
                Self::Fmod(events) => {
                    let name = format!("{kind}{number:09}");
                    let banks = events.get(&name);
                    (name, banks)
                }
            };
            let banks = banks.into_iter().flatten();
            found.extend(banks.map(|bank| SoundMatch { bank: *bank, event: event.clone(), sound_id: Some(id) }));
        }
        found
    }

    /// Finds events by a number, a sound's name or an event's, or else by a part of the name of an event or of the name
    /// that the user or the app's list gives a sound. It stops at about `max`.
    pub fn search(&self, text: &str, files: &SoundFiles, aliases: &Aliases, max: usize) -> Vec<SoundMatch> {
        let text = text.trim();
        if text.is_empty() {
            return Vec::new();
        }
        // `-5` is a number too, but no sound has it
        if let Ok(number) = text.parse::<i64>() {
            return u64::try_from(number).map_or_else(|_| Vec::new(), |number| self.find(number, None));
        }
        if let Some(id) = parse_sound_id(text) {
            return self.find(id.number, Some(id.kind));
        }

        let text = upper(text);
        let has_text = |name: &str| upper(name).contains(&text);
        let mut found = Vec::new();
        for alias in aliases.list(AliasType::Sounds).iter().filter(|alias| has_text(&alias.name)) {
            if let Ok(number) = alias.id.trim().parse() {
                found.extend(self.find(number, None));
            }
            if found.len() >= max {
                return found;
            }
        }
        let mut add = |name: &str, banks: &[usize]| {
            let sound_id = parse_sound_id(name);
            found.extend(banks.iter().map(|bank| SoundMatch { bank: *bank, event: name.to_owned(), sound_id }));
            found.len() >= max
        };
        match self {
            Self::Wwise(events) => {
                let named = events.iter().filter_map(|(id, banks)| Some((files.names.event(*id)?, banks)));
                let _ = named.filter(|(name, _)| has_text(name)).any(|(name, banks)| add(name, banks));
            }
            Self::Fmod(events) => {
                let _ = events.iter().filter(|(name, _)| has_text(name)).any(|(name, banks)| add(name, banks));
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_names_are_events() {
        let mut events = FmodEvents::default();
        for name in ["c107001001", "c1070010010", "C100000001", "c10700100", "c10700100100", "7107001001", "cc07001001"]
        {
            events.add(name, 0);
        }
        events.add("c107001001", 1);
        events.add("c107001001", 0);
        let expected = [("c107001001".to_owned(), vec![0, 1]), ("c1070010010".to_owned(), vec![0])];
        assert_eq!(events.0.into_iter().collect::<Vec<_>>(), expected);
    }
}
