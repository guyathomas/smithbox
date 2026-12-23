use std::fmt::Display;

use super::tae::TimeAct;
use crate::{GameFile, GameReadReport, GameReadSeverity, ReadError};

const ANIMATION_SIZE: i64 = 8;
const RANGE_SIZE: i64 = 0xC;
const EVENT_SIZE: i64 = 0xC;
const GROUP_SIZE: i64 = 0xC;

/// Time acts with 32-bit offsets, as Dark Souls Remastered reads them (140443DA0): it copies as many bytes as the header says,
/// then turns each stored offset into a pointer in place. Nothing is validated on the way but two header bytes, where it stops
/// with an error. Unlike later games it runs the events straight from the animation's own list, and an import only concerns the
/// motion.
pub(super) fn check(file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    if !file.has(0, 0x40) {
        report.fatal("TAE-Header", 0, "The file is too short to hold its header. The game will read past its end.");
        return Ok(());
    }
    let act = &mut TimeAct::new(file, report, false);
    act.version()?; // Newer versions have 64-bit offsets
    let (first, second) = (file.u8(0x20)?, file.u8(0x22)?);
    if first < 2 || second < 1 {
        // 140443899, 1404438B2
        act.report.fatal(
            "TAE-Header",
            0x20,
            format!(
                "Header values 0x20 and 0x22 are {first} and {second}. The game needs at least 2 and 1, and stops with an \
                 error otherwise."
            ),
        );
        return Ok(());
    }
    size(act)?;

    let count = i64::from(file.u32(0x14)?);
    let block = list(act, 0x18, count, 0x20, "animation lists")?;
    if count == 0 {
        act.report.wrong(
            "TAE-Header",
            0x14,
            "The file says it has no animation list, so the game finds no animation in it.",
        );
    }
    if block != 0 {
        if count > 1 {
            act.report.wrong(
                "TAE-Header",
                0x14,
                format!("The file has {count} animation lists, and the game only uses the first."),
            );
        }
        for i in 0..count {
            check_block(act, block + i * 0x20, i == 0)?;
        }
    }

    let parts = act.bind(0x1C, 8, "the list of animation lists");
    if parts == 0 {
        return Ok(());
    }
    let count = file.u32(parts)?.into();
    let start = list(act, parts + 4, count, 0x10, "entries in the list of animation lists")?;
    if start != 0 {
        for i in 0..count {
            act.bind(start + i * 0x10 + 8, 0, "an animation list");
        }
    }
    Ok(())
}

/// Whether the header has the length of the file.
fn size(act: &mut TimeAct) -> Result<(), ReadError> {
    let (size, length) = (i64::from(act.file.u32(0xC)?), act.file.len());
    if size < length {
        act.report.fatal(
            "TAE-Size",
            0xC,
            format!(
                "The header says the file is 0x{size:X} bytes long, but it has 0x{length:X}. The game only copies what the \
                 header says, so the end is missing and it will likely crash."
            ),
        );
    } else if size > length {
        act.report.notice(
            "TAE-Size",
            0xC,
            format!(
                "The header says the file is 0x{size:X} bytes long, but it has 0x{length:X}. The game copies unrelated \
                 memory after its end."
            ),
        );
    }
    Ok(())
}

/// Where a counted list starts, or 0 when there is none or it can't be read.
fn list(act: &mut TimeAct, field: i64, count: i64, size: i64, what: impl Display) -> Result<i64, ReadError> {
    let start = act.bind(field, 0, &what);
    if count == 0 {
        return Ok(0);
    }
    if act.is_missing(field) {
        act.report.fatal(
            "TAE-Count",
            field,
            format!("The file says it has {count} of {what}, but not where they are. The game will likely crash."),
        );
    } else if start != 0 && !act.file.has(start, count * size) {
        act.report.fatal(
            "TAE-Count",
            field,
            format!(
                "The file says it has {count} of {what}, but they don't fit in it. The game reads past the end and will \
                 likely crash."
            ),
        );
    } else if start != 0 {
        act.work.take(count)?;
        return Ok(start);
    }
    Ok(0)
}

