use std::collections::hash_map::Entry as Slot;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

/// One kind of entry in a map file, and where its fields are.
#[derive(Debug, Clone, Copy)]
pub struct MsbSection {
    /// The name of the section, by which the game finds it
    pub name: &'static str,
    /// Where in the entry its type is
    pub type_at: i64,
    /// How many types the game knows, or 0 if that was not traced
    pub types: i32,
    /// Fields the game turns from offsets into pointers when they are not 0
    pub pointers: &'static [i64],
    /// Those of them it uses without asking whether they are 0
    pub needed: &'static [i64],
    /// The pointer to the block with the entity ID, or 0, and where in that block the ID is
    pub entity: (i64, i64),
}

/// How a game lays out its map files.
#[derive(Debug, Clone, Copy)]
pub struct MsbLayout {
    pub sections: &'static [MsbSection],
    /// Where in a part the index of its model is
    pub model_at: i64,
    /// The pointer in an event to the block that starts with the indexes of a part and a region, or 0
    pub event_in: i64,
    /// Where the position is in a part and in a region: 9 and 6 floats
    pub vectors: (i64, i64),
    /// The event type of treasures, the pointer to the block with their part, and where in it that is
    pub treasure: Option<(i32, i64, i64)>,
    /// 64-bit offsets and a header. Otherwise 32-bit and none
    pub wide: bool,
    /// UTF-16 names. Otherwise Shift-JIS
    pub utf16: bool,
    /// Where in a region its shape and the pointer to the size of that shape are
    pub shape: (i64, i64),
    /// The type and the model index are smaller in Dark Souls II
    pub small: bool,
}

impl MsbLayout {
    pub(crate) const DEFAULT: Self = Self {
        sections: &[],
        model_at: 0,
        event_in: 0,
        vectors: (0, 0),
        treasure: None,
        wide: true,
        utf16: true,
        shape: (0x10, 0x48),
        small: false,
    };
}

const MODELS: &str = "MODEL_PARAM_ST";
const EVENTS: &str = "EVENT_PARAM_ST";
const REGIONS: &str = "POINT_PARAM_ST";
const PARTS: &str = "PARTS_PARAM_ST";

/// A map file. 140CF92E0 copies it, walks its sections by the offset at the end of each, and finds them by name. It then
/// counts the entries of each type and keeps where the first one is: the entries of a type are read from there on, one after
/// the other. Neither the magic nor any offset is checked. The other games do the same with other fields ([`MsbLayout`]).
pub(crate) struct MsbGameReader;

impl GameFileReader for MsbGameReader {
    fn name(&self) -> &'static str {
        "MsbGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok(without_end(name, ".msb").is_some())
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let game = report.game;
        let Some(layout) = &game.msb else { return Ok(()) };

        let is_msb = file.has(0, 0x10) && file.starts_with(b"MSB ");
        if is_msb != layout.wide || !file.has(0, 0x10) {
            let message =
                format!("This is not a map file of {}. The game doesn't check this and will likely crash.", game.name);
            report.fatal("MSB-Format", 0, message);
            return Ok(());
        }

        let mut map = Map { file, layout, sections: HashMap::new(), report };
        if !map.find_sections()? {
            return Ok(());
        }
        // 140CF26D0, 140CF8F00, 140CF8BD0
        for section in [MODELS, REGIONS, PARTS] {
            if !map.sections.contains_key(section) {
                let message = format!("The section {section} is missing. The game uses it without checking.");
                map.report.fatal("MSB-Missing", 0, message);
            }
        }
        if !map.sections.contains_key(EVENTS) {
            let message = format!("The section {EVENTS} is missing, so the map has no events.");
            map.report.wrong("MSB-Missing", 0, message);
        }
        for section in layout.sections {
            map.check_section(section)?;
        }
        Ok(())
    }
}

struct Map<'a, 'r> {
    file: GameFile<'a>,
    layout: &'static MsbLayout,
    /// Where the sections of the layout are that the file has, and how many entries each has
    sections: HashMap<&'static str, (i64, i64)>,
    report: &'r mut GameReadReport,
}

