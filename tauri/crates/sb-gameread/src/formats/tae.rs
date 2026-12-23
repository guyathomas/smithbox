use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Display;

use super::tae_first;
use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::text::decimals;
use crate::{GameFile, GameReadReport, ReadError};

const TAE: u32 = 0x20454154;

const ANIMATION_SIZE: i64 = 0x10;
const RANGE_SIZE: i64 = 0x10;
const EVENT_SIZE: i64 = 0x18;
const GROUP_SIZE: i64 = 0x20;

/// Reads a TAE (time act) the way eldenring.exe does. The game binds the file in place (142652D40 -> 142652810): it turns each
/// stored offset into a pointer, and each event's time offsets into the times. Nothing is validated on the way.
/// Nightreign's loader (NR 1427D0940) does the same, with the additions of [`tae_links`](crate::GameReadProfile::tae_links).
pub(crate) struct TaeGameReader;

impl GameFileReader for TaeGameReader {
    fn name(&self) -> &'static str {
        "TaeGameReader"
    }

    fn handles(&self, name: &str, file: GameFile) -> Result<bool, ReadError> {
        Ok(if file.len() >= 4 { file.u32(0)? == TAE } else { without_end(name, ".tae").is_some() })
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        if !report.game.havok_animations {
            return Ok(());
        }
        if file.is_empty() {
            // 1401B64A0, AC6 1403BF660: a file of no size is passed over
            report.notice("TAE-Empty", 0, "The file is empty, so the game passes over it.");
            return Ok(());
        }
        if report.game.first_generation {
            tae_first::check(file, report)
        } else {
            Pass::new(file, report).run()
        }
    }
}

/// A time act that the game binds, with what both generations have in common.
///
/// An offset is 0 where the file has none. The functions that take one from the file also give 0 for one that is unusable,
/// after they reported it.
pub(super) struct TimeAct<'a> {
    pub file: GameFile<'a>,
    pub report: &'a mut GameReadReport,
    /// Whether offsets take 8 bytes
    wide: bool,
    /// Fields the game has already turned into a pointer. It keeps no record of this, so a second time breaks them.
    bound: HashSet<i64>,
}

impl<'a> TimeAct<'a> {
    pub fn new(file: GameFile<'a>, report: &'a mut GameReadReport, wide: bool) -> Self {
        Self { file, report, wide, bound: HashSet::new() }
    }

    /// The offset in this field, as it is stored.
    pub fn offset(&self, field: i64) -> Result<i64, ReadError> {
        if self.wide {
            self.file.i64(field)
        } else {
            Ok(self.file.u32(field)?.into())
        }
    }

    /// A stored offset the game adds the file's address to.
    ///
    /// - `needed`: bytes the game reads at the target. 0 when it only makes the pointer, which can then be anywhere.
    pub fn bind(&mut self, field: i64, needed: i64, what: impl Display) -> i64 {
        if !self.file.has(field, if self.wide { 8 } else { 4 }) {
            self.report.fatal(
                "TAE-Pointer",
                field,
                format!(
                    "The offset of {what} is itself outside the file. The game will likely crash when it loads it."
                ),
            );
            return 0;
        }
        // Only fails when there was too much to read, and then the next read ends the check
        let target = self.offset(field).unwrap_or_default();
        if target == 0 {
            return 0;
        }
        if !self.bound.insert(field) {
            self.report.fatal(
                "TAE-Shared",
                field,
                format!(
                    "The data holding the offset of {what} is used in two places. The game converts it once for each use, \
                     which breaks it: it will likely crash when it loads this file."
                ),
            );
            return 0;
        }
        if needed > 0 && !self.file.has(target, needed) {
            self.report.fatal(
                "TAE-Pointer",
                field,
                format!(
                    "The offset of {what} (0x{target:X}) is outside the file (0x{:X} bytes). The game will likely crash.",
                    self.file.len()
                ),
            );
            return 0;
        }
        target
    }

    /// The offset is 0, as opposed to one that [`bind`](Self::bind) has already reported.
    pub fn is_missing(&self, field: i64) -> bool {
        self.offset(field) == Ok(0)
    }

