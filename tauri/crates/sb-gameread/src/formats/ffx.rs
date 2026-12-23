use sb_io::encoding::decode_ascii;

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

/// What kind of older effect file (FFX) a game takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FfxKind {
    #[default]
    None,
    /// A tree of nodes with a list of its offsets
    Nodes,
    /// A stream of objects with class names
    Objects,
}

/// Effects (FFX) as the older games read them. Dark Souls Remastered takes FXR files of the first kind: 140536880, 140F60450
/// (makes a copy with the offsets turned into pointers, and node types into classes by the table at 141CFCE40).
/// Dark Souls II takes a stream of objects: 140F11630 (header, class names), 140F11520 (skips what is left of an object),
/// 140F8B860 (parameter types). Only the 64-bit exe was read.
pub(crate) struct FfxGameReader;

impl GameFileReader for FfxGameReader {
    fn name(&self) -> &'static str {
        "FfxGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(without_end(name, ".ffx").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        match report.game.ffx {
            FfxKind::None => Ok(()),
            FfxKind::Nodes => check_nodes(file, report),
            FfxKind::Objects => Objects { file, report, classes: Vec::new(), is_broken: false }.check(),
        }
    }
}

const NODE_TYPES: u32 = 141;

fn check_nodes(file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    if !file.has(0, 0x20) || !file.starts_with(b"FXR\0") || file.u8(0x1C)? != 1 || file.u32(4)? > 0x1FFFF {
        report.fatal(
            "FFX-Format",
            0,
            "This is not an effect file of this game. The game would refuse it, and the effect wouldn't show.",
        );
        return Ok(());
    }

    let first = file.i64(8)?;
    let [table, pointers, nodes] = [file.u32(0x10)?, file.u32(0x14)?, file.u32(0x18)?].map(i64::from);
    // The game copies what is between the two
    if first < 0x20 || first.wrapping_add(8) > table || !file.has(table, (pointers + nodes) * 8) {
        report.fatal(
            "FFX-Data",
            8,
            "The file is cut short, or its header is damaged. The game doesn't check this and will likely crash.",
        );
        return Ok(());
    }
    let is_outside = |at: i64| at < first || at.wrapping_add(8) > table;

    // The first one is the header's own
    for i in 1..pointers {
        let at = file.i64(table + i * 8)?;
        if is_outside(at) {
            report.fatal(
                "FFX-Data",
                table + i * 8,
                "The list of links has one outside the data. The game doesn't check this and will likely crash.",
            );
            return Ok(());
        }
        let to = file.i64(at)?;
        if to < first || to >= table {
            report.fatal(
                "FFX-Data",
                at,
                format!(
                    "A part of the effect is said to be at 0x{to:X}, which is outside the data. The game doesn't check this \
                     and will likely crash."
                ),
            );
            return Ok(());
        }
    }

    for i in pointers..pointers + nodes {
        let at = file.i64(table + i * 8)?;
        if is_outside(at) {
            report.fatal(
                "FFX-Data",
                table + i * 8,
                "The list of nodes has one outside the data. The game doesn't check this and will likely crash.",
            );
            return Ok(());
        }
        let kind = file.i32(at)?;
        if kind as u32 >= NODE_TYPES {
            report.fatal(
                "FFX-NodeType",
                at,
                format!(
                    "A node has type {kind}, but the game only has types 0 to {}. The game doesn't check this and will \
                     crash.",
                    NODE_TYPES - 1
                ),
            );
        }
    }
    Ok(())
}

/// The stream of objects, each with the number of its class, a version and its length. The first thing that doesn't fit ends
/// the check, because nothing after it can be found.
struct Objects<'a, 'r> {
    file: GameFile<'a>,
    report: &'r mut GameReadReport,
    classes: Vec<&'a [u8]>,
    is_broken: bool,
}

impl Objects<'_, '_> {
    fn check(&mut self) -> Result<(), ReadError> {
        if !self.file.has(0, 0x17) || !self.file.starts_with(b"DLsE") {
            self.report.fatal(
                "FFX-Format",
                0,
                "This is not an effect file of this game. The game can't load it, and will likely crash.",
            );
            return Ok(());
        }
        let version = self.file.u16(5)?;
        if version != 3 {
            self.report.fatal(
                "FFX-Version",
                5,
                format!(
                    "The file has format version {version}, but the effects of this game have 3. The game can't load it, \
                     and will likely crash."
                ),
            );
            return Ok(());
        }

        let mut at = 0x17;
        for _ in 0..self.file.u16(0x15)? {
            if !self.file.has(at, 4) || !self.file.has(at + 4, self.file.u32(at)?.into()) {
                self.set_broken(at, "The list of class names is cut short.");
                return Ok(());
            }
            let length = i64::from(self.file.u32(at)?);
            self.classes.push(self.file.span(at + 4, length)?);
            at += 4 + length;
        }

        let end = self.file.len();
        let Some((mut at, end)) = self.object(&mut at, end, "FXSerializableEffect", 5)? else { return Ok(()) };
        at += 28; // the ID, and counts that are always the same
        self.parameters(&mut at, end)?;
        self.parameters(&mut at, end)?;
        self.states(&mut at, end)?;
        self.resources(&mut at, end)
    }

