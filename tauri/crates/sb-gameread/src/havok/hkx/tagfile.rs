use std::collections::HashSet;

use sb_io::encoding::decode_ascii;

use super::builds::{Compendium, HavokBuild};
use super::{Effort, HkxObjects, Item};
use crate::{GameFile, GameReadReport, ReadError};

type SectionId = [u8; 4];

const TAG_SECTIONS: &[SectionId] = &[*b"SDKV", *b"DATA", *b"TYPE", *b"INDX", *b"TCRF", *b"TCID", *b"TPAD"];
const INDEX_SECTIONS: &[SectionId] = &[*b"ITEM", *b"PTCH"];

/// The objects of a Havok binary tagfile (TAG0), read as eldenring.exe reads it in place: nested sections (1416B5F20,
/// tables 142DBC6B0..142DBC9F0), the type names, bodies and hashes, the item list and the pointer patches.
pub(super) struct Tagfile<'a> {
    file: GameFile<'a>,
    /// Where DATA starts
    data: i64,
    items_at: i64,
    items: Vec<Item<'a>>,
    /// DATA positions which the game turns into pointers
    patched: HashSet<i32>,
    /// The compendium that has the types, when the file doesn't
    pub compendium_id: u64,
    /// Whether the types are known. They aren't in a compendium that isn't one of the game's own.
    pub has_types: bool,
}

#[derive(Clone, Copy)]
struct Section {
    id: SectionId,
    start: i64,
    end: i64,
}

impl Section {
    fn size(self) -> i64 {
        self.end - self.start
    }
}

/// The sections inside another, each at most once.
struct Sections(Vec<Section>);

impl Sections {
    fn get(&self, id: &SectionId) -> Option<Section> {
        self.0.iter().find(|section| section.id == *id).copied()
    }

    fn starts_after(&self, id: &SectionId, at: i64) -> bool {
        self.get(id).is_some_and(|section| section.start > at)
    }
}

struct TypeInfo<'a> {
    name: &'a [u8],
    parent: usize,
    size: Option<i32>,
    has_parameters: bool,
}

/// What is known of a tagfile while it is read. Broken rules go to the report.
struct Loader<'a, 'r> {
    file: GameFile<'a>,
    report: &'r mut GameReadReport,
    build: &'static HavokBuild,
    /// Whether the game would take the file so far
    usable: bool,
    /// The version that the file says it is from
    version: &'a [u8],
    /// Made with an older Havok version, so the game converts it, and its objects are not laid out as in the game
    other_version: bool,
    /// The compendium a file names (TCRF), or the first ID of a compendium (TCID)
    compendium_id: Option<u64>,
    /// The file's own types (the first is the null type), or empty when it only names a compendium
    types: Vec<TypeInfo<'a>>,
}

impl<'a> Tagfile<'a> {
    /// Checks a tagfile, or a type compendium (TCM0). Gives the objects when the game would use them as they are.
    pub fn read(file: GameFile<'a>, report: &mut GameReadReport) -> Result<Option<Self>, ReadError> {
        let build = report.game.havok.build();
        let mut loader = Loader {
            file,
            report,
            build,
            usable: true,
            version: &[],
            other_version: false,
            compendium_id: None,
            types: Vec::new(),
        };
        loader.read()
    }
}

impl<'a> HkxObjects<'a> for Tagfile<'a> {
    fn start(&self) -> i64 {
        self.data
    }

    fn root(&self) -> Item<'a> {
        self.items[1]
    }

    fn root_at(&self) -> i64 {
        self.items_at + 12
    }

    fn follow(&self, at: i32, report: &mut GameReadReport) -> Result<Option<Item<'a>>, ReadError> {
        let place = self.data + i64::from(at);
        let index = self.file.i32(place)?;
        if index == 0 {
            return Ok(None); // empty arrays are null pointers too
        }
        if self.patched.contains(&at) {
            let item = usize::try_from(index).ok().and_then(|index| self.items.get(index));
            return item.copied().map(Some).ok_or_else(|| ReadError::Failed(format!("There is no item {index}.")));
        }
        // 1416B18A0 only replaces the positions listed in PTCH
        report.fatal(
            "HKX-PatchMissing",
            place,
            format!(
                "The pointer at 0x{at:X} is not in the pointer list (PTCH), so the game uses the number {index} as an address \
                 and crashes."
            ),
        );
        Ok(None)
    }

    // How much there is of each item was checked when the list was read
    fn array(&self, at: i32, _: i32, report: &mut GameReadReport) -> Result<Item<'a>, ReadError> {
        Ok(self.follow(at, report)?.unwrap_or_default())
    }
}