    /// Never compared by the game (142652810 starts at +10), but every file of its games has it, and other versions differ in
    /// layout.
    pub fn version(&mut self) -> Result<(), ReadError> {
        let (version, game) = (self.file.u32(8)?, self.report.game);
        if version != game.tae_version {
            self.report.notice(
                "TAE-Version",
                8,
                format!(
                    "The format version is 0x{version:X}, not {}'s 0x{:X}. The game doesn't check it, and reads the file as \
                     if it were its own version.",
                    game.name, game.tae_version
                ),
            );
        }
        Ok(())
    }

    /// 142652760, DSR 140444220: the animations are found only through the ID ranges: the first range holding the ID, then its
    /// first animation plus (ID - first ID) entries. The ID stored with the animation is never compared.
    ///
    /// `count` can be more than are in the file.
    pub fn lookup(&mut self, entries: i64, count: i64, ranges: i64, range_count: i64) -> Result<(), ReadError> {
        let file = self.file;
        let (entry_size, range_size) = if self.wide { (ANIMATION_SIZE, RANGE_SIZE) } else { (8, 0xC) };

        let places = (0..count).map(|i| entries + i * entry_size).take_while(|at| file.has(*at, 4));
        let mut ids = places.map(|at| file.u32(at)).collect::<Result<BTreeSet<_>, _>>()?;
        let mut found = HashMap::with_capacity(ids.len());
        let mut steps = 0;
        for i in 0..range_count {
            let range = ranges + i * range_size;
            let (first, last) = (file.u32(range)?, file.u32(range + 4)?);
            let start = self.offset(range + 8)?;
            if first > last {
                self.report.wrong(
                    "TAE-Range",
                    range,
                    format!("The animation ID range {first} to {last} is backwards, so the game finds nothing in it."),
                );
                continue;
            }
            let size = i64::from(last - first) + 1;
            let into = start.wrapping_sub(entries);
            if start < entries || into % entry_size != 0 || into / entry_size + size > count {
                self.report.fatal(
                    "TAE-Range",
                    range,
                    format!(
                        "The animation ID range {first} to {last} covers more than the animations in the file. The game will \
                         read unrelated data as an animation and likely crash."
                    ),
                );
                continue;
            }
            // Ranges that overlap this much are in no valid file
            steps += size;
            if steps > 4 * count + 16 {
                break;
            }
            while let Some(&id) = ids.range(first..=last).next() {
                ids.remove(&id);
                found.insert(id, start + i64::from(id - first) * entry_size);
            }
        }

        for i in 0..count {
            let entry = entries + i * entry_size;
            let id = file.u32(entry)?;
            let Some(&at) = found.get(&id) else {
                self.report.wrong(
                    "TAE-NotFound",
                    entry,
                    format!(
                        "Animation {id} is not in any of the file's ID ranges, so the game never finds it: none of its \
                         events run."
                    ),
                );
                continue;
            };
            if at == entry {
                continue;
            }
            let other = file.u32(at)?;
            if other == id {
                self.report.wrong(
                    "TAE-Duplicate",
                    entry,
                    format!("Animation {id} is in the file twice. The game only uses the first."),
                );
            } else {
                self.report.wrong(
                    "TAE-NotFound",
                    entry,
                    format!(
                        "Looking up animation {id} gives animation {other} instead, so the game plays the wrong events."
                    ),
                );
            }
        }
        Ok(())
    }