    fn set_broken(&mut self, at: i64, why: &str) {
        if !self.is_broken {
            self.report.fatal("FFX-Data", at, format!("{why} The game can't load the effect, and will likely crash."));
        }
        self.is_broken = true;
    }

    /// The class with this number, from 1.
    fn class(&self, number: u16) -> Option<&[u8]> {
        self.classes.get(usize::from(number).checked_sub(1)?).copied()
    }

    /// Checks the header of the object at `at` and goes to what follows it. Gives where its own data starts and ends, or `None`
    /// when it isn't there or something before it was broken.
    fn object(&mut self, at: &mut i64, end: i64, name: &str, version: i32) -> Result<Option<(i64, i64)>, ReadError> {
        let start = *at;
        if self.is_broken {
            return Ok(None);
        }
        if start + 10 > end {
            self.set_broken(start, &format!("The file ends, or the part around it, where there should be a {name}."));
            return Ok(None);
        }

        let class = self.class(self.file.u16(start)?);
        if class != Some(name.as_bytes()) {
            let found = class.map_or("nothing known".to_owned(), |class| format!("a {}", decode_ascii(class)));
            self.set_broken(start, &format!("There is {found} where there should be a {name}."));
            return Ok(None);
        }
        let length = i64::from(self.file.u32(start + 6)?);
        if length < 10 || start + length > end {
            self.set_broken(start + 6, &format!("A {name} says it takes {length} bytes, which doesn't fit."));
            return Ok(None);
        }
        let found = self.file.i32(start + 2)?;
        if found != version {
            self.report.wrong(
                "FFX-ObjectVersion",
                start + 2,
                format!("A {name} has version {found}, but the game's own is {version}. The game may read it wrong."),
            );
        }
        *at = start + length;
        Ok(Some((start + 10, *at)))
    }

    /// The number of things in the list at `at`, which take this many bytes at least. Goes to the first of them.
    fn count(&mut self, at: &mut i64, end: i64, smallest: i64) -> Result<i64, ReadError> {
        if !self.is_broken && *at + 4 <= end {
            let count = i64::from(self.file.u32(*at)?);
            if *at + 4 + count * smallest <= end {
                *at += 4;
                return Ok(count);
            }
        }
        self.set_broken(*at, "A list says it has more in it than fits.");
        Ok(0)
    }

    fn parameters(&mut self, at: &mut i64, end: i64) -> Result<(), ReadError> {
        let Some((mut at, end)) = self.object(at, end, "FXSerializableParamList", 2)? else { return Ok(()) };
        let count = self.count(&mut at, end, 10)?;
        at += 4;
        for _ in 0..count {
            let Some((at, end)) = self.object(&mut at, end, "FXSerializableParam", 2)? else { break };
            self.parameter(at, end)?;
        }
        Ok(())
    }

    fn parameter(&mut self, at: i64, end: i64) -> Result<(), ReadError> {
        if at + 4 > end {
            self.set_broken(at, "A parameter has no type.");
            return Ok(());
        }
        let kind = self.file.i32(at)?;
        // 140F8B860
        if !(1..=95).contains(&kind) {
            self.report.fatal(
                "FFX-ParameterType",
                at,
                format!(
                    "A parameter has type {kind}, but the game only has types 1 to 95. The game can't load the effect, and \
                     will likely crash."
                ),
            );
        }
        Ok(())
    }

    fn states(&mut self, at: &mut i64, end: i64) -> Result<(), ReadError> {
        let Some((mut at, end)) = self.object(at, end, "FXSerializableStateMap", 1)? else { return Ok(()) };
        for _ in 0..self.count(&mut at, end, 10)? {
            let Some((at, end)) = self.object(&mut at, end, "FXSerializableState", 1)? else { break };
            self.state(at, end)?;
        }
        Ok(())
    }

    fn state(&mut self, mut at: i64, end: i64) -> Result<(), ReadError> {
        let actions = self.count(&mut at, end, 10)?;
        let exits = self.count(&mut at, end, 10)?;
        for _ in 0..actions {
            let Some((at, end)) = self.object(&mut at, end, "FXSerializableAction", 1)? else { break };
            self.parameters(&mut (at + 4), end)?;
        }
        for _ in 0..exits {
            let Some((at, end)) = self.object(&mut at, end, "FXSerializableTrigger", 1)? else { break };
            self.object(&mut (at + 4), end, "FXSerializableEvaluatable<dl_int32>", 1)?;
        }
        Ok(())
    }

    fn resources(&mut self, at: &mut i64, end: i64) -> Result<(), ReadError> {
        let Some((mut at, end)) = self.object(at, end, "FXResourceSet", 1)? else { return Ok(()) };
        for _ in 0..5 {
            if at + 6 > end || self.class(self.file.u16(at)?) != Some(b"DLVector") {
                self.set_broken(at, "One of the five resource lists is missing.");
                break;
            }
            at += 2;
            let count = self.count(&mut at, end, 4)?;
            at += count * 4;
        }
        Ok(())
    }
}
