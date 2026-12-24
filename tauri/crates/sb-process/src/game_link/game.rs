use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::Duration;

use sb_contract::{AppError, Result};

use super::pattern::{offset, Pattern, Relative};
use super::process::{Module, Process, Region, ThreadOutcome};

/// The program's code and data are looked through in pieces of this size.
const PIECE: usize = 0x10_0000;
/// More than any tool reads at once. A length that came from the game may be anything.
const LONGEST_READ: usize = 0x4000_0000;
/// `IMAGE_SCN_MEM_EXECUTE`
const EXECUTABLE_SECTION: u32 = 0x2000_0000;

/// The game that the link is attached to. Whoever has one holds the lock of the link, so nobody else changes the game
/// meanwhile (`GameLink.cs`, its memory half).
///
/// What was read may be from a game in the middle of anything: treat a number like one from a damaged file.
pub struct Game {
    process: Arc<dyn Process>,
    attach_id: u32,
}

/// Where a pattern was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub address: u64,
    /// The bytes there, as many as the pattern has. For the ones that were wildcards.
    pub bytes: Vec<u8>,
}

impl Match {
    /// The address that a distance inside the match means.
    pub fn target(&self, relative: Relative) -> Option<u64> {
        let start = usize::try_from(relative.start).ok()?;
        let distance = self.bytes.get(start..)?.first_chunk()?;
        Some(relative.target(self.address, i32::from_le_bytes(*distance)))
    }
}

struct Section {
    start: u64,
    size: usize,
    is_executable: bool,
}

impl Game {
    /// The size of the pieces of [`for_each_heap_piece`](Self::for_each_heap_piece).
    pub const HEAP_PIECE: usize = 0x40_0000;

    pub(super) fn new(process: Arc<dyn Process>, attach_id: u32) -> Self {
        Self { process, attach_id }
    }

    /// The same process, for an action that lets go of the link in between. Lock the link around every use.
    pub(super) fn again(&self) -> Self {
        Self { process: self.process.clone(), attach_id: self.attach_id }
    }

    /// Goes up with each process that the link attaches to. An address belongs to one of them only: keep this number beside
    /// it, and find it again when the number is another one. The scans take a moment, so don't do it more often.
    pub fn attach_id(&self) -> u32 {
        self.attach_id
    }

    /// For what this has no method for.
    pub fn process(&self) -> &dyn Process {
        &*self.process
    }

    /// The program's file version, such as `2.7.2.0`.
    pub fn version(&self) -> &str {
        self.process.version()
    }

    pub fn module(&self) -> Module {
        self.process.module()
    }

    // ---------------------------------------------------------------- Reading and writing

    pub fn read_into(&self, address: u64, buffer: &mut [u8]) -> Result<()> {
        match self.process.read(address, buffer) {
            true => Ok(()),
            false => Err(failed(format!("Could not read {} bytes at 0x{address:X}", buffer.len()))),
        }
    }

    pub fn read(&self, address: u64, length: usize) -> Result<Vec<u8>> {
        if length > LONGEST_READ {
            return Err(failed(format!("Could not read {length} bytes at 0x{address:X}")));
        }
        let mut bytes = vec![0; length];
        self.read_into(address, &mut bytes)?;
        Ok(bytes)
    }

