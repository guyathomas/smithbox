use std::collections::HashSet;
use std::fmt::{self, Display, Write};
use std::sync::LazyLock;

use fancy_regex::Regex;
use sb_io::encoding::to_lower_invariant;

use crate::checker::{file_name, without_end};
use crate::formats::binder4::Entry;
use crate::havok::SLOW_STEP;
use crate::reader::GameFileReader;
use crate::text::decimals;
use crate::{GameFile, GameReadReport, ReadError};

/// How a game reads its cutscenes (MQB).
#[derive(Debug, Clone, Copy)]
pub struct CutsceneRules {
    /// The game refuses files whose header says that names are stored in another way (NR 1428600F4)
    pub plain_names_only: bool,
}

const HEADER: i64 = 0x24;
/// The header, and the record of the cutscene itself.
const HEAD: i64 = HEADER + 0x60;
const NAME_SIZE: i64 = 0x40;
const RESOURCE_SIZE: i64 = 0x50;
const CUT_SIZE: i64 = 0x60;
const EVENT_SIZE: i64 = 0x30;
const PARAMETER_SIZE: i64 = 0x60;
const SEQUENCE_SIZE: i64 = 0x1C;
const TIMELINE_SIZE: i64 = 0x14;
const TRANSFORM_SIZE: i64 = 0x70;

const NO_CHECK: &str = "The game doesn't check this and will likely crash.";

/// Cutscenes (MQB) as the games read them. ER 1426E4560 loads the file, 1426BA8F0 finds its parts by walking through all
/// records, 1426E2E90 makes the objects of a cut's events. NR 1428600C4, AC6 1411FF6B0, SDT 142689CFD and DS3 1423CE910 do
/// the same.
pub(crate) struct CutsceneGameReader;

impl GameFileReader for CutsceneGameReader {
    fn name(&self) -> &'static str {
        "CutsceneGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(without_end(name, ".mqb").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let Some(own) = &report.game.cutscenes else { return Ok(()) };
        if let Some((offset, message)) = refusal(file, own)? {
            report.fatal("MQB-Format", offset, message);
            return Ok(());
        }

        let (resources, cuts) = (file.u32(HEADER + 0x44)?, file.u32(HEADER + 0x48)?);
        let Some(mut at) = check_parameters(file, report, HEAD, file.u32(HEADER + 0x4C)?, &"the file")? else {
            return Ok(());
        };
        for i in 0..resources {
            if !has_records(file, report, at, 1, RESOURCE_SIZE, "resources") {
                return Ok(());
            }
            let resource = Name::read(file, report, at, "resource", i)?;
            let count = file.u32(at + 0x4C)?;
            let Some(end) = check_parameters(file, report, at + RESOURCE_SIZE, count, &resource)? else {
                return Ok(());
            };
            at = end;
        }
        for i in 0..cuts {
            let Some(end) = check_cut(file, report, at, i, resources)? else { return Ok(()) };
            at = end;
        }
        check_paths(file, report, resources)
    }
}

