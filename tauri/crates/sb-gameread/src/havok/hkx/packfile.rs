use std::collections::HashMap;

use sb_io::encoding::decode_ascii;

use super::classes_2014::CLASSES;
use super::{Effort, HkxObjects, Item};
use crate::{GameFile, GameReadReport, ReadError};

pub(crate) const MAGIC: u32 = 0x57E0_E057;
const MAGIC_2: u32 = 0x10C0_C010;
const SECTION_SIZE: i64 = 0x40;

/// The objects of a Havok packfile, read as DarkSoulsIII.exe reads it in place: it copies the sections one after another
/// (141570C70, 1415718F0) and turns the positions in three lists into pointers (1415719E0, 141571A50) and classes
/// (141571B00). Nothing is compared with the size of the file. Animations are loaded even if the check for that (141571720)
/// says no.
pub(super) struct Packfile<'a> {
    file: GameFile<'a>,
    /// The section with the objects
    objects: Section,
    /// Where the pointers at some positions lead
    pointers: HashMap<i32, i32>,
    classes: HashMap<i32, &'a [u8]>,
    /// Position of the first object
    root: i32,
}

/// The objects end where the first list starts. All positions are from the start of the section.
#[derive(Debug, Clone, Copy)]
struct Section {
    start: i64,
    local: u32,
    global: u32,
    r#virtual: u32,
    exports: u32,
    end: u32,
}

impl Section {
    fn size(self) -> i64 {
        self.local.into()
    }

    /// The entries of a list. One that starts with -1 is only filling, and the ones after it are still read.
    fn entries(self, file: GameFile<'_>, from: u32, to: u32, size: i64) -> impl Iterator<Item = i64> + '_ {
        let count = i64::from(to - from) / size;
        let first = self.start + i64::from(from);
        (0..count).map(move |index| first + index * size).filter(move |at| file.i32(*at) != Ok(-1))
    }
}

struct Loader<'a, 'r> {
    file: GameFile<'a>,
    report: &'r mut GameReadReport,
    /// Whether the game would take the file so far
    usable: bool,
    /// Made with another Havok version, so its objects are not laid out as in the game
    other_version: bool,
    sections: Vec<Section>,
    /// The section with the objects
    contents: usize,
    pointers: HashMap<i32, i32>,
    classes: HashMap<i32, &'a [u8]>,
}

impl<'a> Packfile<'a> {
    /// Checks a packfile. Gives the objects when the game would use them as they are.
    pub fn read(file: GameFile<'a>, report: &mut GameReadReport) -> Result<Option<Self>, ReadError> {
        let mut loader = Loader {
            file,
            report,
            usable: true,
            other_version: false,
            sections: Vec::new(),
            contents: 0,
            pointers: HashMap::new(),
            classes: HashMap::new(),
        };
        loader.read()
    }

    fn item(&self, at: i32) -> Item<'a> {
        Item { class: self.classes.get(&at).copied().unwrap_or_default(), offset: at, count: 1 }
    }
}

impl<'a> HkxObjects<'a> for Packfile<'a> {
    fn start(&self) -> i64 {
        self.objects.start
    }

    fn root(&self) -> Item<'a> {
        self.item(self.root)
    }

    fn root_at(&self) -> i64 {
        0x18
    }

    fn follow(&self, at: i32, report: &mut GameReadReport) -> Result<Option<Item<'a>>, ReadError> {
        if let Some(to) = self.pointers.get(&at) {
            return Ok(Some(self.item(*to)));
        }
        // The place keeps the number that is in the file
        let place = self.start() + i64::from(at);
        let left = self.file.i64(place)?;
        if left != 0 {
            report.fatal(
                "HKX-PatchMissing",
                place,
                format!(
                    "The pointer at 0x{at:X} is not in the file's lists of pointers, so the game uses the number 0x{left:X} as \
                     an address and crashes."
                ),
            );
        }
        Ok(None)
    }

    fn array(&self, at: i32, size: i32, report: &mut GameReadReport) -> Result<Item<'a>, ReadError> {
        let place = self.start() + i64::from(at) + 8;
        let count = self.file.i32(place)?;
        let Some(item) = self.follow(at, report)? else {
            if count != 0 {
                report.fatal(
                    "HKX-Items",
                    place,
                    format!(
                        "A list at 0x{at:X} says it has {count} entries, but not where they are. The game crashes when it reads \
                         them."
                    ),
                );
            }
            return Ok(Item::default());
        };
        if count >= 0 && i64::from(item.offset) + i64::from(count) * i64::from(size) <= self.objects.size() {
            return Ok(Item { count, ..item });
        }
        report.fatal(
            "HKX-Items",
            place,
            format!(
                "A list at 0x{at:X} says it has {count} entries, which don't fit in the file. The game reads other memory as \
                 entries."
            ),
        );
        Ok(Item::default())
    }
}

