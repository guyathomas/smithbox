//! The names of events, variables and states that the game knows (`HavokBehaviorNameTables.cs`): `/action/eventnameid.txt` and
//! two more. The game gives each name in them one id for all behaviors, and a name that isn't in them none. Only some games have
//! the files.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, Result, SaveReport};
use sb_edit::{PendingFile, SaveFiles};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

use super::symbols::{is_state, text, Behavior};
use crate::doc_model::IndexRole;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameTable {
    Event,
    Variable,
    State,
}

impl NameTable {
    pub const ALL: [Self; 3] = [Self::Event, Self::Variable, Self::State];

    pub fn path(self) -> &'static str {
        match self {
            Self::Event => "/action/eventnameid.txt",
            Self::Variable => "/action/variablenameid.txt",
            Self::State => "/action/statenameid.txt",
        }
    }
}

impl<'a> Behavior<'a> {
    /// The names in the file that belong into a table. Some come more than once.
    pub fn table_names(&self, table: NameTable) -> Vec<&'a str> {
        let names = |role| self.names(role).into_iter().flat_map(|names| names.iter()).collect();
        let mut names: Vec<_> = match table {
            NameTable::Event => names(IndexRole::Event),
            NameTable::Variable => names(IndexRole::Variable),
            NameTable::State => {
                let records = self.symbols.objects().iter().filter_map(|object| self.record(object));
                records.filter(|record| is_state(record)).map(|state| text(state, "name")).collect()
            }
        };
        names.retain(|name| !name.is_empty());
        names
    }
}

/// Adds the names in the behavior files that a save writes to the tables that lack them, as the last files of the same save.
#[derive(Default)]
pub(crate) struct SavedNames {
    names: Mutex<[Vec<String>; 3]>,
    /// The tables that had all names.
    unchanged: Mutex<Vec<&'static str>>,
}

impl SavedNames {
    /// Notes the names of a file that was written.
    pub fn add(&self, behavior: &Behavior) {
        for (table, names) in NameTable::ALL.into_iter().zip(&mut *self.names.lock()) {
            names.extend(behavior.table_names(table).into_iter().map(str::to_owned));
        }
    }

    /// The tables, to be written behind all behavior files.
    pub fn files(self: &Arc<Self>, words: &Arc<Localization>) -> Result<Vec<PendingFile>> {
        let files = NameTable::ALL.into_iter().map(|table| {
            let (this, words, path) = (self.clone(), words.clone(), VfsPath::new(table.path())?);
            Ok(PendingFile::new(table.path(), Vec::new(), vec![path.clone()], move |files| {
                this.write(files, table, &path, &words).map_err(|error| {
                    let text = words.format("HAVOK_Data_Name_Table_Failed", &[&path.as_str()]);
                    AppError { message: format!("{text}: {}", error.message), ..error }
                })
            }))
        });
        files.collect()
    }

    fn write(&self, files: &SaveFiles, table: NameTable, path: &VfsPath, words: &Localization) -> Result<()> {
        let names = std::mem::take(&mut self.names.lock()[table as usize]);
        // The game doesn't have every table
        let data = if names.is_empty() { None } else { files.files().fs().try_read(path)? };
        let longer = data.map(|data| add_names(&data, &names)).transpose()?.flatten();
        let Some(LongerTable { data, added }) = longer else {
            self.unchanged.lock().push(table.path());
            return Ok(());
        };
        files.write(path, &data)?;
        let first = added.iter().take(10).map(String::as_str).collect::<Vec<_>>().join(", ");
        tracing::info!("{}", words.format("HAVOK_Data_Name_Table_Added", &[&path.as_str(), &added.len(), &first]));
        Ok(())
    }

    /// Takes the tables that weren't written out of the report of the save.
    pub fn finish(&self, report: &mut SaveReport) {
        let unchanged = self.unchanged.lock();
        report.saved.retain(|name| !unchanged.contains(&name.as_str()));
    }
}

/// A table with more names.
#[derive(Debug, PartialEq, Eq)]
pub struct LongerTable {
    pub data: Vec<u8>,
    pub added: Vec<String>,
}