/// What in the header makes the game refuse the file or read all of it wrong, and where.
fn refusal(file: GameFile, own: &CutsceneRules) -> Result<Option<(i64, String)>, ReadError> {
    let no = |offset, message: &str| Ok(Some((offset, message.to_owned())));
    if !file.has(0, HEAD) {
        return no(0, "The file is too short to be a cutscene.");
    }
    if !file.starts_with(b"MQB ") {
        return no(0, "This is not a cutscene file (MQB). The game refuses it.");
    }
    let version = file.u32(8)?;
    if version < 0xC9 {
        // ER 1426E46DF
        let message = format!(
            "The cutscene has version 0x{version:X}, which this game no longer reads. It is from an older game."
        );
        return no(8, &message);
    }
    if file.u8(4)? != 0 {
        return no(
            4,
            "The cutscene is marked as big-endian, a console format. The game would turn all its numbers around.",
        );
    }
    if file.u8(6)? != 0 {
        // ER 1426BA96B
        let message =
            format!("The cutscene is marked as having 64-bit offsets, the format of Dark Souls II. {NO_CHECK}");
        return no(6, &message);
    }
    // 3 or more: the names are offsets (ER 1426BBBB0). NR refuses all but 0 (1428600F4)
    let kinds_of_names = if own.plain_names_only { 1 } else { 3 };
    if file.u8(5)? >= kinds_of_names || own.plain_names_only && file.u8(0x21)? != 0 {
        return no(
            5,
            "The header says that names are stored in a way that Smithbox doesn't write, so the game can't read them.",
        );
    }
    let header = file.u32(0xC)?;
    if i64::from(header) != HEADER {
        let message =
            format!("The contents should start at 0x{HEADER:X}, but the header says 0x{header:X}. {NO_CHECK}");
        return no(0xC, &message);
    }
    let one = file.u32(0x14)?;
    if one != 1 {
        // ER 1426E46EC
        return no(0x14, &format!("The header has {one} where the game wants 1, so it refuses the cutscene."));
    }
    Ok(None)
}

fn has_records(
    file: GameFile,
    report: &mut GameReadReport,
    at: i64,
    count: i64,
    size: i64,
    what: impl Display,
) -> bool {
    if file.has(at, count * size) {
        return true;
    }
    let message = format!("The {what} run past the end of the file. {NO_CHECK}");
    report.fatal("MQB-Data", at.clamp(0, file.len()), message);
    false
}

/// What messages call a thing: by its name, or by its number when it has none.
struct Name<'a> {
    text: &'a [u8],
    what: &'static str,
    number: u32,
}

impl<'a> Name<'a> {
    /// A name has 32 places, the last one for the zero that ends it. The games compare up to that zero.
    fn read(
        file: GameFile<'a>,
        report: &mut GameReadReport,
        at: i64,
        what: &'static str,
        number: u32,
    ) -> Result<Self, ReadError> {
        let places = file.span(at, NAME_SIZE)?;
        let text = match file.inner(places).text(0, 2)? {
            Some(text) => text,
            None => {
                report.wrong(
                    "MQB-Name",
                    at,
                    format!(
                        "The name of {what} {number} is longer than 31 characters. The game reads on into the data after \
                         it, so it doesn't find the name."
                    ),
                );
                &[]
            }
        };
        Ok(Self { text, what, number })
    }
}

impl Display for Name<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.text.is_empty() {
            return write!(f, "{} {}", self.what, self.number);
        }
        let units = self.text.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
        char::decode_utf16(units).try_for_each(|unit| f.write_char(unit.unwrap_or(char::REPLACEMENT_CHARACTER)))
    }
}

/// Whether the text that starts here ends in this many bytes.
fn ends(file: GameFile, at: i64, size: i64) -> Result<bool, ReadError> {
    let end = (at + size).min(file.len());
    let Ok(rest) = file.span(at, end - at) else { return Ok(false) };
    Ok(file.inner(rest).text(0, 2)?.is_some())
}

/// Goes through a list of parameters like all code of the games does: only types 10 to 19 have data of their own (ER
/// 1426BA9E0). Gives where the list ends, or `None` if that can't be told.
fn check_parameters(
    file: GameFile,
    report: &mut GameReadReport,
    mut at: i64,
    count: u32,
    owner: &dyn Display,
) -> Result<Option<i64>, ReadError> {
    for i in 0..count {
        file.count(SLOW_STEP)?;
        if !has_records(file, report, at, 1, PARAMETER_SIZE, format_args!("parameters of {owner}")) {
            return Ok(None);
        }
        let name = Name::read(file, report, at, "parameter", i)?;
        let label = format_args!("{name} of {owner}");
        let kind = file.u32(at + 0x40)?;
        let size = if (10..=19).contains(&kind) { i64::from(file.i32(at + 0x48)?) } else { 0 };
        let data = at + PARAMETER_SIZE;
        if !file.has(data, size) {
            report.fatal(
                "MQB-Data",
                at + 0x48,
                format!("The value of {label} takes {size} bytes, which does not fit in the file. {NO_CHECK}"),
            );
            return Ok(None);
        }

        if kind == 10 && !ends(file, data, size)? {
            report.wrong(
                "MQB-Name",
                data,
                format!("The text of {label} has no end, so the game reads on into the data after it."),
            );
        }
        check_sequences(file, report, at, data + size, &label)?;
        at = data + size;
    }
    Ok(Some(at))
}

