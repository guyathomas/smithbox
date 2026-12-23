use std::collections::HashSet;

use indexmap::map::Entry;
use indexmap::IndexMap;

use crate::checker::without_end;
use crate::formats::binder3::AnibndFile;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, GameReadSeverity, ReadError};

/// How many file IDs belong to time acts, whether or not the game has that many places for them.
const TAE_FILE_IDS: i32 = 1_000_000;

/// The file that changes where the IDs of time acts start.
const MARKER: i32 = 9_999_999;

/// What only shows with the whole ANIBND: which TAEs the game picks up (1401B64A0), and whether the animations that import
/// another one find it (1401B5BB0). The binder itself is left to the container reader.
pub(crate) struct AnibndTaeReader;

impl GameFileReader for AnibndTaeReader {
    fn name(&self) -> &'static str {
        "AnibndTaeReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        AnibndFile::handles(name, file)
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        if !report.game.havok_animations {
            return Ok(());
        }
        let files = AnibndFile::read(file)?;
        let contents = Contents::of(&files, report.game.first_generation);
        let animations = find_animations(file, report, &contents)?;
        if !report.game.first_generation {
            check_imports(report, &animations, &contents.motions);
            return Ok(());
        }

        // The player's motions are spread over many archives, and others can name more archives too (1405217E0, 140521680)
        let is_player = name.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("c0000"));
        if !is_player && !files.iter().any(|file| (6_000_000..MARKER).contains(&file.id)) {
            check_old_imports(report, &animations, &contents.motions);
        }
        Ok(())
    }
}

struct Contents<'a> {
    taes: Vec<&'a AnibndFile>,
    /// The animations that have a Havok file
    motions: HashSet<u32>,
    /// The file ID of the first time act (140CCF370)
    first_tae: i32,
}

impl<'a> Contents<'a> {
    fn of(files: &'a [AnibndFile], first_generation: bool) -> Self {
        let mut contents = Self { taes: Vec::new(), motions: HashSet::new(), first_tae: 3_000_000 };
        // DSR 140521250: only the last file is looked at, and not its name
        if first_generation && files.last().is_some_and(|file| file.id == MARKER) {
            contents.first_tae = 5_000_000;
        }
        for file in files {
            let (id, name) = (file.id, file.name());
            // 140CCF4A0: a marker file changes where the IDs start
            if !first_generation && id == MARKER && without_extension(name) == "ver_0001" {
                contents.first_tae = 5_000_000;
            } else if first_generation && (0..1_000_000).contains(&id) {
                contents.motions.insert(id as u32);
            } else if id >= 1_000_000_000 {
                contents.motions.insert((id - 1_000_000_000) as u32);
            } else if without_end(name, ".tae").is_some() {
                contents.taes.push(file);
            }
        }
        contents
    }
}

fn without_extension(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(start, _)| start)
}

#[derive(Debug, Clone, Copy)]
struct Animation {
    /// The animation this one imports
    import: Option<u32>,
    has_events: bool,
    offset: i64,
}

type Animations = IndexMap<u32, Animation>;

