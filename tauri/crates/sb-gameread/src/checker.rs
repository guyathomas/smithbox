use std::cmp::Reverse;

use sb_containers::{decompress_with, read_file_with, BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, ReadOptions};

use crate::reader::{GameFileReader, READERS};
use crate::work::Work;
use crate::{regulation, GameFile, GameReadProfile, GameReadReport, ReadError};

/// Binders nest (a chrbnd holds a tpf, an anibnd another anibnd), but never deeply.
const MAX_DEPTH: usize = 4;

/// Binders whose content breaks the traced rules in the game's own files, so their loaders must differ. Neither is traced, so
/// what is inside isn't checked.
/// - FaceGen (its loader is at 140AEAF52): a model without the header bits the normal loader wants
/// - Camera shakes: 35 of Elden Ring's are from an older Havok version
const OTHER_LOADERS: [&str; 2] = [".fgbnd", ".rumblebnd"];

/// What was found in one file, or in one file inside it.
#[derive(Debug, Clone)]
pub struct GameReadResult {
    /// Its name inside the saved file, with ` > ` between nested ones. Empty for the saved file itself
    pub file: String,
    pub report: GameReadReport,
}

/// Checks the bytes of a file about to be written with every reader that knows its format, opening compression and binders
/// on the way. Gives the files that broke a rule, with the most severe issue first in each.
///
/// - `name`: name or path, for the readers that go by the extension.
/// - `data`: for a split binder, its header (`.bhd`), and `split_data` its data (`.bdt`).
///
/// An error means that the check doesn't work for this file. It says nothing about the game. What is fatal in one file of an
/// archive is still true when the check doesn't work for another one, so then there is no error.
pub fn check(
    game: &'static GameReadProfile,
    name: &str,
    data: &[u8],
    split_data: Option<&[u8]>,
    options: &ReadOptions,
) -> Result<Vec<GameReadResult>, ReadError> {
    let name = file_name(name);
    let data = regulation::open(game.id, name, data)?;
    let mut checker = Checker { game, saved: name, options, results: Vec::new() };
    let ended = checker.file(name, "", &data, split_data, 0);
    match ended {
        Err(error) if !checker.results.iter().any(|result| result.report.is_fatal()) => Err(error),
        _ => Ok(checker.results),
    }
}

struct Checker<'a> {
    game: &'static GameReadProfile,
    saved: &'a str,
    options: &'a ReadOptions,
    results: Vec<GameReadResult>,
}

impl Checker<'_> {
    fn file(
        &mut self,
        mut name: &str,
        inner: &str,
        data: &[u8],
        split_data: Option<&[u8]>,
        depth: usize,
    ) -> Result<(), ReadError> {
        // The readers see the compressed file too: its header has rules of its own
        let mut readable = self.run_readers(name, inner, data)?;
        let unpacked;
        let mut data = data;
        if data.starts_with(b"DCX\0") {
            if !readable {
                return Ok(());
            }
            unpacked = decompress_with(data, self.options)?.0;
            data = &unpacked;
            name = without_end(name, ".dcx").unwrap_or(name);
            readable = self.run_readers(name, inner, data)?;
        }
        if !readable || depth >= MAX_DEPTH || OTHER_LOADERS.iter().any(|end| without_end(name, end).is_some()) {
            return Ok(());
        }

        for file in self.open(data, split_data)? {
            let id;
            let path = match &file.name {
                Some(path) => path,
                None => {
                    id = format!("ID {}", file.id);
                    &id
                }
            };
            let name = file_name(path);
            let inner = if inner.is_empty() { name.to_owned() } else { format!("{inner} > {name}") };
            self.file(name, &inner, &file.bytes, None, depth + 1)?;
        }
        Ok(())
    }

    /// The files in a binder. None for any other file.
    fn open(&self, data: &[u8], split_data: Option<&[u8]>) -> Result<Vec<BinderFile>, ReadError> {
        Ok(match (data.get(..4), split_data) {
            (Some(b"BND4"), _) => read_file_with::<Bnd4>(data, self.options)?.0.files,
            (Some(b"BND3"), _) => read_file_with::<Bnd3>(data, self.options)?.0.files,
            (Some(b"BHF3"), Some(split_data)) => Bxf3::read_with(data, split_data, self.options)?.files,
            (Some(b"BHF4"), Some(split_data)) => Bxf4::read_with(data, split_data, self.options)?.files,
            _ => Vec::new(),
        })
    }

    /// False when something fatal was found: what is inside can't be trusted to open.
    fn run_readers(&mut self, name: &str, inner: &str, data: &[u8]) -> Result<bool, ReadError> {
        let mut readable = true;
        for reader in READERS {
            let Some(mut report) = run_reader(*reader, self.game, self.saved, name, data)? else { continue };
            if report.issues.is_empty() {
                continue;
            }
            report.issues.sort_by_key(|issue| Reverse(issue.severity));
            readable &= !report.broken;
            self.results.push(GameReadResult { file: inner.to_owned(), report });
        }
        Ok(readable)
    }
}