/// Values that change over time, of a parameter from `parameter` to `end`. ER 1426BBCC0 goes through them, 1426E02C0 picks the
/// keys, and 1426DFF90 writes the value into the loaded file.
fn check_sequences(
    file: GameFile,
    report: &mut GameReadReport,
    parameter: i64,
    end: i64,
    label: &dyn Display,
) -> Result<(), ReadError> {
    let (first, count) = (i64::from(file.i32(parameter + 0x50)?), i64::from(file.u32(parameter + 0x54)?));
    if first == 0 || count == 0 {
        return Ok(());
    }
    if !file.has(first, count * SEQUENCE_SIZE) || i64::from(file.u32(first)?) != SEQUENCE_SIZE {
        report.fatal(
            "MQB-Sequence",
            parameter + 0x50,
            format!("The animation of {label} is not where the file says. {NO_CHECK}"),
        );
        return Ok(());
    }

    for at in (0..count).map(|i| first + i * SEQUENCE_SIZE) {
        file.count(SLOW_STEP)?;
        let (points, point_size) = (i64::from(file.u32(at + 4)?), i64::from(file.u32(at + 0x10)?));
        let (points_at, target) = (i64::from(file.i32(at + 0x14)?), i64::from(file.i32(at + 0x18)?));
        let (kind, curve) = (file.u32(at + 8)?, file.u8(at + 0xC)?);

        let needed = if curve == 2 { 0x18 } else { 0x10 };
        if !file.has(points_at, points.wrapping_mul(point_size)) || points > 0 && point_size < needed {
            report.fatal(
                "MQB-Sequence",
                at,
                format!("The keys of the animation of {label} are outside the file, or too small. {NO_CHECK}"),
            );
            continue;
        }

        let size = match kind {
            1..=3 => 1,
            4 | 5 => 2,
            6..=8 => 4,
            9 => 8,
            _ => 0,
        };
        if size == 0 || curve > 2 {
            report.wrong(
                "MQB-Sequence",
                at,
                format!(
                    "The animation of {label} has value type {kind} and curve {curve}. The game can't play that, so the \
                     value stays the same."
                ),
            );
        } else if !file.has(target, size) {
            report.fatal(
                "MQB-Sequence",
                at + 0x18,
                format!(
                    "The animation of {label} changes a value outside the file. The game would overwrite other memory, \
                     and likely crash."
                ),
            );
        } else if target < parameter + 0x48 || target + size > end {
            report.wrong(
                "MQB-Sequence",
                at + 0x18,
                format!("The animation of {label} changes something else than its own value."),
            );
        }

        let mut last = i32::MIN;
        for key in (0..points).map(|i| points_at + i * point_size) {
            let frame = file.i32(key + 8)?;
            if frame < last {
                report.wrong(
                    "MQB-KeyOrder",
                    key,
                    format!(
                        "The keys of the animation of {label} are not in the order of their frames. The game stops at the \
                         first later key, so it plays wrong."
                    ),
                );
                break;
            }
            last = frame;
        }
    }
    Ok(())
}