/// The animations of all time acts, by the IDs under which the game finds them.
fn find_animations(file: GameFile, report: &mut GameReadReport, contents: &Contents) -> Result<Animations, ReadError> {
    // 1401B4F45: the TAE is chosen by ID / 1,000,000, in DSR (140444350) by ID / 10,000
    let (ids_per_tae, last_id) = if report.game.first_generation { (10_000, "9,999") } else { (1_000_000, "999,999") };
    let (first, slots) = (contents.first_tae, report.game.tae_slots);
    let mut budget = Budget::new(file);
    let mut animations = Animations::new();
    let mut strays = Vec::new();

    for tae in &contents.taes {
        let (name, slot) = (tae.name(), tae.id.wrapping_sub(first));
        // 1401B6553, DSR 140521730
        if !(0..TAE_FILE_IDS).contains(&slot) {
            report.wrong(
                "TAE-FileId",
                -1,
                format!(
                    "{name} has the file ID {}. The game only takes files with IDs from {first} to {} as time acts, so it \
                     ignores this one.",
                    tae.id,
                    first + slots - 1
                ),
            );
            continue;
        }
        // 1401B6568; the base game has an a999.tae
        if slot >= slots {
            report.notice(
                "TAE-FileId",
                -1,
                format!(
                    "{name} has the file ID {}, and the game only loads time acts up to {}. It ignores this one.",
                    tae.id,
                    first + slots - 1
                ),
            );
            continue;
        }

        let Ok(data) = file.span(tae.data, tae.size) else { continue };
        if data.len() < 0x38 {
            continue;
        }
        let act = GameFile::new(data);
        let found = if report.game.first_generation {
            old_animations(act, &mut budget)?
        } else {
            animations_of(act, &mut budget)?
        };
        for (id, mut animation) in found {
            animation.offset += tae.data;
            // The first time act is tried with the whole ID after that
            if id < ids_per_tae {
                animations.insert(slot as u32 * ids_per_tae + id, animation);
            } else {
                strays.push((slot, id, name, animation));
            }
        }
    }

    for (slot, id, tae, animation) in strays {
        if slot != 0 {
            report.wrong(
                "TAE-IdRange",
                animation.offset,
                format!(
                    "Animation {id} in {tae} is over {last_id}. The game never finds it: only the first time act can hold \
                     larger IDs."
                ),
            );
            continue;
        }
        match animations.entry(id) {
            Entry::Vacant(place) => {
                place.insert(animation);
            }
            Entry::Occupied(_) => report.wrong(
                "TAE-IdRange",
                animation.offset,
                format!(
                    "Animation {id} in {tae} is ignored: the time act for {} has the same animation, and the game uses \
                     that one.",
                    id / ids_per_tae
                ),
            ),
        }
    }
    Ok(animations)
}

/// An import only concerns the motion in the first generation (DSR 140441178).
fn check_old_imports(report: &mut GameReadReport, animations: &Animations, motions: &HashSet<u32>) {
    for (id, animation) in animations {
        let Some(import) = animation.import.filter(|import| !motions.contains(import)) else { continue };
        report.wrong(
            "TAE-ImportMissing",
            animation.offset,
            format!(
                "Animation {id} plays the motion of animation {import}, which is not in this file. The game has nothing \
                 to play for it."
            ),
        );
    }
}

fn check_imports(report: &mut GameReadReport, animations: &Animations, motions: &HashSet<u32>) {
    for (id, animation) in animations {
        let Some(mut at) = animation.import else { continue };
        let mut target = animations.get(&at);
        // 1401B51B0 follows at most 30
        for _ in 0..30 {
            let Some(next) = target.and_then(|target| target.import) else { break };
            at = next;
            target = animations.get(&at);
        }

        if target.is_none() && !motions.contains(&at) {
            let is_known = report.game.broken_imports.contains(id);
            report.add(
                "TAE-ImportMissing",
                if is_known { GameReadSeverity::Notice } else { GameReadSeverity::Wrong },
                animation.offset,
                format!(
                    "Animation {id} imports animation {at}, which is not in this file. The game gives it no events, and no \
                     motion but its own."
                ),
            );
        } else if target.is_some_and(|target| target.import.is_some()) {
            report.wrong(
                "TAE-ImportLoop",
                animation.offset,
                format!(
                    "Animation {id} imports animations that import each other, or more than 30 in a row. It gets no events."
                ),
            );
        } else if animation.has_events {
            report.notice(
                "TAE-ImportEvents",
                animation.offset,
                format!(
                    "Animation {id} imports animation {at}, so the game runs that animation's events and ignores its own."
                ),
            );
        }
    }
}

/// How many animations are read before the check gives up. In a damaged file many ranges can have the same ones.
struct Budget(i64);

impl Budget {
    /// Each animation takes at least 8 bytes.
    fn new(file: GameFile) -> Self {
        Self(0x10000 + file.len() / 8)
    }

    fn take(&mut self, count: i64) -> Result<(), ReadError> {
        self.0 = self.0.saturating_sub(count);
        if self.0 < 0 {
            return Err(ReadError::Failed("The time acts name the same animations too often.".to_owned()));
        }
        Ok(())
    }
}

