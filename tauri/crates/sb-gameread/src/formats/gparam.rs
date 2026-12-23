use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;

use crate::checker::without_end;
use crate::reader::GameFileReader;
use crate::{text, GameFile, GameReadReport, ReadError};

/// Bytes the game steps for each value, by type (ER 141C112C8), or 0 for a type it doesn't know. It has no use for type 16.
const SIZES: [i64; 16] = [0, 1, 2, 4, 8, 1, 2, 4, 8, 4, 8, 1, 16, 16, 16, 4];

/// Graphics settings (GPARAM) as the games read them. Elden Ring: 140B60770 (copies the file), 141A52390 (reads it when it is
/// first used), the reader's methods at 143052448, 141C10460 (fills in the settings).
/// Whether a group or field is one the game knows is not checked: it skips the others.
pub(crate) struct GparamGameReader;

impl GameFileReader for GparamGameReader {
    fn name(&self) -> &'static str {
        "GparamGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok([".gparam", ".fltparam"].iter().any(|end| without_end(name, end).is_some()))
    }

    fn check(&self, _: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let game = report.game;
        let Some(versions) = game.gparam_versions else { return Ok(()) };
        // Dark Souls II has the same with narrow text and no lists of IDs (DS2S 1404C33A0)
        let narrow = versions.first() == Some(&2);

        let magic: &[u8] = if narrow { b"filt" } else { b"f\0i\0l\0t\0" };
        if !file.has(0, 0x50) || !file.starts_with(magic) {
            report.wrong(
                "GPARAM-Format",
                0,
                "This is not a graphics settings file of this game. The game would use none of it, and take its default \
                 settings.",
            );
            return Ok(());
        }

        let version_at = if narrow { 4 } else { 8 };
        let version = file.i32(version_at)?;
        if !versions.contains(&version) {
            let known = versions.iter().map(i32::to_string).collect::<Vec<_>>().join(" or ");
            if narrow {
                let message = format!(
                    "The file has format version {version}, but {} only uses {known}. The game would use none of it, and \
                     take its default settings.",
                    game.name
                );
                report.wrong("GPARAM-Version", version_at, message);
            } else {
                let message = format!(
                    "The file has format version {version}, but {} uses {known}. The game doesn't check this. It would read \
                     the file wrong, and may crash.",
                    game.name
                );
                report.fatal("GPARAM-Version", version_at, message);
            }
            return Ok(());
        }

        Settings { file, narrow, version, fields: Vec::new(), report }.check()
    }
}

struct Settings<'a, 'r> {
    file: GameFile<'a>,
    /// Text of one byte for each character, and a header without the gap after the magic
    narrow: bool,
    version: i32,
    fields: Vec<Field<'a>>,
    report: &'r mut GameReadReport,
}

/// The values of a field.
struct Field<'a> {
    at: i64,
    end: i64,
    key: Key<'a>,
    count: u16,
    size: i64,
}

/// The name of a group or field, without its end. A message about something that can be in the file many times counts the
/// name again, as it was only read once.
#[derive(Clone, Copy)]
struct Key<'a> {
    bytes: &'a [u8],
    narrow: bool,
}

impl fmt::Display for Key<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use fmt::Write;
        if self.narrow {
            return self.bytes.iter().try_for_each(|&byte| f.write_char(byte.into()));
        }
        let units = self.bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
        char::decode_utf16(units).try_for_each(|unit| f.write_char(unit.unwrap_or(char::REPLACEMENT_CHARACTER)))
    }
}