/// Gives where the cut ends, or `None` if that can't be told.
fn check_cut(
    file: GameFile,
    report: &mut GameReadReport,
    at: i64,
    number: u32,
    resources: u32,
) -> Result<Option<i64>, ReadError> {
    if !has_records(file, report, at, 1, CUT_SIZE, "cuts") {
        return Ok(None);
    }
    let cut = Name::read(file, report, at, "cut", number)?;
    let (events, timelines) = (file.u32(at + 0x40)?, i64::from(file.u32(at + 0x50)?));
    let timelines_at = i64::from(file.i32(at + 0x54)?);
    let Some(mut at) = check_parameters(file, report, at + CUT_SIZE, file.u32(at + 0x4C)?, &cut)? else {
        return Ok(None);
    };

    let mut starts = HashSet::new();
    for i in 0..events {
        if !has_records(file, report, at, 1, EVENT_SIZE, format_args!("events of {cut}")) {
            return Ok(None);
        }
        let resource = file.i32(at + 4)?;
        let (timeline, parent) = (i64::from(file.i32(at + 8)?), i64::from(file.i32(at + 0x28)?));

        if resource as u32 >= resources {
            // ER 1426BA0D0 returns null, and 1426E30F2 reads from it
            report.fatal(
                "MQB-Resource",
                at + 4,
                format!(
                    "Event {i} of {cut} uses resource {resource}, but the cutscene has {resources}. The game crashes on \
                     this."
                ),
            );
        }
        if timeline < -1 || timeline >= timelines || parent < -1 || parent >= timelines {
            report.fatal(
                "MQB-Timeline",
                at + 8,
                format!(
                    "Event {i} of {cut} is on timeline {timeline} under {parent}, but the cut has {timelines}. {NO_CHECK}"
                ),
            );
        }
        if file.u32(at + 0x20)? == 1 && file.i32(at + 0x18)? == 0 {
            // ER 1426C06EA
            report.wrong(
                "MQB-Loop",
                at + 0x18,
                format!(
                    "Event {i} of {cut} repeats, but the part to repeat has no length, so the game can't work out the \
                     time in it."
                ),
            );
        }

        starts.insert(at);
        let label = format_args!("event {i} of {cut}");
        let count = file.u32(at + 0x24)?;
        let Some(placement) = check_parameters(file, report, at + EVENT_SIZE, count, &label)? else { return Ok(None) };
        let Some(end) = check_transforms(file, report, placement, &label)? else { return Ok(None) };
        at = end;
    }

    let what = format_args!("timelines of {cut}");
    if !has_records(file, report, timelines_at, timelines, TIMELINE_SIZE, what) {
        return Ok(None);
    }
    check_timelines(file, report, timelines_at, timelines, &cut, &starts)?;
    Ok(Some(at))
}

/// The placement of an event, with a key for each time (ER 1426B9B00, 1426BDCA0). Gives where it ends, or `None` if that can't
/// be told.
fn check_transforms(
    file: GameFile,
    report: &mut GameReadReport,
    at: i64,
    label: &dyn Display,
) -> Result<Option<i64>, ReadError> {
    if !has_records(file, report, at, 1, 0x20, format_args!("placement of {label}")) {
        return Ok(None);
    }
    let flags = file.u32(at)?;
    if flags != 0 {
        report.notice(
            "MQB-Placement",
            at,
            format!(
                "The placement of {label} is of a kind (0x{flags:X}) that the games' own cutscenes don't have. The rest of \
                 the file was not checked."
            ),
        );
        return Ok(None);
    }

    let keys = i64::from(file.u32(at + 4)?);
    let mut size = 0x20 + keys * TRANSFORM_SIZE;
    for (count, item) in [(8, 0x10), (0xC, 0x28), (0x10, 0x28), (0x14, TRANSFORM_SIZE)] {
        size += i64::from(file.u32(at + count)?) * item;
    }
    if !file.has(at, size) {
        report.fatal(
            "MQB-Data",
            at + 4,
            format!("The placement of {label} has {keys} keys, which run past the end of the file. {NO_CHECK}"),
        );
        return Ok(None);
    }

    let mut last = f32::NEG_INFINITY;
    for i in 0..keys {
        let key = at + 0x20 + i * TRANSFORM_SIZE;
        for value in (0..TRANSFORM_SIZE).step_by(4) {
            if !file.f32(key + value)?.is_finite() {
                report.wrong(
                    "MQB-Placement",
                    key + value,
                    format!(
                        "Key {i} of the placement of {label} has a value that is not a number, so nothing it places will \
                         show."
                    ),
                );
                break;
            }
        }

        let time = file.f32(key)?;
        if time < last {
            report.wrong(
                "MQB-KeyOrder",
                key,
                format!(
                    "Key {i} of the placement of {label} is at frame {}, before the key in front of it. The game stops at \
                     the first later key, so it moves wrong.",
                    decimals(time, 2)
                ),
            );
        }
        last = time;
    }
    Ok(Some(at + size))
}