    /// An event's times, type and parameters. When it has no parameters, gives its type and where their offset would be.
    pub fn event(&mut self, id: u32, event: i64) -> Result<Option<(u32, i64)>, ReadError> {
        let size = if self.wide { 8 } else { 4 };
        // 142652944: a time without an offset stays 0
        let start_at = self.bind(event, 4, format_args!("an event's start time in animation {id}"));
        let end_at = self.bind(event + size, 4, format_args!("an event's end time in animation {id}"));
        let time = |at| if at == 0 { Ok(0.0) } else { self.file.f32(at) };
        let (start, end) = (time(start_at)?, time(end_at)?);

        let data = self.bind(event + 2 * size, 2 * size, format_args!("an event's data in animation {id}"));
        if data == 0 {
            // 1426524E3: type -1
            if self.is_missing(event + 2 * size) {
                self.report.wrong(
                    "TAE-NoEventData",
                    event,
                    format!(
                        "An event at {}s in animation {id} has no type or parameters. The game ignores it.",
                        decimals(start, 3)
                    ),
                );
            }
            return Ok(None);
        }
        let kind = self.file.u32(data)?;
        // 14265246C, DSR 1404446B0: runs while start <= now and end > the time of the last frame
        if start.is_nan() || end.is_nan() {
            self.report.wrong(
                "TAE-Time",
                event,
                format!("Event {kind} in animation {id} has a time that is not a number. The game never runs it."),
            );
        } else if end < start {
            self.report.notice(
                "TAE-Time",
                event,
                format!(
                    "Event {kind} in animation {id} ends ({}s) before it starts ({}s). The game only runs it if a frame \
                     happens to cover both times.",
                    decimals(end, 3),
                    decimals(start, 3)
                ),
            );
        }

        let parameters = data + size;
        self.bind(parameters, 1, format_args!("event {kind}'s parameters in animation {id}"));
        Ok(self.is_missing(parameters).then_some((kind, parameters)))
    }
}

/// What is checked once the events of every animation have been read.
enum Grouped {
    /// The event groups of an animation
    Groups { id: u32, list: i64, count: i64 },
    /// All events of an animation, each of which has to be in a group by then
    Events { id: u32, list: i64, count: i64 },
}

struct Pass<'a> {
    act: TimeAct<'a>,
    events: HashSet<i64>,
    grouped: HashSet<i64>,
    queue: Vec<Grouped>,
    /// The data of animations that the newer loader has marked as converted
    bodies: HashSet<i64>,
    /// Whether event groups hold 64-bit offsets
    wide_lists: bool,
}

impl<'a> Pass<'a> {
    fn new(file: GameFile<'a>, report: &'a mut GameReadReport) -> Self {
        Self {
            act: TimeAct::new(file, report, true),
            events: HashSet::new(),
            grouped: HashSet::new(),
            queue: Vec::new(),
            bodies: HashSet::new(),
            wide_lists: false,
        }
    }

    /// Whether a list is inside the file.
    fn array(&mut self, start: i64, count: i64, size: i64, what: impl Display) -> Result<bool, ReadError> {
        if self.act.file.has(start, count * size) {
            return Ok(true);
        }
        self.act.report.fatal(
            "TAE-Count",
            start,
            format!(
                "The file says it has {count} {what}, but they don't fit in it. The game reads past the end and will likely \
                 crash."
            ),
        );
        Ok(false)
    }

    fn run(mut self) -> Result<(), ReadError> {
        let file = self.act.file;
        if !file.has(0, 0x38) {
            self.act.report.fatal(
                "TAE-Header",
                0,
                "The file is too short to hold its header. The game will read past its end.",
            );
            return Ok(());
        }
        self.act.version()?;

        let wide_groups = self.act.report.game.tae_wide_groups;
        let file_info = self.act.bind(0x10, if wide_groups { 0xA } else { 0 }, "the file info"); // 142652832
        self.wide_lists = wide_groups && file_info != 0 && file.u8(file_info + 9)? != 0; // NR 1427D0D00
        self.blocks()?;

        // 142652C97: bound, but no reader was found
        let parts = self.act.bind(0x28, 0x10, "the list of animation lists");
        if parts == 0 {
            return Ok(());
        }
        let list = self.act.bind(parts + 8, 0, "the list of animation lists");
        let count = file.u32(parts)?.into();
        if list != 0 && self.array(list, count, 0x10, "entries in the list of animation lists")? {
            for i in 0..count {
                self.act.bind(list + i * 0x10 + 8, 0, "an animation list");
            }
        }
        Ok(())
    }