impl<'a> Loader<'a, '_> {
    fn refuse(&mut self, rule: &'static str, at: i64, message: impl Into<String>) {
        self.usable = false;
        self.report.fatal(rule, at, message.into());
    }

    fn read(&mut self) -> Result<Option<Tagfile<'a>>, ReadError> {
        // 1416B3070: "Input does not appear to be a tagfile"
        let Some(root) = self.header(0, self.file.len(), "file")? else { return Ok(None) };
        let is_compendium = root.id == *b"TCM0";

        let top = self.sections(root, TAG_SECTIONS)?;
        if !self.usable {
            return Ok(None);
        }

        if is_compendium {
            match top.get(b"TCID") {
                Some(ids) => self.compendium_ids(ids)?,
                None => self.refuse(
                    "HKX-SectionMissing",
                    root.start,
                    "The compendium has no TCID section, so no animation can find it.",
                ),
            }
        }

        if let Some(version) = top.get(b"SDKV") {
            let version = self.file.span(version.start, version.size())?;
            self.version = &version[..version.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1)];
        }
        if let Some(reference) = top.get(b"TCRF") {
            self.compendium_reference(reference)?;
        }
        if let Some(types) = top.get(b"TYPE") {
            self.types(types)?;
        }

        if !self.usable || !self.has_needed(root, is_compendium, &top) {
            return Ok(None);
        }
        let Some(index) = top.get(b"INDX") else { return Ok(None) };
        let Some(data) = top.get(b"DATA") else {
            return Err(ReadError::Failed("The compendium lists objects, but has none.".to_owned()));
        };

        // ITEM and PTCH use the data and type tables of the sections already read (1416B1570, 1416B18A0)
        if [b"DATA", b"TYPE", b"TCRF"].iter().any(|id| top.starts_after(id, index.start)) {
            self.refuse(
                "HKX-SectionOrder",
                index.start,
                "INDX comes before the data or types it refers to. The game reads the sections in file order.",
            );
            return Ok(None);
        }

        let lists = self.sections(index, INDEX_SECTIONS)?;
        if !self.usable {
            return Ok(None);
        }
        let Some(list) = lists.get(b"ITEM") else {
            self.refuse(
                "HKX-SectionMissing",
                index.start,
                "INDX has no ITEM list, so the game finds no objects in the file.",
            );
            return Ok(None);
        };
        let patches = lists.get(b"PTCH");
        if let Some(early) = patches.filter(|patches| patches.start < list.start) {
            self.refuse("HKX-SectionOrder", early.start, "PTCH comes before ITEM, whose entries it points at.");
            return Ok(None);
        }

        let compendium = self.compendium();
        let type_count = compendium.map_or(self.types.len(), |known| known.names.len());
        let items = self.items(list, data, compendium, type_count)?;
        let patched = match patches {
            Some(patches) if self.usable => self.patches(patches, data, items.len(), type_count)?,
            _ => HashSet::new(),
        };
        if !self.usable || is_compendium || self.other_version {
            return Ok(None);
        }
        Ok(Some(Tagfile {
            file: self.file,
            data: data.start,
            items_at: list.start,
            items,
            patched,
            compendium_id: self.compendium_id.unwrap_or_default(),
            has_types: type_count > 0,
        }))
    }

    /// Whether the parts that the game can't do without are there.
    fn has_needed(&mut self, root: Section, is_compendium: bool, top: &Sections) -> bool {
        if is_compendium {
            if top.get(b"TYPE").is_none() {
                self.refuse("HKX-SectionMissing", root.start, "The compendium has no TYPE section.");
            }
            return self.usable;
        }
        // The section loop has no check that a section was there: the parts are simply null when they are used
        if top.get(b"DATA").is_none() {
            self.refuse("HKX-SectionMissing", root.start, "The file has no DATA section, so the game crashes on it.");
        }
        if top.get(b"INDX").is_none() {
            self.refuse(
                "HKX-SectionMissing",
                root.start,
                "The file has no INDX section, so the game finds no objects in it.",
            );
        }
        if top.get(b"TYPE").is_none() && self.compendium_id.is_none() {
            self.refuse(
                "HKX-SectionMissing",
                root.start,
                "The file has neither types of its own (TYPE) nor the ID of a compendium (TCRF). The game refuses it.",
            );
        }
        self.usable
    }

    // ---- sections -------------------------------------------------------------------------------------------------

    // 1416B5F20: big-endian size with the header in its low 30 bits, then the name. The two high bits are ignored.
    fn header(&mut self, at: i64, end: i64, parent: &str) -> Result<Option<Section>, ReadError> {
        if at + 8 > end {
            self.refuse("HKX-Section", at, format!("{parent} ends in the middle of a section header."));
            return Ok(None);
        }

        let size = i64::from(self.file.u32(at)?.swap_bytes() & 0x3FFF_FFFF);
        let id: SectionId = self.file.u32(at + 4)?.to_le_bytes();
        if parent == "file" && !matches!(&id, b"TAG0" | b"TCM0") {
            self.refuse(
                "HKX-Magic",
                0,
                "The file is not a Havok tagfile (TAG0 or TCM0), the only Havok format the game reads.",
            );
            return Ok(None);
        }

        if size < 8 || at + size > end {
            let id = decode_ascii(&id);
            self.refuse(
                "HKX-Section",
                at,
                format!(
                    "Section {id} says it is 0x{size:X} bytes, which does not fit in the {parent}. The game refuses the file."
                ),
            );
            return Ok(None);
        }

        Ok(Some(Section { id, start: at + 8, end: at + size }))
    }

    // 1416B31F0, 1416B3390: a section seen twice or not in the table refuses the file. Order is not checked.
    fn sections(&mut self, parent: Section, known: &[SectionId]) -> Result<Sections, ReadError> {
        let name = decode_ascii(&parent.id);
        let mut found = Sections(Vec::new());
        let mut at = parent.start;
        while at < parent.end {
            let Some(child) = self.header(at, parent.end, &name)? else { break };
            let id = decode_ascii(&child.id);
            if !known.contains(&child.id) {
                self.refuse(
                    "HKX-SectionUnknown",
                    at,
                    format!("Section '{id}' is not one the game knows inside {name}. It refuses the file."),
                );
            } else if found.get(&child.id).is_none() {
                found.0.push(child);
            } else if !self.build.streamed {
                self.refuse("HKX-SectionTwice", at, format!("Section {id} is there twice. The game refuses the file."));
            }
            at = child.end;
        }
        Ok(found)
    }

    // 1416B0830
    fn compendium_ids(&mut self, section: Section) -> Result<(), ReadError> {
        if section.size() % 8 != 0 || section.size() == 0 {
            self.refuse(
                "HKX-Compendium",
                section.start,
                "The compendium's ID list (TCID) is not a list of 8-byte IDs.",
            );
            return Ok(());
        }
        self.compendium_id = Some(self.file.i64(section.start)? as u64);
        Ok(())
    }

    // 1416B09B0: the ID, then exactly two pointers which must still be zero ("Buffer already inplace loaded")
    fn compendium_reference(&mut self, section: Section) -> Result<(), ReadError> {
        if section.size() != 0x18 {
            self.refuse(
                "HKX-Compendium",
                section.start,
                format!(
                    "The compendium reference (TCRF) is 0x{:X} bytes instead of 0x18. The game refuses the file.",
                    section.size()
                ),
            );
            return Ok(());
        }

        self.compendium_id = Some(self.file.i64(section.start)? as u64);
        if self.file.i64(section.start + 8)? != 0 || self.file.i64(section.start + 16)? != 0 {
            self.refuse(
                "HKX-Compendium",
                section.start + 8,
                "The compendium reference (TCRF) has values where the game puts its own pointers. The game refuses the file.",
            );
        }
        Ok(())
    }

    // ---- types ----------------------------------------------------------------------------------------------------

    fn types(&mut self, section: Section) -> Result<(), ReadError> {
        let parts = self.sections(section, self.build.type_sections)?;
        if !self.usable {
            return Ok(());
        }

        let mut pointers = 0;
        if let Some(table) = parts.get(b"TPTR") {
            self.type_pointers(table)?;
            pointers = table.size() / 8;
        }
        if !self.usable {
            return Ok(());
        }
        let Some(names) = parts.get(b"TNA1").or_else(|| parts.get(b"TNAM")) else {
            self.refuse("HKX-Types", section.start, "The TYPE section has no type names (TNA1).");
            return Ok(());
        };

        let type_names = self.strings(parts.get(b"TSTR").or_else(|| parts.get(b"TST1")))?;
        let field_names = self.strings(parts.get(b"FSTR").or_else(|| parts.get(b"FST1")))?.len();
        self.type_names(names, &type_names)?;
        if !self.usable {
            return Ok(());
        }

        let count = self.types.len();
        // SDT 14167E870: the hashes put their types in the table by number, whatever its size
        if self.build.streamed && pointers < count as i64 && parts.get(b"THSH").is_some() {
            self.refuse(
                "HKX-TypePointers",
                section.start,
                format!(
                    "The type pointer table has {pointers} places for {count} types. The game doesn't check this, and writes \
                     past its end."
                ),
            );
            return Ok(());
        }
        // 1416B6D36, AC6 141E64F7B: the table is enlarged to the number of types, so it may be smaller but not larger
        if !self.build.streamed && pointers > count as i64 {
            self.refuse(
                "HKX-TypePointers",
                section.start,
                format!(
                    "The type pointer table has {pointers} places, but the file only has {count} types. The game's normal \
                     loader refuses the file."
                ),
            );
            return Ok(());
        }

        if let Some(bodies) = parts.get(b"TBDY").or_else(|| parts.get(b"TBOD")) {
            self.type_bodies(bodies, field_names)?;
        }
        if let Some(hashes) = parts.get(b"THSH").filter(|_| self.usable) {
            self.type_hashes(hashes)?;
        }
        Ok(())
    }

    // 1416B1DC0
    fn type_pointers(&mut self, table: Section) -> Result<(), ReadError> {
        if table.size() % 8 != 0 {
            self.refuse(
                "HKX-TypePointers",
                table.start,
                "The type pointer table (TPTR) is not a multiple of 8 bytes. The game's normal loader refuses the file.",
            );
            return Ok(());
        }
        let used =
            self.file.span(table.start, table.size())?.as_chunks::<8>().0.iter().position(|place| *place != [0; 8]);
        if let Some(index) = used {
            self.refuse(
                "HKX-TypePointers",
                table.start + index as i64 * 8,
                "The type pointer table (TPTR) is not empty. The game's normal loader refuses the file as already loaded.",
            );
        }
        Ok(())
    }

    // 1416B7FE0: split at zero bytes. A last string without a terminator is dropped.
    fn strings(&self, section: Option<Section>) -> Result<Vec<&'a [u8]>, ReadError> {
        let Some(section) = section else { return Ok(Vec::new()) };
        let mut strings: Vec<_> = self.file.span(section.start, section.size())?.split(|byte| *byte == 0).collect();
        strings.pop();
        Ok(strings)
    }

    // 1416B71B0
    fn type_names(&mut self, section: Section, strings: &[&'a [u8]]) -> Result<(), ReadError> {
        let mut numbers = Numbers::new(self.file, section);
        let count = numbers.next()?;
        if count < 1 || count > section.size() {
            self.refuse(
                "HKX-Types",
                section.start,
                format!(
                    "The type name list says there are {count} types, more than it has room for. The game refuses the file."
                ),
            );
            return Ok(());
        }

        let string = |index: i64| usize::try_from(index).ok().and_then(|index| strings.get(index)).copied();
        self.types.push(TypeInfo { name: b"", parent: 0, size: None, has_parameters: false });
        for index in 1..count {
            let name = string(numbers.next()?);
            let parameters = numbers.next()?;
            let Some(name) = name.filter(|_| !numbers.bad) else {
                self.refuse(
                    "HKX-Types",
                    numbers.at,
                    format!("Type {index} has a name that is not in the string list. The game refuses the file."),
                );
                return Ok(());
            };

            self.types.push(TypeInfo { name, parent: 0, size: None, has_parameters: parameters > 0 });
            for _ in 0..parameters {
                let is_fine = match string(numbers.next()?).and_then(|name| name.first()) {
                    Some(b't') => (0..count).contains(&numbers.next()?),
                    // A 'v' value can be any 64-bit number
                    first => numbers.next_wide()?.is_some() && first == Some(&b'v'),
                };
                if !is_fine {
                    self.refuse(
                        "HKX-Types",
                        numbers.at,
                        format!(
                            "Type {index} ({}) has a broken template parameter. The game refuses the file.",
                            decode_ascii(name)
                        ),
                    );
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    // 1416B6CA0, 1416B8080, AC6 141E664C0
    fn type_bodies(&mut self, section: Section, field_names: usize) -> Result<(), ReadError> {
        let mut numbers = Numbers::new(self.file, section);
        let mut seen = vec![false; self.types.len()];
        while numbers.at < section.end {
            let id = numbers.next()?;
            if id == 0 {
                continue; // padding
            }
            let is_fine = match self.type_body(id, &mut numbers, &mut seen, field_names)? {
                Body::Read => !numbers.bad,
                Body::Broken => false,
                Body::Attributes => return Ok(()),
            };
            if is_fine {
                continue;
            }
            if self.build.streamed {
                // SDT 14167C19F
                self.report.notice(
                    "HKX-Types",
                    numbers.at,
                    format!(
                        "The body of type {id} is broken. {} skips these when it loads the file, but other tools will not \
                         open it.",
                        self.report.game.name
                    ),
                );
                return Ok(());
            }
            self.refuse(
                "HKX-Types",
                numbers.at,
                format!(
                    "The body of type {id} is broken: a type or name in it does not exist, or it is there twice. The game \
                     refuses the file."
                ),
            );
            return Ok(());
        }
        Ok(())
    }

    fn type_body(
        &mut self,
        id: i64,
        numbers: &mut Numbers,
        seen: &mut [bool],
        field_names: usize,
    ) -> Result<Body, ReadError> {
        let count = self.types.len();
        let is_type = |number: i64| (0..count as i64).contains(&number);
        let parent = numbers.next()?;
        let optional = numbers.next()?;
        if numbers.bad || !is_type(id) || !is_type(parent) || optional > 0xFF || seen[id as usize] {
            return Ok(Body::Broken);
        }
        seen[id as usize] = true;
        let info = &mut self.types[id as usize];
        info.parent = parent as usize;

        let mut is_fine = true;
        if optional & 1 != 0 {
            numbers.next()?; // format
        }
        if optional & 2 != 0 {
            is_fine &= is_type(numbers.next()?); // subtype
        }
        if optional & 4 != 0 {
            numbers.next()?; // version
        }
        if optional & 8 != 0 {
            info.size = i32::try_from(numbers.next()?).ok().filter(|size| *size >= 0);
            numbers.next()?;
        }
        if optional & 0x10 != 0 {
            numbers.next()?; // flags
        }
        if optional & 0x20 != 0 {
            let mut fields = numbers.next()? & 0xFFFF;
            while fields > 0 && is_fine && !numbers.bad {
                fields -= 1;
                let name = numbers.next()?;
                // The 2019 build has one more number after the flags of some fields
                if numbers.next()? & 0x80 != 0 && self.build.field_extras {
                    numbers.next()?;
                }
                numbers.next()?;
                is_fine = (0..field_names as i64).contains(&name) && is_type(numbers.next()?);
            }
        }
        if optional & 0x40 != 0 {
            let mut interfaces = numbers.next()?;
            while interfaces > 0 && is_fine && !numbers.bad {
                interfaces -= 1;
                is_fine = is_type(numbers.next()?);
                numbers.next()?;
            }
        }
        // Attributes (0x80) are not decoded: no file of the game has them
        Ok(match is_fine {
            _ if optional & 0x80 != 0 => Body::Attributes,
            true => Body::Read,
            false => Body::Broken,
        })
    }

    // 1416B3EC0: every hash has to be the one of the game's own type of that name. Only the in-place loader has a
    // handler for THSH, TPTR and PTCH (142DBC8F0, 142DBC910, 142DBCA10): after a refusal the game tries a slower
    // loader that converts types, which was not followed.
    fn type_hashes(&mut self, section: Section) -> Result<(), ReadError> {
        let mut numbers = Numbers::new(self.file, section);
        let count = numbers.next()?;
        if count < 0 || count > section.size() / 5 {
            self.refuse(
                "HKX-Types",
                section.start,
                format!(
                    "The type hash list says it has {count} entries, more than it has room for. The game refuses the file."
                ),
            );
            return Ok(());
        }

        for _ in 0..count {
            let id = numbers.next()?;
            let at = numbers.at;
            let hash = if numbers.bad || at + 4 > section.end { 0 } else { self.file.u32(at)? };
            numbers.at += 4;
            let found = usize::try_from(id).ok().filter(|id| *id > 0 && !numbers.bad).and_then(|id| self.types.get(id));
            let Some(info) = found else {
                self.refuse(
                    "HKX-Types",
                    numbers.at,
                    "The type hash list names a type that does not exist. The game refuses the file.",
                );
                return Ok(());
            };

            let known = self.build.hash(info.name).filter(|known| !info.has_parameters && *known != hash);
            let Some(known) = known else { continue };
            if !self.build.older_versions.iter().any(|version| version.as_bytes() == self.version) {
                let message = format!(
                    "{} has the hash {hash:08X}, but the game's own is {known:08X}: it was made for another Havok version. \
                     The game's normal loader refuses the file.",
                    decode_ascii(info.name)
                );
                self.refuse("HKX-TypeHash", at, message);
            } else if !self.other_version {
                self.other_version = true;
                self.report.notice(
                    "HKX-OldVersion",
                    at,
                    format!(
                        "The file was made with Havok {}, and the game has {}. A few of {}'s own files are like this too, but \
                         the game's normal loader refuses them, so it may not play.",
                        decode_ascii(self.version),
                        self.build.version,
                        self.report.game.name
                    ),
                );
            }
        }
        Ok(())
    }

    // ---- items and patches ----------------------------------------------------------------------------------------

    // 1416B1570
    fn items(
        &mut self,
        section: Section,
        data: Section,
        compendium: Option<&'static Compendium>,
        type_count: usize,
    ) -> Result<Vec<Item<'a>>, ReadError> {
        if section.size() % 12 != 0 && !self.build.streamed {
            self.refuse(
                "HKX-Items",
                section.start,
                "The item list (ITEM) is not a multiple of 12 bytes. The game refuses the file.",
            );
            return Ok(Vec::new());
        }

        let mut effort = Effort::default();
        let mut items = Vec::with_capacity((section.size() / 12) as usize);
        for index in 0..section.size() / 12 {
            let at = section.start + index * 12;
            let bits = self.file.u32(at)?;
            let (kind, id) = (bits >> 28, (bits & 0xFF_FFFF) as usize);
            let (offset, count) = (self.file.i32(at + 4)?, self.file.i32(at + 8)?);
            let class = match compendium {
                Some(known) => known.names.get(id).map_or(&b""[..], |name| name.as_bytes()),
                None => self.types.get(id).map_or(&b""[..], |info| info.name),
            };
            items.push(Item { class, offset, count });
            if index == 0 || kind == 0 {
                continue;
            }

            // Neither the type nor the position is checked, so a wrong one is a read outside the tables
            if id == 0 || (type_count > 0 && id >= type_count) {
                self.refuse(
                    "HKX-ItemType",
                    at,
                    format!(
                        "Item {index} has type {id}, which does not exist. The game doesn't check this and crashes."
                    ),
                );
                continue;
            }
            let size = match compendium {
                Some(known) => known.sizes.get(id).copied().unwrap_or(-1),
                None => self.type_size(id),
            };
            let bytes = i64::from(size.max(0)) * i64::from(count);
            let left = data.size() - i64::from(offset);
            if offset < 0 || count < 0 || left < 0 || bytes > left {
                effort.spend(class.len())?;
                self.refuse(
                    "HKX-ItemRange",
                    at,
                    format!(
                        "Item {index} ({}, {count} at 0x{offset:X}) goes past the end of the data. The game doesn't check this \
                         and reads other memory.",
                        decode_ascii(class)
                    ),
                );
            }
        }

        if items.len() < 2 {
            self.refuse("HKX-Items", section.start, "The item list has no objects.");
        }
        Ok(items)
    }

    // 1416B18A0: {type, count, positions[count]}. Each position in the data holds an item index, which is replaced by a pointer.
    fn patches(
        &mut self,
        section: Section,
        data: Section,
        item_count: usize,
        type_count: usize,
    ) -> Result<HashSet<i32>, ReadError> {
        let mut patched = HashSet::new();
        if section.size() % 4 != 0 {
            self.refuse(
                "HKX-Patch",
                section.start,
                "The pointer list (PTCH) is not a multiple of 4 bytes. The game's normal loader refuses the file.",
            );
            return Ok(patched);
        }

        let mut block = section.start;
        while block + 8 < section.end {
            let id = self.file.i32(block)?;
            let end = block + 8 + i64::from(self.file.u32(block + 4)?) * 4;
            if end > section.end {
                self.refuse(
                    "HKX-Patch",
                    block,
                    "A block of the pointer list (PTCH) goes past its end. The game's normal loader refuses the file.",
                );
                return Ok(patched);
            }
            if id <= 0 || (type_count > 0 && id as usize >= type_count) {
                self.refuse(
                    "HKX-Patch",
                    block,
                    format!(
                        "The pointer list (PTCH) has type {id}, which does not exist. The game doesn't check this and crashes."
                    ),
                );
            }

            for entry in (block + 8..end).step_by(4) {
                let at = self.file.i32(entry)?;
                if at < 0 || i64::from(at) + 8 > data.size() {
                    self.refuse(
                        "HKX-Patch",
                        entry,
                        format!(
                            "The pointer list (PTCH) names position 0x{at:X}, outside the data. The game would write a pointer \
                             there and break other memory."
                        ),
                    );
                    continue;
                }

                patched.insert(at);
                let place = data.start + i64::from(at);
                let item = self.file.i32(place)?;
                if item < 0 || item as usize >= item_count {
                    self.refuse(
                        "HKX-Patch",
                        place,
                        format!(
                            "The pointer at 0x{at:X} names item {item}, but there are {item_count}. The game doesn't check this \
                             and crashes."
                        ),
                    );
                }
            }
            block = end;
        }
        Ok(patched)
    }

    /// The types behind the ID of a compendium, for a file without its own.
    fn compendium(&self) -> Option<&'static Compendium> {
        if self.types.is_empty() {
            self.build.compendium(self.compendium_id?)
        } else {
            None
        }
    }

    // A type without a size of its own (a typedef such as hkQsTransform) has its parent's
    fn type_size(&self, mut id: usize) -> i32 {
        for _ in 0..16 {
            match self.types.get(id) {
                Some(info) if id > 0 => match info.size {
                    Some(size) => return size,
                    None => id = info.parent,
                },
                _ => break,
            }
        }
        -1
    }
}

/// How the reading of a type body went.
enum Body {
    Read,
    Broken,
    /// It has attributes, after which nothing more is read
    Attributes,
}

/// Havok's variable-length numbers (141729FE0), of which the type tables only take those up to 0x7FFFFFFF (1416B4CF0).
struct Numbers<'a> {
    file: GameFile<'a>,
    end: i64,
    at: i64,
    /// Whether one couldn't be read, after which none can
    bad: bool,
}

impl<'a> Numbers<'a> {
    fn new(file: GameFile<'a>, section: Section) -> Self {
        Self { file, end: section.end, at: section.start, bad: false }
    }

    /// The next number, or -1.
    fn next(&mut self) -> Result<i64, ReadError> {
        Ok(match self.next_wide()?.map(i32::try_from) {
            Some(Ok(value)) => value.into(),
            Some(Err(_)) => {
                self.fail();
                -1
            }
            None => -1,
        })
    }

    fn next_wide(&mut self) -> Result<Option<u64>, ReadError> {
        if self.bad || self.at >= self.end {
            self.fail();
            return Ok(None);
        }
        let first = self.file.u8(self.at)?;
        let (extra, bits) = match first {
            0..0x80 => (0, 7),
            0x80..0xC0 => (1, 6),
            0xC0..0xE0 => (2, 5),
            0xE0..0xE8 => (3, 3),
            0xE8..0xF0 => (4, 3),
            0xF0..0xF8 => (7, 3),
            0xF8 => (5, 0),
            0xF9 => (8, 0),
            _ => {
                self.fail();
                return Ok(None);
            }
        };
        if self.at + 1 + extra > self.end {
            self.fail();
            return Ok(None);
        }
        let start = u64::from(first & ((1 << bits) - 1));
        let rest = self.file.span(self.at + 1, extra)?;
        self.at += 1 + extra;
        Ok(Some(rest.iter().fold(start, |value, byte| value << 8 | u64::from(*byte))))
    }

    fn fail(&mut self) {
        self.bad = true;
        self.at = self.at.max(self.end);
    }
}