/// `starts` has the offsets of the cut's events.
fn check_timelines(
    file: GameFile,
    report: &mut GameReadReport,
    first: i64,
    count: i64,
    cut: &Name,
    starts: &HashSet<i64>,
) -> Result<(), ReadError> {
    // To place something, the game climbs from timeline to timeline until it has no parent (ER 1426BC9D0): through its event
    // if there is one
    let mut parents = Vec::with_capacity(count as usize);
    for i in 0..count {
        file.count(SLOW_STEP)?;
        let at = first + i * TIMELINE_SIZE;
        let (list, events) = (i64::from(file.i32(at)?), i64::from(file.u32(at + 4)?));
        let parent = file.i32(at + 0x10)?;
        if parent < -1 || i64::from(parent) >= count {
            report.fatal(
                "MQB-Timeline",
                at + 0x10,
                format!("Timeline {i} of {cut} is under timeline {parent}, but the cut has {count}. {NO_CHECK}"),
            );
            parents.push(None);
        } else {
            parents.push(usize::try_from(parent).ok());
        }

        if !file.has(list, events * 4) {
            report.fatal(
                "MQB-Timeline",
                at,
                format!("The list of events of timeline {i} of {cut} is outside the file. {NO_CHECK}"),
            );
            continue;
        }
        for event in (0..events).map(|event| list + event * 4) {
            if !starts.contains(&file.i32(event)?.into()) {
                report.fatal(
                    "MQB-Timeline",
                    event,
                    format!("Timeline {i} of {cut} lists an event that is not in the cut. {NO_CHECK}"),
                );
                break;
            }
        }

        let (own, own_count) = (file.i32(at + 8)?, file.u32(at + 0xC)?);
        check_parameters(file, report, own.into(), own_count, &format_args!("timeline {i} of {cut}"))?;
    }

    if let Some(timeline) = find_loop(&parents) {
        report.fatal(
            "MQB-Timeline",
            first + timeline as i64 * TIMELINE_SIZE + 0x10,
            format!(
                "Timeline {timeline} of {cut} is under itself, through the timelines above it. The game would never stop \
                 looking for the top, and freeze."
            ),
        );
    }
    Ok(())
}

/// The first one found that is under itself.
fn find_loop(parents: &[Option<usize>]) -> Option<usize> {
    // The number of the climb that passed each timeline first, from 1
    let mut climbs = vec![0; parents.len()];
    for start in 0..parents.len() {
        let climb = start + 1;
        let mut next = Some(start);
        while let Some(timeline) = next {
            match climbs[timeline] {
                0 => climbs[timeline] = climb,
                before if before == climb => return Some(timeline),
                _ => break, // that climb came to an end
            }
            next = parents[timeline];
        }
    }
    None
}

fn check_paths(file: GameFile, report: &mut GameReadReport, resources: u32) -> Result<(), ReadError> {
    let table = i64::from(file.i32(0x10)?);
    let size = i64::from(resources) * 4;
    if !file.has(table, size + 2) || !ends(file, table + size, file.len())? {
        report.fatal("MQB-Path", 0x10, format!("The list of file paths is outside the file. {NO_CHECK}"));
        return Ok(());
    }

    for i in 0..resources {
        let at = table + i64::from(i) * 4;
        let path = i64::from(file.i32(at)?);
        if path != 0 && !ends(file, path, file.len())? {
            report.fatal("MQB-Path", at, format!("The file path of resource {i} is outside the file. {NO_CHECK}"));
        }
    }
    Ok(())
}