    pub fn read_array<const N: usize>(&self, address: u64) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        self.read_into(address, &mut bytes)?;
        Ok(bytes)
    }

    pub fn read_u8(&self, address: u64) -> Result<u8> {
        Ok(self.read_array::<1>(address)?[0])
    }

    pub fn read_i32(&self, address: u64) -> Result<i32> {
        self.read_array(address).map(i32::from_le_bytes)
    }

    pub fn read_pointer(&self, address: u64) -> Result<u64> {
        self.read_array(address).map(u64::from_le_bytes)
    }

    /// Text of at most so many bytes, up to the 0 that ends it.
    pub fn read_utf16(&self, address: u64, most_bytes: usize) -> Result<String> {
        let bytes = self.read(address, most_bytes)?;
        let units = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
        let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
        Ok(String::from_utf16_lossy(&units))
    }

    pub fn write(&self, address: u64, bytes: &[u8]) -> Result<()> {
        match self.process.write(address, bytes) {
            true => Ok(()),
            false => Err(failed(format!("Could not write {} bytes at 0x{address:X}", bytes.len()))),
        }
    }

    /// The address that the code at `site` refers to by its distance.
    pub fn target(&self, site: u64, relative: Relative) -> Result<u64> {
        let distance = self.read_i32(offset(site, relative.start))?;
        Ok(relative.target(site, distance))
    }

    pub fn matches(&self, address: u64, pattern: &Pattern) -> Result<bool> {
        Ok(pattern.matches(&self.read(address, pattern.len())?))
    }

    // ---------------------------------------------------------------- Looking for something

    /// Every match in the executable sections of the game's program.
    pub fn scan(&self, pattern: &Pattern) -> Result<Vec<Match>> {
        let mut matches = Vec::new();
        for section in self.sections()?.iter().filter(|section| section.is_executable) {
            self.for_each_piece(section, pattern.len(), |address, bytes| {
                for at in pattern.find_all(bytes).take_while(|at| *at < PIECE) {
                    let bytes = bytes[at..at + pattern.len()].to_vec();
                    matches.push(Match { address: address + at as u64, bytes });
                }
            });
        }
        Ok(matches)
    }

    /// The only match, which is what most patterns are for. The error says how many there are instead.
    pub fn scan_one(&self, pattern: &Pattern) -> Result<Match> {
        let mut matches = self.scan(pattern)?;
        match matches.len() {
            1 => Ok(matches.remove(0)),
            count => Err(failed(format!("{count} matches"))),
        }
    }

    /// Every place in the program's data where these bytes follow a 0, so where a whole text begins. End them with the 0
    /// that ends the text: `b"MsgRepository\0"`.
    pub fn find_in_data(&self, text: &[u8]) -> Result<Vec<u64>> {
        let mut places = Vec::new();
        let Some(pattern) = Pattern::literal(text) else { return Ok(places) };
        for section in self.sections()?.iter().filter(|section| !section.is_executable) {
            self.for_each_piece(section, text.len(), |address, bytes| {
                // Up to and with PIECE: the next piece can't tell what is in front of its first byte. The C# loses that one
                let starts = pattern.find_all(bytes).take_while(|at| *at <= PIECE);
                places.extend(starts.filter(|at| *at > 0 && bytes[at - 1] == 0).map(|at| address + at as u64));
            });
        }
        Ok(places)
    }

    /// The first match in the code of the program, by what is executable right now instead of by its sections
    /// (`CharacterReloadAobScanner`). A program that unpacks itself has code in sections that don't say so.
    pub(super) fn code(&self) -> Code {
        self.copy(Region::is_executable)
    }

    /// Everything of the program that can be read, code and data, to look for several patterns in it. For the first of
    /// several matches; [`scan`](Self::scan) needs far less memory.
    pub fn image(&self) -> Code {
        self.copy(Region::is_readable)
    }

    fn copy(&self, is_wanted: impl Fn(&Region) -> bool) -> Code {
        let Module { base, size } = self.process.module();
        let end = base.saturating_add(size.into());
        let mut parts: Vec<(u64, Vec<u8>)> = Vec::new();
        for region in self.regions(base, end).filter(is_wanted) {
            let mut bytes = vec![0; (region.end().min(end).saturating_sub(region.base)) as usize];
            // What can't be read stays 0, so nothing is found there
            self.process.read(region.base, &mut bytes);
            match parts.last_mut() {
                Some((start, before)) if *start + before.len() as u64 == region.base => before.append(&mut bytes),
                _ => parts.push((region.base, bytes)),
            }
        }
        Code(parts)
    }

    /// Hands out the memory that the game allocated and can change, in pieces. Each has `overlap` more bytes than the next
    /// one is away, so that nothing is cut in two; what begins at [`HEAP_PIECE`](Self::HEAP_PIECE) or later is
    /// in the next one, too. Gives the number of bytes that were read. An error from `visit` ends it.
    ///
    /// That is all of the heap of a game, so seconds: only do it when the user asked for something.
    pub fn for_each_heap_piece(&self, overlap: usize, mut visit: impl FnMut(u64, &[u8]) -> Result<()>) -> Result<u64> {
        let mut buffer = vec![0; Self::HEAP_PIECE.saturating_add(overlap.min(LONGEST_READ))];
        let mut scanned = 0;
        for region in self.regions(0, u64::MAX).filter(|region| region.is_heap()) {
            for start in (region.base..region.end()).step_by(Self::HEAP_PIECE) {
                let length = (region.end() - start).min(buffer.len() as u64) as usize;
                let piece = &mut buffer[..length];
                if self.process.read(start, piece) {
                    scanned += length.min(Self::HEAP_PIECE) as u64;
                    visit(start, piece)?;
                }
            }
        }
        Ok(scanned)
    }

    /// Every place in the heaps where these bytes begin, and how many bytes were looked through.
    pub fn find_in_heap(&self, bytes: &[u8]) -> Result<(Vec<u64>, u64)> {
        let mut places = Vec::new();
        let Some(pattern) = Pattern::literal(bytes) else { return Ok((places, 0)) };
        let scanned = self.for_each_heap_piece(bytes.len() - 1, |address, piece| {
            let starts = pattern.find_all(piece).take_while(|at| *at < Self::HEAP_PIECE);
            places.extend(starts.map(|at| address + at as u64));
            Ok(())
        })?;
        Ok((places, scanned))
    }

    fn regions(&self, start: u64, end: u64) -> impl Iterator<Item = Region> + '_ {
        let mut address = start;
        std::iter::from_fn(move || {
            let region = (address < end).then(|| self.process.region(address)).flatten()?;
            // A region that doesn't lead on would be the last one
            (region.end() > address).then(|| {
                address = region.end();
                region
            })
        })
    }

    /// The sections that the header of the program lists.
    fn sections(&self) -> Result<Vec<Section>> {
        let Module { base, size } = self.process.module();
        let header = self.read(base, 0x1000)?;
        sections(&header, base, size).ok_or_else(|| failed("The header of the game's program is damaged"))
    }

    /// Reads a section in pieces, each with some bytes of the next one, so that a match across the border is whole. One that
    /// can't be read is left out.
    fn for_each_piece(&self, section: &Section, overlap: usize, mut visit: impl FnMut(u64, &[u8])) {
        let mut buffer = vec![0; section.size.min(PIECE + overlap)];
        for at in (0..section.size).step_by(PIECE) {
            let address = section.start + at as u64;
            let piece = &mut buffer[..(section.size - at).min(PIECE + overlap)];
            if self.process.read(address, piece) {
                visit(address, piece);
            }
        }
    }

    // ---------------------------------------------------------------- Running code

    /// To put something into the game and run code on it.
    pub fn buffers(&self) -> Buffers<'_> {
        Buffers { game: self, all: RefCell::default(), has_run: Cell::new(false), is_running: Cell::new(false) }
    }
}