    fn blocks(&mut self) -> Result<(), ReadError> {
        let count = i64::from(self.act.file.u32(0x18)?); // 14265285B
        let block = self.act.bind(0x20, 0x30, "the animation list"); // 142652843
        if count == 0 {
            // 142652769
            self.act.report.wrong(
                "TAE-Header",
                0x18,
                "The file says it has no animation list, so the game ignores every animation in it.",
            );
        } else if self.act.is_missing(0x20) {
            // 14265276F
            self.act.report.fatal(
                "TAE-Header",
                0x20,
                "The file has no animation list where it says there is one. The game will likely crash when it looks up an \
                 animation.",
            );
        } else if block != 0 && self.array(block, count, 0x30, "animation lists")? {
            if count > 1 {
                // 14265276F, 1426527CF
                self.act.report.wrong(
                    "TAE-Header",
                    0x18,
                    format!("The file has {count} animation lists, and the game only uses the first."),
                );
            }
            for i in 0..count {
                self.block(block + i * 0x30, i == 0)?;
            }
            for grouped in std::mem::take(&mut self.queue) {
                match grouped {
                    Grouped::Groups { id, list, count } => {
                        for i in 0..count {
                            self.group(id, list + i * GROUP_SIZE)?;
                        }
                    }
                    Grouped::Events { id, list, count } => self.groupless(id, list, count),
                }
            }
        }
        Ok(())
    }

    /// `used` is false for the lists after the first.
    fn block(&mut self, block: i64, used: bool) -> Result<(), ReadError> {
        let file = self.act.file;
        let mut count = i64::from(file.u32(block + 4)?);
        let entries = self.act.bind(block + 8, 0, "the animations"); // 1426528AB
        if count > 0 && self.act.is_missing(block + 8) {
            // 1426527C0
            self.act.report.fatal(
                "TAE-Count",
                block + 8,
                format!("The file says it has {count} animations but not where they are. The game will likely crash."),
            );
        } else if count > 0 && entries != 0 && self.array(entries, count, ANIMATION_SIZE, "animations")? {
            for i in 0..count {
                self.entry(entries + i * ANIMATION_SIZE, used)?; // 1426528E0
            }
        } else {
            count = 0;
        }

        let groups = self.act.bind(block + 0x10, 0x10, "the animation ID ranges"); // 142652BF2
        let (ranges, range_count) = match groups {
            0 => (0, 0),
            _ => (self.act.bind(groups + 8, 0, "the animation ID ranges"), file.u32(groups)?.into()),
        };
        if range_count > 0 && self.act.is_missing(groups + 8) {
            // 142652790
            self.act.report.fatal(
                "TAE-Count",
                groups + 8,
                format!(
                    "The file says it has {range_count} animation ID ranges but not where they are. The game will likely \
                     crash."
                ),
            );
        } else if range_count == 0
            || ranges != 0 && self.array(ranges, range_count, RANGE_SIZE, "animation ID ranges")?
        {
            for i in 0..range_count {
                self.act.bind(ranges + i * RANGE_SIZE + 8, 0, "an animation ID range's first animation");
            }
            if used {
                self.act.lookup(entries, count, ranges, range_count)?;
            }
        }

        let names = self.act.bind(block + 0x18, 0x10, "the skeleton and SIB names"); // 142652C3C
        if names != 0 {
            self.act.bind(names + 8, 0, "the skeleton and SIB names");
        }
        Ok(())
    }

    /// An animation in the list. `used` is false when the list isn't.
    fn entry(&mut self, entry: i64, used: bool) -> Result<(), ReadError> {
        let (file, game) = (self.act.file, self.act.report.game);
        let id = file.u32(entry)?;
        if game.tae_links && file.u8(entry + 4)? != 0 {
            // NR 1427D0A30: the ID of a time act and of an animation in it
            self.act.report.notice(
                "TAE-Link",
                entry + 4,
                format!(
                    "Animation {id} points at an animation in another time act, which none of {}'s own files do. It was not \
                     checked.",
                    game.name
                ),
            );
            return Ok(());
        }
        let needed = if game.tae_links { 0x2D } else { 0x28 };
        let body = self.act.bind(entry + 8, needed, format_args!("animation {id}'s data"));
        if body == 0 {
            if used && self.act.is_missing(entry + 8) {
                // 1426527B2
                self.act.report.wrong(
                    "TAE-NoData",
                    entry + 8,
                    format!("Animation {id} has no data. The game treats it as if it were not in the file."),
                );
            }
            return Ok(());
        }
        if game.tae_links {
            // NR 1427D0A64: the game marks the data it has converted, and skips what is marked
            if !self.bodies.insert(body) {
                return Ok(());
            }
            let mark = file.u8(body + 0x2C)?;
            if mark != 0 {
                self.act.report.fatal(
                    "TAE-Marked",
                    body + 0x2C,
                    format!(
                        "Animation {id} is marked as already loaded (byte 0x2C is {mark}). The game then leaves its offsets \
                         as they are, and will likely crash when it uses them."
                    ),
                );
                return Ok(());
            }
        }
        self.animation(id, body)
    }