/// The animations the game would find in a time act. Stops quietly at bad data: the reader of time acts reports that.
fn animations_of(file: GameFile, budget: &mut Budget) -> Result<Animations, ReadError> {
    let mut found = Animations::new();
    let block = file.i64(0x20)?;
    if file.u32(0x18)? == 0 || block <= 0 || !file.has(block, 0x30) {
        return Ok(found);
    }
    let groups = file.i64(block + 0x10)?;
    if groups <= 0 || !file.has(groups, 0x10) {
        return Ok(found);
    }
    let (range_count, ranges) = (i64::from(file.u32(groups)?), file.i64(groups + 8)?);
    let mut left = i64::from(file.u32(block + 4)?);
    if !file.has(ranges, range_count * 0x10) {
        return Ok(found);
    }

    for range in (0..range_count).map(|i| ranges + i * 0x10) {
        let (first, last) = (i64::from(file.u32(range)?), i64::from(file.u32(range + 4)?));
        let start = file.i64(range + 8)?;
        let size = last - first + 1;
        if !is_readable(file, size, &mut left, start, 0x10) {
            continue;
        }
        budget.take(size)?;
        for n in 0..size {
            let entry = start + n * 0x10;
            // In another time act
            if file.u8(entry + 4)? != 0 {
                continue;
            }
            let body = file.i64(entry + 8)?;
            if body <= 0 || !file.has(body, 0x28) {
                continue;
            }
            let has_events = file.u16(body + 0x20)? > 0 && file.u32(body + 0x24)? > 0;
            let animation = Animation { import: import_of(file, body)?, has_events, offset: entry };
            found.entry((first + n) as u32).or_insert(animation);
        }
    }
    Ok(found)
}

/// 1401AA2F0
fn import_of(file: GameFile, body: i64) -> Result<Option<u32>, ReadError> {
    let info = file.i64(body + 0x18)?;
    if info <= 0 || !file.has(info, 0x10) || file.u32(info)? != 1 {
        return Ok(None);
    }
    let source = file.i64(info + 8)?;
    if source <= 0 || !file.has(source, 0x10) {
        return Ok(None);
    }
    Ok(u32::try_from(file.i32(source + 8)?).ok())
}

/// The same for the 32-bit offsets of the first generation.
fn old_animations(file: GameFile, budget: &mut Budget) -> Result<Animations, ReadError> {
    let mut found = Animations::new();
    let block = i64::from(file.u32(0x18)?);
    if file.u32(0x14)? == 0 || block == 0 || !file.has(block, 0x20) {
        return Ok(found);
    }
    let (groups, mut left) = (i64::from(file.u32(block + 0xC)?), i64::from(file.u32(block + 4)?));
    if groups == 0 || !file.has(groups, 8) {
        return Ok(found);
    }
    let (range_count, ranges) = (i64::from(file.u32(groups)?), i64::from(file.u32(groups + 4)?));
    if !file.has(ranges, range_count * 0xC) {
        return Ok(found);
    }

    for range in (0..range_count).map(|i| ranges + i * 0xC) {
        let (first, last) = (i64::from(file.u32(range)?), i64::from(file.u32(range + 4)?));
        let start = i64::from(file.u32(range + 8)?);
        let size = last - first + 1;
        if !is_readable(file, size, &mut left, start, 8) {
            continue;
        }
        budget.take(size)?;
        for n in 0..size {
            let entry = start + n * 8;
            let body = i64::from(file.u32(entry + 4)?);
            if body == 0 || !file.has(body, 0x1C) {
                continue;
            }
            let animation = Animation { import: old_import_of(file, body)?, has_events: true, offset: entry };
            found.entry((first + n) as u32).or_insert(animation);
        }
    }
    Ok(found)
}

fn old_import_of(file: GameFile, body: i64) -> Result<Option<u32>, ReadError> {
    let info = i64::from(file.u32(body + 0x18)?);
    if info == 0 || !file.has(info, 8) || file.u32(info)? != 0 {
        return Ok(None);
    }
    let source = i64::from(file.u32(info + 4)?);
    if source == 0 || !file.has(source, 0xC) || file.u8(source + 5)? == 0 {
        return Ok(None);
    }
    Ok(u32::try_from(file.i32(source + 8)?).ok())
}

/// Whether the entries of a range are in the file, and within the number of animations that the time act says are left.
fn is_readable(file: GameFile, count: i64, left: &mut i64, start: i64, entry_size: i64) -> bool {
    if count <= 0 {
        return false;
    }
    *left -= count;
    *left >= 0 && file.has(start, count * entry_size)
}