fn sections(header: &[u8], base: u64, module_size: u32) -> Option<Vec<Section>> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(*header.get(at..)?.first_chunk()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(*header.get(at..)?.first_chunk()?));
    let pe = u32_at(0x3C)? as usize;
    let count = u16_at(pe.checked_add(6)?)? as usize;
    let first = pe + 24 + u16_at(pe + 20)? as usize;
    let section = |index: usize| {
        let at = first + index * 40;
        let start = u32_at(at + 12)?;
        Some(Section {
            start: base.checked_add(start.into())?,
            size: u32_at(at + 8)?.min(module_size.saturating_sub(start)) as usize,
            is_executable: u32_at(at + 36)? & EXECUTABLE_SECTION != 0,
        })
    };
    (0..count).map(section).collect()
}

/// A copy of the game's program, or of its code, for several searches. It is large, so drop it soon.
pub struct Code(Vec<(u64, Vec<u8>)>);

impl Code {
    pub fn first(&self, pattern: &Pattern) -> Option<Match> {
        self.0.iter().find_map(|(start, bytes)| {
            let at = pattern.find_all(bytes).next()?;
            Some(Match { address: start + at as u64, bytes: bytes[at..at + pattern.len()].to_vec() })
        })
    }
}

/// Memory in the game for one piece of work, and the threads that work on it. When it goes, so does the memory, except for
/// what the game may still use. Freeing that would crash the game, while keeping it costs a few KB until the game ends.
pub struct Buffers<'a> {
    game: &'a Game,
    all: RefCell<Vec<Buffer>>,
    has_run: Cell<bool>,
    is_running: Cell<bool>,
}

