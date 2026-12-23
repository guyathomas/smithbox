//! Which Wwise banks have or play a sound, so that a new version of it can be written to all of them: `SoundMediaMap.cs`.

use std::collections::{HashMap, HashSet};
use std::fmt::{self, Display, Formatter};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;

use parking_lot::Mutex;
use sb_contract::Result;
use sb_sound::WwiseBank;

use super::files::{upper, SoundFiles};

/// A sound of the Wwise games. The versions for the languages have the same id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MediaKey {
    pub media: u32,
    /// `enus`, or empty for a sound that is for all languages.
    pub language: String,
}

impl Display for MediaKey {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self.language.as_str() {
            "" => write!(f, "{}", self.media),
            language => write!(f, "{} [{language}]", self.media),
        }
    }
}

pub(super) struct MediaMap {
    /// Places in `SoundFiles::banks`, by path.
    banks: HashMap<MediaKey, Vec<usize>>,
    /// The banks that couldn't be read. A sound that they have stays as it is in them.
    pub unreadable: Vec<usize>,
}

impl MediaMap {
    pub fn banks(&self, key: &MediaKey) -> &[usize] {
        self.banks.get(key).map_or(&[], |banks| banks)
    }
}

const THREADS: usize = 4;

impl SoundFiles {
    /// Reads every bank the first time. `progress` gets how many of them were read, and how many there are.
    pub(super) fn media_map(
        &self,
        check: &(dyn Fn() -> Result<()> + Sync),
        progress: &(dyn Fn(usize, usize) + Sync),
    ) -> Result<&MediaMap> {
        self.media_map.get_or_build(&|| check(), || {
            let next = AtomicUsize::new(0);
            let done = AtomicUsize::new(0);
            let found = Mutex::new(Vec::new());
            let work = || -> Result<()> {
                while let Some((index, bank)) =
                    Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, self.banks.get(i)?)))
                {
                    check()?;
                    let media = self.media_of(index);
                    if let Err(error) = &media {
                        tracing::warn!("The sounds of {} are unknown: {error}", bank.path.as_str());
                    }
                    found.lock().push((index, media.ok()));
                    progress(done.fetch_add(1, Relaxed) + 1, self.banks.len());
                }
                Ok(())
            };
            thread::scope(|scope| {
                let threads: Vec<_> = (0..THREADS).map(|_| scope.spawn(work)).collect();
                threads.into_iter().try_for_each(|thread| match thread.join() {
                    Ok(result) => result,
                    Err(panic) => std::panic::resume_unwind(panic),
                })
            })?;

            let mut found = found.into_inner();
            found.sort_by_cached_key(|(index, _)| upper(self.banks[*index].path.as_str()));
            let mut map = MediaMap { banks: HashMap::new(), unreadable: Vec::new() };
            for (index, media) in found {
                let Some(media) = media else {
                    map.unreadable.push(index);
                    continue;
                };
                let language = &self.banks[index].language;
                for media in media {
                    let key = MediaKey { media, language: language.clone() };
                    map.banks.entry(key).or_default().push(index);
                }
            }
            Ok(map)
        })
    }

    fn media_of(&self, bank: usize) -> Result<HashSet<u32>> {
        let Some(data) = self.read(&self.banks[bank].path)? else { return Ok(HashSet::new()) };
        let bank = WwiseBank::read(&data)?;
        let played = bank.sounds.iter().filter(|sound| !sound.is_generated()).map(|sound| sound.source_id);
        Ok(bank.in_bank_media.iter().map(|media| media.id).chain(played).collect())
    }
}