/// A list of animations. `used` is false for those after the first.
fn check_block(act: &mut TimeAct, block: i64, used: bool) -> Result<(), ReadError> {
    let file = act.file;
    let mut count = file.u32(block + 4)?.into();
    let entries = list(act, block + 8, count, ANIMATION_SIZE, "animations")?;
    if entries == 0 {
        count = 0;
    }
    for i in 0..count {
        let entry = entries + i * ANIMATION_SIZE;
        let id = file.u32(entry)?;
        let body = act.bind(entry + 4, 0x1C, format_args!("animation {id}'s data"));
        if body != 0 {
            animation(act, id, body)?;
        } else if used && act.is_missing(entry + 4) {
            act.report.wrong(
                "TAE-NoData",
                entry + 4,
                format!("Animation {id} has no data. The game treats it as if it were not in the file."),
            );
        }
    }

    let groups = act.bind(block + 0xC, 8, "the animation ID ranges");
    let (ranges, range_count) = match groups {
        0 => (0, 0),
        _ => {
            let count = file.u32(groups)?.into();
            (list(act, groups + 4, count, RANGE_SIZE, "animation ID ranges")?, count)
        }
    };
    if range_count == 0 || ranges != 0 {
        for i in 0..range_count {
            act.bind(ranges + i * RANGE_SIZE + 8, 0, "an animation ID range's first animation");
        }
        if used {
            act.lookup(entries, count, ranges, range_count)?;
        }
    }

    let names = act.bind(block + 0x10, 8, "the skeleton and SIB names");
    if names != 0 {
        act.bind(names + 4, 0, "the skeleton and SIB names");
    }
    Ok(())
}

/// The data of an animation.
fn animation(act: &mut TimeAct, id: u32, body: i64) -> Result<(), ReadError> {
    let file = act.file;
    // The game keeps values of its own in the upper half of both counts
    let event_count = file.u32(body)?;
    if event_count > u16::MAX.into() {
        act.report.fatal(
            "TAE-EventCount",
            body,
            format!(
                "Animation {id} has {event_count} events, and the game can only read 65,535. It will likely crash when it \
                 reaches the others."
            ),
        );
    }
    let usable = i64::from(event_count as u16);
    let events = list(act, body + 4, usable, EVENT_SIZE, format_args!("events in animation {id}"))?;
    let event_count = if events == 0 { 0 } else { usable };
    for i in 0..event_count {
        event(act, id, events + i * EVENT_SIZE)?;
    }
    let is_event = |at: i64| {
        let into = at - events;
        into >= 0 && into % EVENT_SIZE == 0 && into / EVENT_SIZE < event_count
    };

    let count = file.u32(body + 8)?.into();
    let groups = list(act, body + 0xC, count, GROUP_SIZE, format_args!("event groups in animation {id}"))?;
    if groups != 0 {
        for i in 0..count {
            group(act, id, groups + i * GROUP_SIZE, is_event)?;
        }
    }

    act.bind(body + 0x14, 0, format_args!("animation {id}'s times")); // the table itself is not read

    let info = act.bind(body + 0x18, 8, format_args!("animation {id}'s source info"));
    if info == 0 {
        return Ok(());
    }
    act.bind(info + 4, 0xC, format_args!("animation {id}'s source info"));
    if file.u32(info)? == 0 && act.is_missing(info + 4) {
        // 140441178
        act.report.fatal(
            "TAE-NoSource",
            info + 4,
            format!("Animation {id} has a source type but no source info. The game reads it anyway and crashes."),
        );
    }
    Ok(())
}

fn event(act: &mut TimeAct, id: u32, event: i64) -> Result<(), ReadError> {
    if let Some((kind, field)) = act.event(id, event)? {
        // Event 16 (blending) has none in 22 of the game's own time acts, and is looked at with care (140434F70)
        let severity = if kind == 16 { GameReadSeverity::Notice } else { GameReadSeverity::Wrong };
        act.report.add(
            "TAE-NoParameters",
            severity,
            field,
            format!("Event {kind} in animation {id} has no parameters. The game ignores the event."),
        );
    }
    Ok(())
}

/// Only cutscenes have groups, and are played through them (140445F70)
fn group(act: &mut TimeAct, id: u32, group: i64, is_event: impl Fn(i64) -> bool) -> Result<(), ReadError> {
    let count = act.file.u16(group)?.into();
    let indices = list(act, group + 4, count, 4, format_args!("events in an event group of animation {id}"))?;
    if indices != 0 {
        for i in 0..count {
            let at = indices + i * 4;
            let event = act.file.u32(at)?;
            if !is_event(event.into()) {
                act.report.fatal(
                    "TAE-EventIndex",
                    at,
                    format!(
                        "An event group in animation {id} points at something that is not an event (0x{event:X}). The game \
                         will likely crash when it plays the cutscene."
                    ),
                );
            }
        }
    }
    let data = act.bind(group + 8, 8, format_args!("an event group's data in animation {id}"));
    if data != 0 {
        act.bind(data + 4, 0, format_args!("an event group's data in animation {id}"));
    }
    Ok(())
}