    /// The data of an animation.
    fn animation(&mut self, id: u32, body: i64) -> Result<(), ReadError> {
        let file = self.act.file;
        // 142652906: the game writes the header's version byte over +22, so only 16 bits of the event count are used
        let event_count = file.u32(body + 0x20)?;
        if event_count > u16::MAX.into() {
            self.act.report.fatal(
                "TAE-EventCount",
                body + 0x20,
                format!(
                    "Animation {id} has {event_count} events, and the game can only read 65,535. It will likely crash when \
                     it reaches the others."
                ),
            );
        }
        let list = self.act.bind(body, 0, format_args!("animation {id}'s events"));
        let mut usable = i64::from(event_count as u16);
        if usable > 0 && self.act.is_missing(body) {
            self.act.report.fatal(
                "TAE-Count",
                body,
                format!(
                    "Animation {id} says it has {event_count} events, but not where they are. The game will likely crash."
                ),
            );
        } else if usable > 0
            && list != 0
            && self.array(list, usable, EVENT_SIZE, format_args!("events in animation {id}"))?
        {
            for i in 0..usable {
                self.event(id, list + i * EVENT_SIZE)?;
            }
        } else {
            usable = 0;
        }

        self.act.bind(body + 0x10, 0, format_args!("animation {id}'s times")); // 142652BA6: the table itself is not read
        self.source(id, body, usable > 0)?;
        self.groups(id, body)?;
        if usable > 0 {
            self.queue.push(match list {
                // The C# marks a list of events by a negative offset, which one that is missing can't have. So it reads the
                // start of the file as an event group, which only adds to what was reported above
                0 => Grouped::Groups { id, list, count: 1 },
                _ => Grouped::Events { id, list, count: usable },
            });
        }
        Ok(())
    }

    /// Where an animation comes from: its own file, or another animation.
    fn source(&mut self, id: u32, body: i64, has_events: bool) -> Result<(), ReadError> {
        let file = self.act.file;
        let info = self.act.bind(body + 0x18, 0x10, format_args!("animation {id}'s source info")); // 142652BB6
        if info == 0 {
            // 1401B2D8B
            if has_events && self.act.is_missing(body + 0x18) {
                self.act.report.wrong(
                    "TAE-SourceType",
                    body + 0x18,
                    format!("Animation {id} has no source info. The game never runs the events of such an animation."),
                );
            }
            return Ok(());
        }
        let kind = file.u32(info)?;
        // read to +10: 1401AA320, 1401AA210
        let source = self.act.bind(info + 8, 0x10, format_args!("animation {id}'s source info"));
        if kind > 1 {
            // 1401B2D98
            self.act.report.wrong(
                "TAE-SourceType",
                info,
                format!("Animation {id} has the unknown source type {kind}. The game never runs its events."),
            );
        } else if kind == 1 && (self.act.is_missing(info + 8) || source != 0 && file.i32(source + 8)? < 0) {
            // 1401AA2F0
            self.act.report.wrong(
                "TAE-NoSource",
                info,
                format!("Animation {id} is set to import another animation, but not which one. It gets no events."),
            );
        }
        Ok(())
    }

    fn event(&mut self, id: u32, event: i64) -> Result<(), ReadError> {
        self.events.insert(event);
        let Some((kind, field)) = self.act.event(id, event)? else { return Ok(()) };
        if self.act.report.game.tae_early_events.contains(&kind) {
            // 1401AA41B reads them without a check, while the animations are loaded
            self.act.report.fatal(
                "TAE-NoParameters",
                field,
                format!(
                    "Event {kind} in animation {id} has no parameters. The game will crash when it loads the animations."
                ),
            );
        } else {
            // 14042E792, 14042F740
            self.act.report.wrong(
                "TAE-NoParameters",
                field,
                format!("Event {kind} in animation {id} has no parameters. The game ignores the event."),
            );
        }
        Ok(())
    }