struct Buffer {
    address: u64,
    is_for_good: bool,
}

impl Buffers<'_> {
    /// New memory, filled with zeros, for as long as a thread takes.
    pub fn allocate(&self, size: usize, executable: bool) -> Result<u64> {
        self.add(size, executable, false)
    }

    /// New memory that the game goes on using after a thread has run. It is only freed when none did.
    pub fn allocate_for_good(&self, size: usize, executable: bool) -> Result<u64> {
        self.add(size, executable, true)
    }

    fn add(&self, size: usize, executable: bool, is_for_good: bool) -> Result<u64> {
        let address = self.game.process.allocate(size, executable);
        let address = address.ok_or_else(|| failed(format!("Could not allocate {size} bytes in the game")))?;
        self.all.borrow_mut().push(Buffer { address, is_for_good });
        Ok(address)
    }

    /// Runs the code at an address on a new thread of the game and waits for it.
    pub fn run_thread(&self, start: u64, timeout: Duration) -> ThreadOutcome {
        // Before it starts, so that nothing is freed if this doesn't come to its end
        let has_run = self.has_run.replace(true);
        let is_running = self.is_running.replace(true);
        let outcome = self.game.process.run_thread(start, timeout);
        match outcome {
            ThreadOutcome::TimedOut => {}
            ThreadOutcome::Finished(_) => self.is_running.set(is_running),
            ThreadOutcome::NotStarted(_) => {
                self.has_run.set(has_run);
                self.is_running.set(is_running);
            }
        }
        outcome
    }
}

impl Drop for Buffers<'_> {
    fn drop(&mut self) {
        if self.is_running.get() {
            return;
        }
        for buffer in self.all.get_mut() {
            if !(buffer.is_for_good && self.has_run.get()) {
                self.game.process.free(buffer.address);
            }
        }
    }
}