/// `None` when the file isn't for this reader.
pub(crate) fn run_reader(
    reader: &dyn GameFileReader,
    game: &'static GameReadProfile,
    saved: &str,
    name: &str,
    data: &[u8],
) -> Result<Option<GameReadReport>, ReadError> {
    let work = Work::new(data.len());
    let file = GameFile::new(data, &work);
    // A compressed file isn't always named .dcx: Dark Souls II's sound archives
    let is_packed = data.starts_with(b"DCX\0");
    if is_packed && reader.name() != "DcxGameReader" || !reader.handles(name, file)? {
        return Ok(None);
    }
    let mut report = GameReadReport::new(name, game, saved);
    let result = reader.check(name, file, &mut report);
    if let Err(error) = work.check() {
        // What was found until then is still true
        return if report.is_fatal() { Ok(Some(report)) } else { Err(error) };
    }
    match result {
        Err(error @ ReadError::OutOfBounds { offset, .. }) => report.fatal(
            "OutOfBounds",
            offset,
            format!(
                "The file points to data outside itself: {error}. The game doesn't check this, so it will likely crash."
            ),
        ),
        result => result?,
    }
    Ok(Some(report))
}

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The name without this ending, in any case, if it has it.
pub(crate) fn without_end<'a>(name: &'a str, end: &str) -> Option<&'a str> {
    let at = name.len().checked_sub(end.len())?;
    let (start, found) = name.split_at_checked(at)?;
    found.eq_ignore_ascii_case(end).then_some(start)
}

#[cfg(test)]
mod tests {
    use sb_containers::Game;

    use crate::{testing, GameReadReport, ReadError};

    /// A file of zeros with these numbers in it.
    fn file(length: usize, numbers: &[(usize, u32)]) -> Vec<u8> {
        let mut data = vec![0; length];
        for (at, number) in numbers {
            data[*at..at + 4].copy_from_slice(&number.to_le_bytes());
        }
        data
    }

    /// An event file whose events all have the same instructions, which is more than a check reads.
    fn shared_instructions(arguments_are_outside: bool) -> Result<Option<GameReadReport>, ReadError> {
        const COUNT: usize = 2_000;
        let events = 0x54;
        let instructions = events + COUNT * 0x1C;
        let length = instructions + COUNT * 0x18;
        let mut numbers = vec![
            (0, u32::from_le_bytes(*b"EVD\0")),
            (0xC, length as u32),
            (0x10, COUNT as u32),
            (0x14, events as u32),
            (0x1C, instructions as u32),
        ];
        for i in 0..COUNT {
            numbers.extend([(events + i * 0x1C, i as u32), (events + i * 0x1C + 4, COUNT as u32)]);
            if arguments_are_outside {
                let instruction = instructions + i * 0x18;
                numbers.extend([(instruction + 8, 1), (instruction + 0xC, length as u32)]);
            }
        }
        testing::read("EmevdGameReader", Game::Ds1r, "a.emevd", &file(length, &numbers))
    }

    #[test]
    fn a_check_that_gives_up_keeps_what_the_game_would_not_load() {
        let report = shared_instructions(true).unwrap().unwrap();
        assert!(report.broken);
        assert_eq!(report.counts.keys().collect::<Vec<_>>(), [&"EMEVD-Arguments"]);
        assert_eq!(report.issues.len(), GameReadReport::MAX_PER_RULE);
    }

    #[test]
    fn a_check_that_gives_up_without_a_finding_fails() {
        assert!(matches!(shared_instructions(false), Err(ReadError::Failed(_))));
    }

    #[test]
    fn a_small_file_can_use_its_data_many_times() {
        const STATES: usize = 100;
        const LINKS: usize = 1_000;
        const COMMANDS: usize = 30;
        let start = 0x6C;
        let machine = start + 0x2C;
        let states = machine + 0x10;
        let condition = states + STATES * 0x24;
        let commands = condition + 0x1C;
        let argument = commands + COMMANDS * 0x10;
        let links = argument + 8;
        let expression = links + LINKS * 4;
        let offset = |at: usize| (at - start) as u32;

        let mut numbers = vec![
            (0, u32::from_le_bytes(*b"fSSL")),
            (8, 2),
            (0xC, 2),
            (0x10, 0x54),
            (0x14, offset(expression + 4)),
            (0x18, 6),
            (0x1C, 0x2C),
            (0x20, 1),
            (0x24, 0x10),
            (0x28, 1),
            (0x2C, 0x24),
            (0x30, STATES as u32),
            (0x34, 0x1C),
            (0x38, 1),
            (0x3C, 0x10),
            (0x40, COMMANDS as u32),
            (0x44, 8),
            (0x48, 1),
            (0x4C, offset(links)),
            (0x50, LINKS as u32),
            (machine + 4, offset(states)),
            (machine + 8, STATES as u32),
            (machine + 0xC, offset(states)),
            (condition, u32::MAX),
            (condition + 0x14, offset(expression)),
            (condition + 0x18, 2),
            (argument, offset(expression)),
            (argument + 4, 2),
            (expression, 0xA141),
        ];
        for state in (0..STATES).map(|i| states + i * 0x24) {
            numbers.extend([
                (state + 4, offset(links)),
                (state + 8, LINKS as u32),
                (state + 0xC, offset(commands)),
                (state + 0x10, COMMANDS as u32),
            ]);
        }
        for command in (0..COMMANDS).map(|i| commands + i * 0x10) {
            numbers.extend([(command, 1), (command + 8, offset(argument)), (command + 0xC, 1)]);
        }
        numbers.extend((0..LINKS).map(|i| (links + i * 4, offset(condition))));

        let report = testing::read("EsdGameReader", Game::Ds2, "a.esd", &file(expression + 4, &numbers));
        assert!(report.unwrap().unwrap().counts.is_empty());
    }
}