/// Adds the names that a table doesn't have behind its last one, with the next free ids (`HavokBehaviorNameTableText.cs`). All
/// else stays byte for byte, except for the highest id, which is at the top. `None` when nothing is missing, or when it is no
/// such table.
///
/// The file is a comment in Shift-JIS, `Num  = 2`, and a line `1    = "W_Idle"` for each name, in UTF-8.
pub fn add_names(data: &[u8], names: &[String]) -> Result<Option<LongerTable>> {
    let Table { mut known, highest, num, end } = Table::read(data)?;
    let Some((num, digits)) = num else { return Ok(None) };
    // C# only leaves out those with a quote. One with a line break would tear its line apart, and be added by each save
    let is_possible = |name: &&String| !name.is_empty() && !name.contains(['"', '\r', '\n']);
    let missing = names.iter().filter(is_possible).filter(|name| known.insert(name.to_string()));
    let added: Vec<_> = missing.cloned().collect();
    if added.is_empty() {
        return Ok(None);
    }

    let line_break = if data.windows(2).any(|pair| pair == b"\r\n") { "\r\n" } else { "\n" };
    let end = end.unwrap_or(data.len());
    let mut id = highest.max(num);
    let mut lines = String::new();
    if end == data.len() && !data.ends_with(b"\n") {
        lines += line_break;
    }
    for name in &added {
        id += 1;
        lines += &format!("{id:<4} = \"{name}\"{line_break}");
    }

    let mut longer = data.to_vec();
    // The later one first, so that the place of the other stays right
    let mut edits = [(end..end, lines), (digits, id.to_string())];
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, text) in edits {
        longer.splice(range, text.into_bytes());
    }
    Ok(Some(LongerTable { data: longer, added }))
}

struct Table {
    known: HashSet<String>,
    highest: i64,
    /// What the table says its highest id is, and where the digits are. A file without isn't a table.
    num: Option<(i64, Range<usize>)>,
    /// Behind the line of the last name.
    end: Option<usize>,
}

impl Table {
    fn read(data: &[u8]) -> Result<Self> {
        let mut table = Self { known: HashSet::new(), highest: 0, num: None, end: None };
        let mut at = 0;
        for line in data.split_inclusive(|byte| *byte == b'\n') {
            if let Some((id, name)) = entry(line) {
                table.known.insert(String::from_utf8_lossy(name).into_owned());
                table.highest = table.highest.max(number(id)?);
                table.end = Some(at + line.len());
            } else if let (None, Some(digits)) = (&table.num, num(line)) {
                table.num = Some((number(&line[digits.clone()])?, at + digits.start..at + digits.end));
            }
            at += line.len();
        }
        Ok(table)
    }
}

/// The id and the name in a line `1 = "W_Idle"`. The name goes to the last quote.
fn entry(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let line = skip_spaces(line);
    let sign = usize::from(line.starts_with(b"-"));
    let (id, rest) = line.split_at(sign + digits(&line[sign..])?);
    let name = skip_spaces(skip_spaces(rest).strip_prefix(b"=")?).strip_prefix(b"\"")?;
    let end = name.iter().rposition(|byte| !is_space(*byte))?;
    (name[end] == b'"').then_some((id, &name[..end]))
}

/// Where the digits of `Num  = 2` are in a line.
fn num(line: &[u8]) -> Option<Range<usize>> {
    let rest = skip_spaces(skip_spaces(line).strip_prefix(b"Num")?).strip_prefix(b"=")?;
    let start = line.len() - skip_spaces(rest).len();
    Some(start..start + digits(&line[start..])?)
}

/// How many digits there are, if any.
fn digits(text: &[u8]) -> Option<usize> {
    let count = text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    (count > 0).then_some(count)
}

fn number(digits: &[u8]) -> Result<i64> {
    let text = String::from_utf8_lossy(digits);
    let number = text.parse::<i32>().map(i64::from);
    number.map_err(|_| AppError::invalid(format!("{text} is too high for an id")))
}

fn skip_spaces(text: &[u8]) -> &[u8] {
    &text[text.iter().take_while(|byte| is_space(**byte)).count()..]
}

/// What `\s` of .NET matches in Latin-1, which C# reads the file as.
fn is_space(byte: u8) -> bool {
    matches!(byte, b'\t'..=b'\r' | b' ' | 0x85 | 0xA0)
}