/// An entry whose fields are in the file.
struct Entry<'a> {
    section: &'static MsbSection,
    index: i64,
    at: i64,
    name: Name<'a>,
}

impl fmt::Display for Entry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} ({} {})", self.name, self.section.name, self.index)
    }
}

/// A name in the file, without its end. A message about something that can be in the file many times counts the name again, as it
/// was only read once.
#[derive(Clone, Copy)]
struct Name<'a> {
    bytes: &'a [u8],
    utf16: bool,
}

impl fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use fmt::Write;
        if !self.utf16 {
            return self.bytes.iter().try_for_each(|&byte| f.write_char(if byte > 0x7E { '?' } else { byte.into() }));
        }
        let units = self.bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
        char::decode_utf16(units).try_for_each(|unit| f.write_char(unit.unwrap_or(char::REPLACEMENT_CHARACTER)))
    }
}

impl<'a> Map<'a, '_> {
    /// The size of an offset.
    fn width(&self) -> i64 {
        if self.layout.wide {
            8
        } else {
            4
        }
    }

    fn offset(&self, at: i64) -> Result<i64, ReadError> {
        if self.layout.wide {
            self.file.i64(at)
        } else {
            Ok(self.file.u32(at)?.into())
        }
    }

    /// `None` when it is not in the file or has no end.
    fn name(&self, at: i64) -> Result<Option<Name<'a>>, ReadError> {
        let utf16 = self.layout.utf16;
        let bytes = self.file.text(at, if utf16 { 2 } else { 1 })?;
        Ok(bytes.map(|bytes| Name { bytes, utf16 }))
    }

    /// The block that a field of an entry points to, if there is one and this much of it is in the file.
    fn block(&self, entry: i64, field: i64, size: i64) -> Result<Option<i64>, ReadError> {
        let to = self.offset(entry + field)?;
        let block = entry.wrapping_add(to);
        Ok((to != 0 && self.file.has(block, size)).then_some(block))
    }

    /// Where in a section the offsets of its entries are.
    fn list(&self) -> i64 {
        if self.layout.wide {
            0x10
        } else {
            0xC
        }
    }

    /// False when the rest of the file can't be read.
    fn find_sections(&mut self) -> Result<bool, ReadError> {
        let (count_at, name_at) = if self.layout.wide { (4, 8) } else { (8, 4) };
        let (width, list) = (self.width(), self.list());
        let mut seen = HashSet::new();
        let mut at = if self.layout.wide { self.file.u32(8)?.into() } else { 0 };
        loop {
            if !self.file.has(at, list + width) || !seen.insert(at) {
                let message = "The list of sections runs in a circle or leaves the file.";
                self.report.fatal("MSB-Sections", at, message);
                return Ok(false);
            }
            // The last one is where the next section is
            let count = i64::from(self.file.i32(at + count_at)?) - 1;
            if count < 0 || !self.file.has(at + list, (count + 1) * width) {
                let message = format!("A section says it has {count} entries, but they do not fit in the file.");
                self.report.fatal("MSB-Sections", at, message);
                return Ok(false);
            }
            let Some(name) = self.name(self.offset(at + name_at)?)? else {
                self.report.fatal("MSB-Sections", at, "The name of a section is outside the file.");
                return Ok(false);
            };
            let name = name.to_string();
            if let Some(section) = self.layout.sections.iter().find(|section| section.name == name) {
                // Of two with the same name, the game keeps the last
                self.sections.insert(section.name, (at, count));
            }
            at = self.offset(at + list + count * width)?;
            if at == 0 {
                return Ok(true);
            }
        }
    }

    fn check_section(&mut self, section: &'static MsbSection) -> Result<(), ReadError> {
        let Some(&(at, count)) = self.sections.get(section.name) else { return Ok(()) };
        let mut last = None;
        let mut types = HashSet::new();
        let mut ids = HashMap::new();
        for index in 0..count {
            let slot = at + self.list() + index * self.width();
            let Some(entry) = self.entry(section, index, slot)? else { continue };
            if !self.check_pointers(&entry)? {
                continue;
            }

            let type_at = entry.at + section.type_at;
            let kind = if self.layout.small { self.file.u8(type_at)?.into() } else { self.file.i32(type_at)? };
            // Vanilla has -1, which is as unknown to the game, for "other"
            if section.types > 0 && kind >= section.types {
                let message = format!("{entry} has type {kind}, which the game doesn't know. It ignores the entry.");
                self.report.wrong("MSB-Type", type_at, message);
            } else if section.types > 0 && kind >= 0 && last != Some(kind) && !types.insert(kind) {
                let message = format!(
                    "{entry} is apart from the other entries of its type ({kind}). The game expects them in one row and \
                     takes others in their place."
                );
                self.report.wrong("MSB-TypeOrder", slot, message);
            }
            last = Some(kind);

            self.check_entity_id(&entry, kind, &mut ids)?;
            match section.name {
                PARTS => self.check_part(&entry)?,
                REGIONS => self.check_region(&entry)?,
                EVENTS => self.check_event(&entry, kind)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// The entry whose offset is at `slot`, or `None` when it can't be read.
    fn entry(&mut self, section: &'static MsbSection, index: i64, slot: i64) -> Result<Option<Entry<'a>>, ReadError> {
        let at = self.offset(slot)?;
        let size = section.pointers.iter().max().map_or(0, |last| last + self.width()).max(section.type_at + 4);
        if at == 0 || !self.file.has(at, size) {
            let message = format!("Entry {index} of {} is outside the file.", section.name);
            self.report.fatal("MSB-Entry", slot, message);
            return Ok(None);
        }
        let Some(name) = self.name(at.wrapping_add(self.offset(at)?))? else {
            let message = format!("The name of entry {index} of {} is outside the file.", section.name);
            self.report.fatal("MSB-Name", at, message);
            return Ok(None);
        };
        Ok(Some(Entry { section, index, at, name }))
    }

    /// False when the game can't follow one of them.
    fn check_pointers(&mut self, entry: &Entry) -> Result<bool, ReadError> {
        let mut is_whole = true;
        for &field in entry.section.pointers {
            let at = entry.at + field;
            let to = self.offset(at)?;
            if to != 0 && !self.file.has(entry.at.wrapping_add(to), 4) {
                self.file.count(entry.name.bytes.len())?;
                let message = format!("{entry} points to data outside the file (field 0x{field:X}).");
                self.report.fatal("MSB-Pointer", at, message);
                is_whole = false;
            } else if to == 0 && entry.section.needed.contains(&field) {
                let message = format!(
                    "{entry} is missing data the game uses without checking (field 0x{field:X}). The game will likely crash."
                );
                self.report.fatal("MSB-NoData", at, message);
                is_whole = false;
            }
        }
        Ok(is_whole)
    }

    /// `ids` has the first entry for each type and ID.
    fn check_entity_id(
        &mut self,
        entry: &Entry<'a>,
        kind: i32,
        ids: &mut HashMap<(i32, u32), Name<'a>>,
    ) -> Result<(), ReadError> {
        let (field, id_at) = entry.section.entity;
        if field == 0 {
            return Ok(());
        }
        let Some(block) = self.block(entry.at, field, id_at + 4)? else { return Ok(()) };
        let id = self.file.u32(block + id_at)?;
        if id == 0 || id == u32::MAX {
            return Ok(());
        }
        // 140CF8AD0 and 140CF8DF0 stop at the first
        match ids.entry((kind, id)) {
            Slot::Vacant(slot) => {
                slot.insert(entry.name);
            }
            Slot::Occupied(first) => {
                self.file.count(first.get().bytes.len())?;
                let message = format!(
                    "{entry} has the same entity ID ({id}) as {}. The game finds only the first of them by it.",
                    first.get()
                );
                self.report.add("MSB-EntityId", self.report.game.msb_shared_ids, block + id_at, message);
            }
        }
        Ok(())
    }

    fn check_part(&mut self, entry: &Entry) -> Result<(), ReadError> {
        let at = entry.at + self.layout.model_at;
        let model = if self.layout.small { self.file.i16(at)?.into() } else { self.file.i32(at)? };
        self.check_reference(entry, at, model, MODELS, "model");
        self.check_numbers(entry, entry.at + self.layout.vectors.0, 9)
    }

    fn check_region(&mut self, entry: &Entry) -> Result<(), ReadError> {
        self.check_numbers(entry, entry.at + self.layout.vectors.1, 6)?;
        let (shape_at, size_at) = self.layout.shape;
        if !self.layout.small
            && (1..=5).contains(&self.file.i32(entry.at + shape_at)?)
            && self.offset(entry.at + size_at)? == 0
        {
            // 140E87650, 140E13A80
            let message =
                format!("{entry} has a shape, but not its size. The game will likely crash when it uses the region.");
            self.report.fatal("MSB-NoData", entry.at + size_at, message);
        }
        Ok(())
    }

    fn check_event(&mut self, entry: &Entry, kind: i32) -> Result<(), ReadError> {
        if self.layout.event_in == 0 {
            return Ok(());
        }
        let Some(common) = self.block(entry.at, self.layout.event_in, 8)? else { return Ok(()) };
        self.check_reference(entry, common, self.file.i32(common)?, PARTS, "part");
        self.check_reference(entry, common + 4, self.file.i32(common + 4)?, REGIONS, "region");
        if let Some((_, field, part_at)) = self.layout.treasure.filter(|(treasure, ..)| *treasure == kind) {
            if let Some(block) = self.block(entry.at, field, part_at + 4)? {
                self.check_reference(entry, block + part_at, self.file.i32(block + part_at)?, PARTS, "part");
            }
        }
        Ok(())
    }

    fn check_reference(&mut self, entry: &Entry, at: i64, index: i32, of: &str, kind: &str) {
        let count = self.sections.get(of).map_or(0, |(_, count)| *count);
        // 140CF26D0 and the like take it as none. -1 is none in vanilla too
        if i64::from(index) >= count || index < -1 {
            let message =
                format!("{entry} uses {kind} {index}, which isn't in the map. The game acts as if it had none.");
            self.report.wrong("MSB-Reference", at, message);
        }
    }

    fn check_numbers(&mut self, entry: &Entry, start: i64, count: i64) -> Result<(), ReadError> {
        for at in (0..count).map(|index| start + index * 4) {
            if !self.file.f32(at)?.is_finite() {
                let message = format!(
                    "{entry} has a position, rotation or scale that is not a number, so it has no place in the map."
                );
                self.report.wrong("MSB-Number", at, message);
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sb_containers::Game;

    use super::PARTS;
    use crate::{testing, ReadError};

    #[test]
    fn a_long_name_does_not_take_minutes() {
        // One section, whose first entry is at 0x100 with a name that goes on to the end of the file
        const LONG: u32 = 100_000;
        let check = |section: &str, count: u32, others: u32, numbers: &[(u32, u32)]| {
            let mut data = vec![0; 300_000];
            let end = data.len() - 2;
            data[LONG as usize..end].fill(1);
            for (index, unit) in section.bytes().enumerate() {
                data[0x340 + index * 2] = unit;
            }
            let start = [(0, u32::from_le_bytes(*b"MSB ")), (8, 0x400), (0x404, count + 1), (0x408, 0x340)];
            let entries = (0..count).map(|index| (0x410 + index * 8, if index == 0 { 0x100 } else { others }));
            for (at, number) in
                start.into_iter().chain(entries).chain([(0x100, LONG - 0x100)]).chain(numbers.iter().copied())
            {
                data[at as usize..][..4].copy_from_slice(&number.to_le_bytes());
            }
            let report = testing::read("MsbGameReader", Game::Er, "a.msb", &data);
            assert!(matches!(report, Err(ReadError::Failed(_))), "{report:?}");
        };
        // The name of all entries
        check("LAYER_PARAM_ST", 10_000, 0x100, &[]);
        // Of fewer, whose offsets all lead outside
        check(
            PARTS,
            150,
            0x100,
            &[0x50, 0x58, 0x60, 0x68, 0x70, 0x78, 0x80, 0x88, 0x90, 0x98, 0xA0].map(|at| (0x100 + at, u32::MAX)),
        );
        // Of the first one, which has the entity ID of all others
        check(PARTS, 10_000, 0x200, &[(0x160, 0x200), (0x260, 0x100), (0x300, 7)]);
    }
}