impl<'a> Loader<'a, '_> {
    fn refuse(&mut self, rule: &'static str, at: i64, message: impl Into<String>) {
        self.usable = false;
        self.report.fatal(rule, at, message.into());
    }

    fn read(&mut self) -> Result<Option<Packfile<'a>>, ReadError> {
        if !self.header()? || !self.sections()? {
            return Ok(None);
        }

        let mut effort = Effort::default();
        for index in 0..self.sections.len() {
            self.local_pointers(index)?;
            self.global_pointers(index)?;
            self.object_classes(index, &mut effort)?;
        }
        if !self.usable {
            return Ok(None);
        }

        let objects = self.sections[self.contents];
        let root = self.file.u32(0x1C)?; // 141570E02: where the contents are
        if i64::from(root) >= objects.size() {
            self.refuse(
                "HKX-Root",
                0x1C,
                format!(
                    "The first object is said to be at 0x{root:X}, but there are only 0x{:X} bytes of objects. The game will \
                     likely crash.",
                    objects.size()
                ),
            );
        }
        if !self.usable || self.other_version {
            return Ok(None);
        }
        Ok(Some(Packfile {
            file: self.file,
            objects,
            pointers: std::mem::take(&mut self.pointers),
            classes: std::mem::take(&mut self.classes),
            root: root as i32,
        }))
    }

    /// Whether the game takes the header.
    fn header(&mut self) -> Result<bool, ReadError> {
        let file = self.file;
        if file.len() < 0x40 || file.u32(0)? != MAGIC || file.u32(4)? != MAGIC_2 {
            // 1415717A8, 1415717B1
            self.refuse("HKX-Magic", 0, "The file is not a Havok packfile, the only Havok format the game reads.");
            return Ok(false);
        }

        // 1415717BE..14157182B: pointer size, byte order, and how classes are padded
        let layout = file.span(0x10, 4)?;
        if layout != [8, 1, 0, 1] {
            let layout = layout.iter().map(|byte| format!("{byte:02X}")).collect::<String>();
            self.refuse(
                "HKX-Layout",
                0x10,
                format!(
                    "The file is laid out for another platform ({layout}, not 08010001). The game reads its objects from the \
                     wrong places."
                ),
            );
            return Ok(false);
        }

        // 141593AB0: only this one has section headers of 0x40 bytes, after the length at 3E
        let format = file.u32(0x0C)?;
        if format != 0x0B {
            self.refuse(
                "HKX-PackVersion",
                0x0C,
                format!(
                    "The packfile format is version {format}. The game looks for the sections of version 11 in another place."
                ),
            );
            return Ok(false);
        }

        let text = file.span(0x28, 0x10)?;
        let version = text.split(|byte| *byte == 0).next().unwrap_or_default();
        let wanted = self.report.game.havok.build().version;
        // 1412D53A0: the whole text is compared
        if version != wanted.as_bytes() {
            self.other_version = true;
            self.report.notice(
                "HKX-OldVersion",
                0x28,
                format!(
                    "The file was made with Havok {}, and the game has {wanted}. Its objects were not checked.",
                    decode_ascii(version)
                ),
            );
        }
        Ok(true)
    }

    /// Whether the sections are where the header says.
    fn sections(&mut self) -> Result<bool, ReadError> {
        let file = self.file;
        let count = file.i32(0x14)?;
        let headers = 0x40 + i64::from(file.u16(0x3E)?); // 141593AE1
        if count < 1 || !file.has(headers, i64::from(count) * SECTION_SIZE) {
            self.refuse(
                "HKX-Section",
                0x14,
                format!(
                    "The file says it has {count} sections, but their headers don't fit in it. The game will likely crash."
                ),
            );
            return Ok(false);
        }

        let contents = file.i32(0x18)?;
        if contents < 0 || contents >= count {
            self.refuse(
                "HKX-Section",
                0x18,
                format!(
                    "The objects are said to be in section {contents}, but there are only {count}. The game never finds them."
                ),
            );
            return Ok(false);
        }
        self.contents = contents as usize;

        let mut before = 0; // what the game has copied so far
        for index in 0..count {
            let at = headers + i64::from(index) * SECTION_SIZE;
            let section = Section {
                start: file.u32(at + 0x14)?.into(),
                local: file.u32(at + 0x18)?,
                global: file.u32(at + 0x1C)?,
                r#virtual: file.u32(at + 0x20)?,
                exports: file.u32(at + 0x24)?,
                end: file.u32(at + 0x2C)?,
            };
            let parts = [section.local, section.global, section.r#virtual, section.exports, section.end];
            if !parts.is_sorted() || !file.has(section.start, section.end.into()) {
                let name = file.ascii(at)?;
                self.refuse(
                    "HKX-Section",
                    at + 0x14,
                    format!(
                        "Section {index} ({name}) has parts that overlap or go past the end of the file. The game copies what is \
                         there in memory and will likely crash."
                    ),
                );
                return Ok(false);
            }

            // 141570E22: the sections are packed without padding, into a block that is on a multiple of 16
            if index == contents && before % 16 != 0 && section.size() > 0 {
                self.report.fatal(
                    "HKX-Align",
                    at + 0x14,
                    "The sections before the objects don't fill a multiple of 16 bytes, so in memory the objects are not on one \
                     either. The game crashes on the first aligned read.",
                );
            }
            before += section.size() + i64::from(section.end - section.exports);
            self.sections.push(section);
        }
        Ok(true)
    }

    /// The position in the section at which an entry changes something, or `None` when it isn't in it.
    fn source(&mut self, entry: i64, section: Section, what: &str) -> Result<Option<i32>, ReadError> {
        let from = self.file.i32(entry)?;
        if from >= 0 && i64::from(from) + 8 <= section.size() {
            return Ok(Some(from));
        }
        self.refuse(
            "HKX-Patch",
            entry,
            format!(
                "The list of {what} has position 0x{from:X}, outside the 0x{:X} bytes of its section. The game writes there \
                 anyway, over something else in memory.",
                section.size()
            ),
        );
        Ok(None)
    }

    // 1415719E0
    fn local_pointers(&mut self, index: usize) -> Result<(), ReadError> {
        let section = self.sections[index];
        for entry in section.entries(self.file, section.local, section.global, 8) {
            let Some(from) = self.source(entry, section, "pointers")? else { return Ok(()) };
            let to = self.file.i32(entry + 4)?;
            if to < 0 || i64::from(to) > section.size() {
                self.refuse(
                    "HKX-Patch",
                    entry + 4,
                    format!(
                        "A pointer leads to 0x{to:X}, outside the 0x{:X} bytes of its section. The game reads other memory there.",
                        section.size()
                    ),
                );
                return Ok(());
            }
            if index == self.contents {
                self.pointers.insert(from, to);
            }
        }
        Ok(())
    }

    // 141571A50
    fn global_pointers(&mut self, index: usize) -> Result<(), ReadError> {
        let section = self.sections[index];
        for entry in section.entries(self.file, section.global, section.r#virtual, 12) {
            let Some(from) = self.source(entry, section, "links between objects")? else { return Ok(()) };
            let (target, to) = (self.file.i32(entry + 4)?, self.file.i32(entry + 8)?);
            if to < 0 || self.section(target).is_none_or(|target| i64::from(to) > target.size()) {
                self.refuse(
                    "HKX-Patch",
                    entry + 4,
                    format!(
                        "A link between objects leads to 0x{to:X} in section {target}, which is not in the file. The game reads \
                         other memory there."
                    ),
                );
                return Ok(());
            }
            if index != self.contents {
                continue;
            }
            if target as usize != self.contents {
                self.usable = false;
                self.report.notice(
                    "HKX-Sections",
                    entry + 4,
                    "The objects are spread over several sections, which none of the game's own files do. They were not checked.",
                );
                return Ok(());
            }
            self.pointers.insert(from, to);
        }
        Ok(())
    }

    // 141571B00
    fn object_classes(&mut self, index: usize, effort: &mut Effort) -> Result<(), ReadError> {
        let section = self.sections[index];
        for entry in section.entries(self.file, section.r#virtual, section.exports, 12) {
            let Some(from) = self.source(entry, section, "objects")? else { return Ok(()) };
            let (target, to) = (self.file.i32(entry + 4)?, self.file.i32(entry + 8)?);
            let names = self.section(target).filter(|names| to >= 0 && i64::from(to) < names.size());
            let Some(names) = names else {
                self.refuse(
                    "HKX-Class",
                    entry + 4,
                    format!(
                        "The class name of an object is at 0x{to:X} in section {target}, which is not in the file. The game \
                         reads other memory there."
                    ),
                );
                return Ok(());
            };

            let name = super::text(self.file, names.start + i64::from(to), effort)?;
            // 141571C15: a class it doesn't find leaves the object without its functions
            if !self.other_version && CLASSES.binary_search_by_key(&name, |known| known.as_bytes()).is_err() {
                self.report.fatal(
                    "HKX-Class",
                    entry + 8,
                    format!(
                        "An object has the class \"{}\", which the game doesn't have. It will likely crash when it uses the \
                         object.",
                        decode_ascii(name)
                    ),
                );
            }
            if index == self.contents {
                self.classes.insert(from, name);
            }
        }
        Ok(())
    }

    fn section(&self, index: i32) -> Option<Section> {
        self.sections.get(usize::try_from(index).ok()?).copied()
    }
}