    /// The event groups of an animation, but not yet the events in them.
    fn groups(&mut self, id: u32, body: i64) -> Result<(), ReadError> {
        let count = i64::from(self.act.file.u32(body + 0x24)?);
        let groups = self.act.bind(body + 8, 0, format_args!("animation {id}'s event groups")); // 142652B39
        if count == 0 {
            return Ok(());
        }
        if self.act.is_missing(body + 8) {
            // 142652410
            self.act.report.fatal(
                "TAE-Count",
                body + 8,
                format!(
                    "Animation {id} says it has {count} event groups, but not where they are. The game will likely crash."
                ),
            );
        } else if self.act.report.game.tae_wide_groups && self.act.is_missing(0x10) {
            // NR 1427D0D00
            self.act.report.fatal(
                "TAE-Header",
                0x10,
                "The file has event groups but no file info. The game will crash when it loads it.",
            );
        } else if groups != 0
            && self.array(groups, count, GROUP_SIZE, format_args!("event groups in animation {id}"))?
        {
            self.queue.push(Grouped::Groups { id, list: groups, count });
            for i in 0..count {
                let group = groups + i * GROUP_SIZE;
                self.act.bind(group + 8, 0, format_args!("a list of events in animation {id}"));
                let data = self.act.bind(group + 0x10, 0x10, format_args!("an event group's data in animation {id}"));
                if data != 0 {
                    self.act.bind(data + 8, 0, format_args!("an event group's data in animation {id}"));
                }
            }
        }
        Ok(())
    }

    /// The events in a group.
    fn group(&mut self, id: u32, group: i64) -> Result<(), ReadError> {
        let file = self.act.file;
        let stored = file.i64(group)?;
        if u16::try_from(stored).is_err() {
            // 14265241F, and 142652B60 writes over the byte at +2
            self.act.report.wrong(
                "TAE-EventCount",
                group,
                format!(
                    "An event group in animation {id} has {stored} events, and the game can only read 65,535. The others \
                     never run."
                ),
            );
        }
        let count = i64::from(file.u16(group)?);
        let list = file.i64(group + 8)?;
        if count == 0 {
            return Ok(());
        }
        if list == 0 {
            // 142652440
            self.act.report.fatal(
                "TAE-Count",
                group + 8,
                format!(
                    "An event group in animation {id} says it has {count} events, but not where they are. The game will \
                     likely crash."
                ),
            );
            return Ok(());
        }
        let size = if self.wide_lists { 8 } else { 4 };
        if !self.array(list, count, size, format_args!("events in an event group of animation {id}"))? {
            return Ok(());
        }
        for i in 0..count {
            let at = list + i * size;
            let event = if self.wide_lists { file.i64(at)? } else { file.u32(at)?.into() };
            if !self.events.contains(&event) {
                // 142652443: used as an offset from the file's start
                self.act.report.fatal(
                    "TAE-EventIndex",
                    at,
                    format!(
                        "An event group in animation {id} points at something that is not an event (0x{event:X}). The game \
                         will likely crash when it plays the animation."
                    ),
                );
            } else if !self.grouped.insert(event) {
                self.act.report.notice(
                    "TAE-EventTwice",
                    at,
                    format!(
                        "An event in animation {id} is listed by event groups more than once. The game runs it once for each."
                    ),
                );
            }
        }
        Ok(())
    }

    /// Looks for the events of an animation that are in no group.
    fn groupless(&mut self, id: u32, list: i64, count: i64) {
        for event in (0..count).map(|i| list + i * EVENT_SIZE) {
            if !self.grouped.contains(&event) {
                // 1426523D0
                self.act.report.wrong(
                    "TAE-NoEventGroup",
                    event,
                    format!("An event in animation {id} is in no event group, so the game never runs it."),
                );
            }
        }
    }
}