fn failed(message: impl Into<String>) -> AppError {
    AppError::new(sb_contract::ErrorCode::Io, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_link::testing::{FakeProcess, FakeProgram, ProcessCall};
    use crate::game_link::Region;

    fn game_of(process: FakeProcess) -> (Arc<FakeProcess>, Game) {
        let process = Arc::new(process);
        (process.clone(), Game::new(process, 1))
    }

    fn addresses(matches: &[Match]) -> Vec<u64> {
        matches.iter().map(|found| found.address).collect()
    }

    #[test]
    fn finds_code_across_the_border_of_two_pieces_once() {
        let mut program = FakeProgram::new("game.exe", "1.0.0.0");
        let needle = [1, 2, 3, 4, 5, 6];
        let first = program.code(&needle);
        // Three bytes in front of the border, exactly on it, and the very last ones before the filling
        program.skip_to(PIECE - 3);
        let across = program.code(&needle);
        program.skip_to(2 * PIECE);
        let on_border = program.code(&needle);
        let last = program.code(&needle);
        let (_, game) = game_of(program.start(1));

        let pattern = Pattern::parse("01 02 ?? ?? 05 06").unwrap();
        let found = game.scan(&pattern).unwrap();
        assert_eq!(addresses(&found), [first, across, on_border, last]);
        assert_eq!(found[1].bytes, needle);
        assert_eq!(game.scan_one(&pattern).unwrap_err().message, "4 matches");
        assert_eq!(game.scan_one(&Pattern::parse("99").unwrap()).unwrap_err().message, "0 matches");
        assert_eq!(game.scan_one(&Pattern::parse("06 01").unwrap()).unwrap().address, on_border + 5);
    }

    #[test]
    fn leaves_out_what_cannot_be_read() {
        let (process, game) = game_of(FakeProgram::new("game.exe", "1.0.0.0").start(1));
        process.block(FakeProgram::CODE);
        assert_eq!(game.scan(&Pattern::parse("CC").unwrap()).unwrap(), []);
        assert!(game.read(FakeProgram::CODE, 1).unwrap_err().message.contains("0x140001000"));
        assert!(game.read(FakeProgram::BASE, usize::MAX).is_err());
        assert!(game.read(u64::MAX - 1, 8).is_err());
        assert!(game.write(0, &[1]).is_err());

        process.poke(FakeProgram::BASE + 0x3C, &[0xFF; 4]);
        assert_eq!(
            game.scan(&Pattern::parse("CC").unwrap()).unwrap_err().message,
            "The header of the game's program is damaged"
        );
        process.end();
        assert!(game.scan(&Pattern::parse("CC").unwrap()).is_err());
    }

    /// The C# program loses the one that begins where a piece does.
    #[test]
    fn finds_whole_texts_in_the_data() {
        let text = b"MsgRepository\0";
        let mut data = vec![0; PIECE + 0x100];
        data[0x10..0x10 + text.len()].copy_from_slice(text);
        // The end of a longer text
        data[0x40] = b'X';
        data[0x41..0x41 + text.len()].copy_from_slice(text);
        data[PIECE - 0x20..PIECE - 0x20 + text.len()].copy_from_slice(text);
        data[PIECE..PIECE + text.len()].copy_from_slice(text);
        let mut program = FakeProgram::new("game.exe", "1.0.0.0");
        program.code(b"\0MsgRepository\0");
        program.data(data);
        let (_, game) = game_of(program.start(1));

        let places = [0x10, PIECE as u64 - 0x20, PIECE as u64].map(FakeProgram::global);
        assert_eq!(game.find_in_data(text).unwrap(), places);
        assert_eq!(game.find_in_data(b"").unwrap(), [0_u64; 0]);
    }

    #[test]
    fn reads_the_heaps_and_nothing_else() {
        let (process, game) = game_of(FakeProgram::new("game.exe", "1.0.0.0").start(1));
        let text = *b"heap block";
        let mut large = vec![0; Game::HEAP_PIECE + 0x2000];
        let across = Game::HEAP_PIECE - 4;
        large[across..across + text.len()].copy_from_slice(&text);
        let large = process.put_heap(large);
        let small = process.put_heap(text.to_vec());
        process.put_region(0x5_0000_0000, text.to_vec(), Region::PRIVATE, Region::EXECUTE_READ_WRITE);
        // Mapped files, guard pages, and memory that can't be written
        process.put_region(0x5_1000_0000, text.to_vec(), 0x40000, Region::READ_WRITE);
        process.put_region(0x5_2000_0000, text.to_vec(), Region::PRIVATE, Region::READ_WRITE | Region::GUARD);
        process.put_region(0x5_3000_0000, text.to_vec(), Region::PRIVATE, 0x02);
        process.poke(FakeProgram::global(0), &text);

        let (places, scanned) = game.find_in_heap(&text).unwrap();
        assert_eq!(places, [large + across as u64, small, 0x5_0000_0000]);
        assert_eq!(scanned, (Game::HEAP_PIECE + 0x2000 + 0x1000 + 0x1000) as u64);

        let stopped = game.for_each_heap_piece(0, |_, _| Err(AppError::cancelled()));
        assert_eq!(stopped, Err(AppError::cancelled()));
    }

    /// The C# program would miss the match that ends with the region, and one that lies in two of them.
    #[test]
    fn looks_through_all_code_whatever_the_sections_say() {
        let mut program = FakeProgram::new("game.exe", "1.0.0.0");
        program.code(&[0; 0x20]);
        program.data(vec![0; 0x4000]);
        let process = program.start(1);
        // The program has made some of its data executable
        let code = FakeProgram::global(0);
        let mut first = vec![0x90; 0x1000];
        first[0xFFE..].copy_from_slice(&[0x11, 0x22]);
        let mut second = vec![0x90; 0x1000];
        second[..2].copy_from_slice(&[0x33, 0x44]);
        second[0xFFC..].copy_from_slice(&[0x55, 0x66, 0x77, 0x88]);
        process.put_region(code, first, 0x100_0000, Region::EXECUTE_READ_WRITE);
        process.put_region(code + 0x1000, second, 0x100_0000, Region::EXECUTE_READ);
        process.put_region(code + 0x2000, vec![0xAA; 0x1000], 0x100_0000, Region::EXECUTE_READ | Region::GUARD);
        let (_, game) = game_of(process);

        let first = |pattern: &str| game.code().first(&Pattern::parse(pattern).unwrap()).map(|found| found.address);
        assert_eq!(first("11 22 33 44"), Some(code + 0xFFE));
        assert_eq!(first("55 ?? 77 88"), Some(code + 0x1FFC));
        assert_eq!(first("AA"), None);
        assert_eq!(first("90 90"), Some(code));
    }

    #[test]
    fn reads_values_and_texts() {
        let (process, game) = game_of(FakeProgram::new("game.exe", "1.0.0.0").start(1));
        let at = process.put_heap(vec![0; 0x100]);
        process.poke(at, &[0xFE, 0xFF, 0xFF, 0xFF, 1, 0, 0, 0]);
        process.poke(at + 0x10, &[b'a', 0, 0x3C, 0xD8, 0, 0, b'b', 0]);
        assert_eq!(game.read_i32(at).unwrap(), -2);
        assert_eq!(game.read_u8(at).unwrap(), 0xFE);
        assert_eq!(game.read_pointer(at).unwrap(), 0x1_FFFF_FFFE);
        assert_eq!(game.read_utf16(at + 0x10, 8).unwrap(), "a\u{FFFD}");
        assert_eq!(game.read_utf16(at + 0x10, 3).unwrap(), "a");
        assert_eq!(game.target(at + 0x10, Relative { start: -0x10, end: -8 }).unwrap(), at + 6);

        let found = Match { address: 0x1000, bytes: vec![0x48, 0x8B, 0x05, 0x10, 0, 0, 0] };
        assert_eq!(found.target(Relative { start: 3, end: 7 }), Some(0x1017));
        assert_eq!(found.target(Relative { start: 4, end: 7 }), None);
        assert_eq!(found.target(Relative { start: -1, end: 7 }), None);
    }

    /// Runs a thread that ends like this, with a piece of memory of each kind. Gives whether they are still there.
    fn memory_after(outcomes: &'static [ThreadOutcome]) -> (bool, bool) {
        let (process, game) = game_of(FakeProgram::new("game.exe", "1.0.0.0").start(1));
        let mut left = outcomes.iter().copied();
        process.on_thread(move |_, _| left.next().unwrap());
        let buffers = game.buffers();
        let code = buffers.allocate(0x100, true).unwrap();
        let node = buffers.allocate_for_good(0x100, false).unwrap();
        for outcome in outcomes {
            assert_eq!(buffers.run_thread(code, Duration::from_secs(1)), *outcome);
        }
        assert!(process.has_memory(code) && process.has_memory(node));
        drop(buffers);
        assert!(process.take_calls().contains(&ProcessCall::Allocate { address: code, size: 0x100, executable: true }));
        (process.has_memory(code), process.has_memory(node))
    }

    #[test]
    fn frees_only_what_the_game_is_done_with() {
        use ThreadOutcome::{Finished, NotStarted, TimedOut};
        assert_eq!(memory_after(&[]), (false, false));
        assert_eq!(memory_after(&[Finished(1)]), (false, true));
        assert_eq!(memory_after(&[NotStarted(5)]), (false, false));
        assert_eq!(memory_after(&[TimedOut]), (true, true), "the thread may still be running");
        assert_eq!(memory_after(&[TimedOut, Finished(0)]), (true, true), "and so may the first of two");
        assert_eq!(memory_after(&[Finished(0), NotStarted(5)]), (false, true));
    }
}