/// The ID of the MQB in the archive of a cutscene. Those below are Havok files, those above are not looked at (ER 140AB76B4).
const BINDER_ID: u32 = 100000000;

/// A path to the Havok file of a cut: its scene, cut and own number. As in C#, a line break can follow, and digits are those up
/// to U+FFFF.
static HAVOK_PATH: LazyLock<Regex> = LazyLock::new(|| {
    const NUMBER: &str = r"([\d&&[\x{0}-\x{FFFF}]]{1,4})";
    Regex::new(&format!(r"(?i)[\\/]([^\\/]+)[\\/]cut{NUMBER}[\\/](?:[^\\/]+[\\/])*a{NUMBER}\.hkt\n?$"))
        .expect("the pattern is right")
});

/// The archive of a cutscene. The Havok file of a cut has the name scene#cut0010#a0000 for the game: from its ID in the archive
/// (ER 1426792F0) on one side, and from the resource's path on the other.
pub(crate) fn check_archive(
    name: &str,
    file: GameFile,
    entries: &[Entry],
    report: &mut GameReadReport,
) -> Result<(), ReadError> {
    for entry in entries {
        if entry.has_end(".mqb") && entry.id != Some(BINDER_ID) {
            let id = entry.id.map(|id| id.to_string()).unwrap_or_default();
            report.fatal(
                "BND-FileId",
                entry.offset,
                format!(
                    "{} has the ID {id}. The game only takes the cutscene from ID {BINDER_ID}, so it can't play.",
                    entry.label()
                ),
            );
        } else if let Some(id) = entry.id.filter(|id| *id >= BINDER_ID && entry.has_end(".hkx")) {
            report.wrong(
                "BND-FileId",
                entry.offset,
                format!(
                    "{} has the ID {id}. The game only takes the animations of cuts from IDs below {BINDER_ID}, so it \
                     does not use this one.",
                    entry.label()
                ),
            );
        }
    }

    let is_cutscene = |entry: &&Entry| entry.id == Some(BINDER_ID) && entry.has_end(".mqb");
    let Some(cutscene) = entries.iter().find(is_cutscene) else { return Ok(()) };
    let Ok(data) = file.span(cutscene.data, cutscene.size) else { return Ok(()) };

    let scene = to_lower_invariant(file_name(name).split('.').next().unwrap_or_default());
    let ids: HashSet<u32> = entries.iter().filter_map(|entry| entry.id).collect();
    for path in paths(file.inner(data)) {
        file.count(SLOW_STEP)?;
        let Ok(Some(parts)) = HAVOK_PATH.captures(path.as_str()) else { continue };
        if to_lower_invariant(&parts[1]) != scene {
            continue;
        }
        let number = |part: &str| {
            part.parse::<u32>().map_err(|_| ReadError::Failed(format!("{path} has digits that are not 0 to 9")))
        };
        let id = number(&parts[2])? * 10000 + number(&parts[3])?;
        if !ids.contains(&id) {
            report.wrong(
                "MQB-Havok",
                cutscene.offset,
                format!(
                    "The cutscene uses {} of cut{}, but the archive has no file with the ID {id}. What it animates will \
                     not move.",
                    file_name(&path),
                    &parts[2]
                ),
            );
        }
    }
    Ok(())
}

/// The file paths of the resources, as far as they can be read. What is wrong with them is said by the check of the file
/// itself.
fn paths(file: GameFile<'_>) -> impl Iterator<Item = String> + '_ {
    let table = file.i32(0x10).map_or(-1, i64::from);
    let resources = file.u32(HEADER + 0x44).map_or(0, i64::from);
    let is_readable = file.has(0, HEAD) && file.has(table, resources * 4);
    (0..if is_readable { resources } else { 0 }).filter_map(move |i| {
        let path = i64::from(file.i32(table + i * 4).ok()?);
        if path > 0 {
            file.utf16(path).ok()
        } else {
            None
        }
    })
}