impl<'a> Settings<'a, '_> {
    /// A number of the header, by its place in the files with wide text.
    fn header(&self, at: i64) -> Result<i64, ReadError> {
        Ok(self.file.u32(if self.narrow { at - 4 } else { at })?.into())
    }

    /// `None` when it is not in the file or has no end.
    fn key(&self, at: i64) -> Result<Option<Key<'a>>, ReadError> {
        let bytes = self.file.text(at, if self.narrow { 1 } else { 2 })?;
        Ok(bytes.map(|bytes| Key { bytes, narrow: self.narrow }))
    }

    fn check(mut self) -> Result<(), ReadError> {
        let groups = self.header(0x10)? as i32;
        let table = self.header(0x18)?;
        if groups < 0 || !self.file.has(table, i64::from(groups) * 4) {
            let message = format!("The file says it has {groups} groups, but they do not fit in it.");
            self.report.fatal("GPARAM-Data", 0x10, message);
            return Ok(());
        }

        let lists = match self.report.game.gparam_id_lists {
            Some(_) => Some(self.read_lists(groups)?),
            None => None,
        };
        let mut names = HashSet::new();
        for index in 0..groups {
            let at = self.header(0x1C)? + i64::from(self.file.u32(table + i64::from(index) * 4)?);
            let list = lists.as_ref().map(|lists| lists.get(&index).copied().unwrap_or_default());
            self.check_group(index, at, list, &mut names)?;
        }
        self.check_counts()
    }

    /// The IDs each group has values for, as they are in the file. Also checks the table of what each ID is mixed from.
    fn read_lists(&mut self, groups: i32) -> Result<HashMap<i32, &'a [u8]>, ReadError> {
        let file = self.file;
        let mut lists = HashMap::new();
        let size = if self.version >= 5 { 16 } else { 12 };
        let count = file.i32(0x34)?;
        let start = i64::from(file.u32(0x38)?);
        if count < 0 || !file.has(start, i64::from(count) * size) {
            let message = format!("The file says it has {count} lists of IDs, but they do not fit in it.");
            self.report.fatal("GPARAM-Data", 0x34, message);
            return Ok(lists);
        }

        for at in (0..i64::from(count)).map(|index| start + index * size) {
            let group = file.i32(at)?;
            let ids = i64::from(file.u32(0x3C)?) + i64::from(file.u32(at + 8)?);
            match file.span(ids, i64::from(file.i32(at + 4)?) * 4) {
                // The first is used
                Ok(ids) => {
                    lists.entry(group).or_insert(ids);
                }
                Err(_) => {
                    let message = format!(
                        "The list of IDs of group {group} is outside the file. The game doesn't check this and will likely \
                         crash."
                    );
                    self.report.fatal("GPARAM-Data", at, message);
                }
            }
        }

        let rows = file.i32(0x14)?;
        let table = i64::from(file.u32(0x30)?);
        // The game steps bytes, but reads 4 for each (ER 141C1F7D0)
        let columns = i64::from(groups) + 1;
        let needed = if rows == 0 { 0 } else { (i64::from(rows) - 1) * columns + columns * 4 };
        if rows < 0 || !file.has(table, needed) || table + needed > start {
            let message =
                format!("The table of IDs doesn't fit the number of groups ({groups}). The game would read it wrong.");
            self.report.wrong("GPARAM-IdTable", 0x14, message);
        }
        Ok(lists)
    }

    /// `list` has the IDs the group has values for, or is `None` when the game has no such lists. `names` has the groups
    /// before this one.
    fn check_group(
        &mut self,
        index: i32,
        at: i64,
        list: Option<&[u8]>,
        names: &mut HashSet<String>,
    ) -> Result<(), ReadError> {
        let file = self.file;
        let Some(key) = (if file.has(at, 8) { self.key(at + 8)? } else { None }) else {
            let message =
                format!("Group {index} is outside the file. The game doesn't check this and will likely crash.");
            self.report.fatal("GPARAM-Data", at, message);
            return Ok(());
        };
        if !names.insert(key.to_string()) {
            let message = format!("The file has the group {key} twice. The game only uses the first.");
            self.report.wrong("GPARAM-SharedGroup", at, message);
        }

        let fields = file.i32(at)?;
        let table = self.header(0x20)? + i64::from(file.u32(at + 4)?);
        if fields < 0 || !file.has(table, i64::from(fields) * 4) {
            let message = format!("The group {key} says it has {fields} fields, but they do not fit in the file.");
            self.report.fatal("GPARAM-Data", at, message);
            return Ok(());
        }

        // A value counts only if its ID is in the group's list (ER 141C10460)
        let list: Option<HashSet<i32>> = match list {
            Some(list) => {
                file.count(list.len() / 4)?;
                Some(list.as_chunks().0.iter().map(|id| i32::from_le_bytes(*id)).collect())
            }
            None => None,
        };
        let mut unlisted = BTreeSet::new();
        for index in 0..fields {
            let field = self.header(0x24)? + i64::from(file.u32(table + i64::from(index) * 4)?);
            let Some((values, ids)) = self.check_field(key, index, field)? else { continue };
            self.check_ids(&values, ids, list.as_ref(), &mut unlisted)?;
            self.fields.push(values);
        }

        if let Some(severity) = self.report.game.gparam_id_lists {
            for id in unlisted {
                file.count(key.bytes.len())?;
                let message = format!(
                    "The group {key} has values for the ID {id}, but the group's list of IDs doesn't have it. The game \
                     would use its default settings in place of these values."
                );
                self.report.add("GPARAM-IdList", severity, at, message);
            }
        }
        Ok(())
    }

    /// The field at `at` and where its IDs are, or `None` when the game can't use it.
    fn check_field(&mut self, group: Key, index: i32, at: i64) -> Result<Option<(Field<'a>, i64)>, ReadError> {
        let file = self.file;
        let Some(key) = (if file.has(at, 12) { self.key(at + 12)? } else { None }) else {
            file.count(group.bytes.len())?;
            let message = format!(
                "Field {index} of the group {group} is outside the file. The game doesn't check this and will likely crash."
            );
            self.report.fatal("GPARAM-Data", at, message);
            return Ok(None);
        };

        let (kind, count) = if self.version >= 6 {
            (file.u8(at + 10)?, file.u16(at + 8)?)
        } else {
            (file.u8(at + 8)?, file.u8(at + 9)?.into())
        };
        let values = self.header(0x28)? + i64::from(file.u32(at)?);
        let ids = self.header(0x2C)? + i64::from(file.u32(at + 4)?);
        let Some(&size) = SIZES.get(usize::from(kind)).filter(|size| **size > 0) else {
            let message =
                format!("The field {key} has type {kind}, which the game doesn't know. It would leave out its values.");
            self.report.wrong("GPARAM-Type", at, message);
            return Ok(None);
        };
        let length = i64::from(count) * size;
        if !file.has(values, length) || !file.has(ids, i64::from(count) * self.id_size()) {
            let message = format!(
                "The {count} values of the field {key} do not fit in the file. The game doesn't check this and will likely \
                 crash."
            );
            self.report.fatal("GPARAM-Data", at, message);
            return Ok(None);
        }
        Ok(Some((Field { at: values, end: values + length, key, count, size }, ids)))
    }

    /// The ID of a value, and from version 4 a time of day.
    fn id_size(&self) -> i64 {
        if self.version >= 4 {
            8
        } else {
            4
        }
    }

    /// Adds the IDs that aren't in the group's list to `unlisted`.
    fn check_ids(
        &mut self,
        field: &Field,
        start: i64,
        list: Option<&HashSet<i32>>,
        unlisted: &mut BTreeSet<i32>,
    ) -> Result<(), ReadError> {
        let (has_times, size) = (self.version >= 4, self.id_size());
        let mut seen = HashSet::new();
        for at in (0..i64::from(field.count)).map(|index| start + index * size) {
            let id = self.file.i32(at)?;
            if list.is_some_and(|list| !list.contains(&id)) {
                unlisted.insert(id);
            }
            if self.narrow {
                continue;
            }
            let time = if has_times { self.file.u32(at + 4)? } else { 0 };
            if !seen.insert((id, time)) {
                self.file.count(field.key.bytes.len())?;
                let time = if has_times {
                    format!(" at the time {}", text::float(f32::from_bits(time)))
                } else {
                    String::new()
                };
                let message = format!("The field {} has two values with the ID {id}{time}.", field.key);
                self.report.notice("GPARAM-SharedId", at, message);
            }
        }
        Ok(())
    }

    /// Before version 6 the count is one byte, so 256 values are written as none.
    ///
    /// A field without values can begin at the same place as another one and must come before it, or the values of the other one
    /// would be taken for uncounted ones of the empty one. C# only sorts by the start, so it sometimes says that.
    fn check_counts(mut self) -> Result<(), ReadError> {
        if self.version >= 6 {
            return Ok(());
        }
        self.fields.sort_by_key(|field| (field.at, field.end));
        let last = self.header(0x2C)?;
        let nexts = self.fields.iter().skip(1).map(|field| field.at).chain([last]);
        for (field, next) in self.fields.iter().zip(nexts) {
            if next - field.end >= 256 * field.size && next <= self.file.len() {
                let message = format!(
                    "The field {} has more than 255 values, which this version of the format can't count. The game would \
                     only use {} of them.",
                    field.key, field.count
                );
                self.report.wrong("GPARAM-Count", field.end, message);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sb_containers::Game;

    use super::*;
    use crate::work::Work;
    use crate::{testing, GameReadProfile};

    /// Settings with one group, whose place is 0x50 and whose list of fields is at 0x60.
    fn settings(version: u32, length: u32, numbers: &[(u32, u32)]) -> Vec<u8> {
        let mut data = vec![0; length as usize];
        data[..8].copy_from_slice(b"f\0i\0l\0t\0");
        for (at, value) in [(8, version), (0x10, 1), (0x18, 0x4C), (0x1C, 0x50), (0x20, 0x60)].iter().chain(numbers) {
            data[*at as usize..][..4].copy_from_slice(&value.to_le_bytes());
        }
        data
    }

    fn assert_is_too_much(game: Game, data: &[u8]) {
        let report = testing::read("GparamGameReader", game, "a.gparam", data);
        assert!(matches!(report, Err(ReadError::Failed(_))), "{report:?}");
    }

    #[test]
    fn a_small_file_does_not_take_minutes() {
        // As many groups as fields, all at the same place, with one field without values
        const ENTRIES: u32 = 4096;
        let (field, table) = (0x60, 0x80);
        let numbers = [
            (0x10, ENTRIES),
            (0x18, table),
            (0x20, table),
            (0x24, field),
            (0x28, table),
            (0x2C, table),
            (0x50, ENTRIES),
            (field + 8, 1),
        ];
        assert_is_too_much(Game::Nr, &settings(3, table + ENTRIES * 4, &numbers));
    }

    #[test]
    fn a_long_name_does_not_take_minutes() {
        const ENTRIES: u32 = 10_000;
        // Zeros for as many entries of 4 or 8 bytes, then a group or field whose name goes on to the end of the file
        let (table, long) = (0x100, 0x100 + ENTRIES * 8);
        let check = |game, version, before_name, numbers: &[(u32, u32)]| {
            let mut data = settings(version, 300_000, numbers);
            let end = data.len() - 2;
            data[(long + before_name) as usize..end].fill(1);
            assert_is_too_much(game, &data);
        };
        // The name of all groups
        check(Game::Nr, 6, 8, &[(0x10, ENTRIES), (0x18, table), (0x1C, long)]);
        // Of one group, whose fields are all outside
        check(Game::Nr, 6, 8, &[(0x1C, long), (0x20, table), (0x24, 300_000), (long, ENTRIES)]);
        // Of one field, whose values all have the same ID
        let field = [(0x50, 1), (0x24, long), (0x28, table), (0x2C, table), (long + 8, 1 << 16 | ENTRIES)];
        check(Game::Nr, 6, 12, &field);
        // Of one group, where none of the 255 IDs is in its list
        let group = [(0x1C, long), (0x24, 0x70), (0x28, table), (0x2C, table), (long, 1), (0x78, 0xFF01)];
        let ids = (0..255).map(|id| (table + id * 4, id));
        check(Game::Er, 3, 8, &group.into_iter().chain(ids).collect::<Vec<_>>());
    }

    #[test]
    fn a_large_file_is_checked_to_its_end() {
        // 20 fields of 10,000 bytes, which all have an ID of their own
        const FIELDS: u32 = 20;
        const VALUES: u32 = 10_000;
        let fields = 0x60 + FIELDS * 4;
        let ids = fields + FIELDS * 16;
        let values = ids + FIELDS * VALUES * 8;
        let mut numbers = vec![(0x24, fields), (0x28, values), (0x2C, ids), (0x50, FIELDS)];
        for index in 0..FIELDS {
            let (at, first) = (fields + index * 16, index * VALUES);
            numbers.extend([
                (0x60 + index * 4, index * 16),
                (at, first),
                (at + 4, first * 8),
                (at + 8, 1 << 16 | VALUES),
            ]);
        }
        numbers.extend((0..FIELDS * VALUES).map(|id| (ids + id * 8, id)));
        let data = settings(6, values + FIELDS * VALUES, &numbers);

        let mut report = GameReadReport::new("a.gparam", GameReadProfile::of(Game::Nr).unwrap(), "");
        let work = Work::new(data.len());
        assert_eq!(GparamGameReader.check("a.gparam", GameFile::new(&data, &work), &mut report), Ok(()));
        assert_eq!(report.issues, []);
        // With far less than it was allowed
        assert_eq!(work.take(Work::LEAST + 15 * data.len() as i64), Ok(()));
    }

    #[test]
    fn a_field_without_values_is_not_taken_for_the_one_at_the_same_place() {
        // One byte without a value and 100 floats, twenty times, with every second pair the other way round
        const FIELDS: u32 = 40;
        let (fields, values) = (0x60 + FIELDS * 4, 0x60 + FIELDS * 20);
        let ids = values + FIELDS / 2 * 400;
        let mut numbers = vec![(0x24, fields), (0x28, values), (0x2C, ids), (0x50, FIELDS)];
        for index in 0..FIELDS {
            let at = fields + index * 16;
            let (kind, count) = if matches!(index % 4, 0 | 3) { (1, 0) } else { (9, 100) };
            numbers.extend([(0x60 + index * 4, index * 16), (at, index / 2 * 400), (at + 8, kind | count << 8)]);
        }
        numbers.extend((0..100).map(|id| (ids + id * 8, id)));
        let data = settings(5, ids + 800, &numbers);
        let report = testing::read("GparamGameReader", Game::Ac6, "a.gparam", &data).unwrap().unwrap();
        assert_eq!(report.issues, []);
    }
}
