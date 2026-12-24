use std::collections::{HashMap, VecDeque};
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Instant;

use chrono::Local;
use parking_lot::Mutex;
use sb_contract::{AppError, ErrorCode, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::layout::EventFlagLayout;
use super::tables::{Found, Identity, NoFlags, Tables};
use crate::game_link::{Access, Activity, GameLink, LinkState};

/// More changed bytes than this between two reads is a save that was loaded, and nothing that was played.
const BULK: usize = 512;

/// So many changes are kept.
const LOG_LENGTH: usize = 20_000;

/// Watches the event flags of the running game (`EventFlagMonitor.cs`). It belongs to the project, so every editor shows the
/// same history.
///
/// Each [`poll`](Self::poll) reads all flags and compares them with the last ones. The first read after the game was found,
/// or after a save was loaded, is where it begins: nothing counts as changed then.
#[derive(Clone)]
pub struct EventFlagMonitor(Arc<Inner>);

struct Inner {
    link: GameLink,
    /// Held while the game is read. Taken before `data`, which is only held for a moment.
    reader: Mutex<Reader>,
    data: Mutex<Data>,
}

#[derive(Default)]
struct Reader {
    /// The [`attach_id`](crate::game_link::Game::attach_id) of the process, and where its flags are. None in it: nowhere.
    found: Option<(u32, Option<Tables>)>,
    identity: Option<Identity>,
    /// What was read before the last time, for its memory.
    spare: Vec<u8>,
    last: Option<Instant>,
}

#[derive(Default)]
struct Data {
    status: MonitorStatus,
    message: String,
    options: MonitorOptions,
    layout: Option<Arc<EventFlagLayout>>,
    skipped: u32,
    /// The last read. None before the first.
    snapshot: Option<Vec<u8>>,
    since: Option<i64>,
    changes: u32,
    latest: HashMap<i64, FlagChange>,
    /// The newest first. Their numbers have no gaps.
    log: VecDeque<FlagChange>,
    unknown: u32,
    /// What was set by the program and hasn't been seen yet.
    written: HashMap<i64, bool>,
    last_write: Option<LastWrite>,
    version: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EventFlagStatus")]
pub enum MonitorStatus {
    /// The game wasn't looked for yet.
    #[default]
    Idle,
    NotRunning,
    Failed,
    /// The game is there, and its flags aren't, or not yet.
    NotFound,
    NoCharacter,
    Watching,
}

/// How the game is read. The same in every editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EventFlagOptions")]
pub struct MonitorOptions {
    pub paused: bool,
    /// In milliseconds.
    pub interval: u32,
}

impl Default for MonitorOptions {
    fn default() -> Self {
        Self { paused: false, interval: 250 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Flag,
    /// The flags were read for the first time, or again after the user asked for a new start.
    Baseline,
    /// A save was loaded.
    Load,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagChange {
    pub kind: ChangeKind,
    pub flag: i64,
    pub on: bool,
    /// Unix time in milliseconds.
    pub at: i64,
    /// Goes up by one with each change.
    pub number: u32,
    /// How often the flag has changed since the history began.
    pub count: u32,
    /// The program did it, and not the game.
    pub written: bool,
}

/// How the last attempt to change a flag ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EventFlagWrite")]
pub struct LastWrite {
    pub message: String,
    pub failed: bool,
}

/// What the interface shows above the flags.
#[derive(Debug, Clone, Default)]
pub struct MonitorInfo {
    pub status: MonitorStatus,
    pub message: String,
    pub options: MonitorOptions,
    /// Unix time in milliseconds. None while no flags are watched.
    pub since: Option<i64>,
    /// How many flags the game stores. 0 before that is known.
    pub stored: u32,
    /// Chunks whose flags aren't known.
    pub skipped: u32,
    /// Changed bits that belong to no flag.
    pub unknown: u32,
    pub last_write: Option<LastWrite>,
    /// Goes up whenever any of this, a flag or the history changes.
    pub version: u32,
}

fn now() -> i64 {
    Local::now().timestamp_millis()
}

impl EventFlagMonitor {
    pub(super) fn new(link: GameLink) -> Self {
        Self(Arc::new(Inner { link, reader: Mutex::default(), data: Mutex::default() }))
    }

    /// Whether the program knows where this game has its flags.
    pub fn is_supported(&self) -> bool {
        let link = &self.0.link;
        let has = |group: &crate::game_link::GameLinkOffsets| {
            !group.event_flag_man_aob.is_blank() && !group.event_flag_layout.is_blank()
        };
        link.is_supported() && link.offsets().iter().any(has)
    }

    // ---------------------------------------------------------------- Reading the game

    /// Reads the game once, in a task. Does nothing when it is too early, when the user has paused it, or while another one
    /// reads. What goes wrong is in the [`info`](Self::info).
    pub fn poll(&self) -> Result<()> {
        let options = self.0.data.lock().options;
        if options.paused || !self.is_supported() {
            return Ok(());
        }
        let Some(mut reader) = self.0.reader.try_lock() else { return Ok(()) };
        // Several tools may show the flags. One that asks a little early shouldn't have to wait for its next turn
        let early = |last: Instant| last.elapsed().as_millis() * 10 < u128::from(options.interval) * 9;
        if reader.last.is_some_and(early) {
            return Ok(());
        }
        let result = self.read(&mut reader);
        reader.last = Some(Instant::now());
        match result {
            // The project is closed
            Err(error) if error.code == ErrorCode::Cancelled => Err(error),
            Err(error) => {
                self.drop_layout(&mut reader);
                let text = self.text("EVENTFLAG_Monitor_State_Read_Failed", &[&error.message]);
                self.set_status(MonitorStatus::Failed, text);
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    fn read(&self, reader: &mut Reader) -> Result<()> {
        let mut access = self.0.link.lock();
        let attach_id = match access.attach() {
            Ok(game) => game.attach_id(),
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => {
                let has_failed = self.0.link.status().state == LinkState::Failed;
                reader.found = None;
                self.drop_layout(reader);
                let status = if has_failed { MonitorStatus::Failed } else { MonitorStatus::NotRunning };
                self.set_status(status, error.message);
                return Ok(());
            }
        };
        let result = self.read_game(reader, &access, attach_id);
        if result.is_err() && access.game(attach_id).is_none() {
            // It ended just now, so of course it can't be read
            reader.found = None;
            self.drop_layout(reader);
            self.set_status(MonitorStatus::NotRunning, self.0.link.not_running());
            return Ok(());
        }
        result
    }

    fn read_game(&self, reader: &mut Reader, access: &Access, attach_id: u32) -> Result<()> {
        let Some(game) = access.game(attach_id) else { return Err(AppError::refused(self.0.link.not_running())) };
        if reader.found.as_ref().is_none_or(|(id, _)| *id != attach_id) {
            self.drop_layout(reader);
            // Not found is not looked for again in the same process
            let tables = Tables::find(game, self.0.link.offsets())?;
            if tables.is_none() {
                let text = self.text("EVENTFLAG_Monitor_State_Not_Found", &[game.version()]);
                self.set_status(MonitorStatus::NotFound, text);
            }
            reader.found = Some((attach_id, tables));
        }
        let Some((_, Some(tables))) = &reader.found else { return Ok(()) };
        let tables = tables.clone();

        let identity = match tables.identity(game)? {
            Ok(identity) => identity,
            Err(reason) => {
                self.drop_layout(reader);
                self.show_reason(reason);
                return Ok(());
            }
        };
        let known = self.0.data.lock().layout.clone().filter(|_| reader.identity.as_ref() == Some(&identity));
        let layout = match known {
            Some(layout) => layout,
            None => {
                self.drop_layout(reader);
                let Found { layout, skipped } = tables.layout(game)?;
                if layout.chunks().is_empty() {
                    self.show_reason(NoFlags::NoCharacter);
                    return Ok(());
                }
                let more =
                    if skipped > 0 { format!(", {skipped} chunk(s) without known flag IDs") } else { String::new() };
                tracing::info!(
                    "[Event Flags] Layout: {} chunks, {} region(s), {} KB{more}.",
                    layout.chunks().len(),
                    layout.regions().len(),
                    layout.size() / 1024,
                );
                let layout = Arc::new(layout);
                reader.identity = Some(identity);
                self.change(|data| (data.layout, data.skipped) = (Some(layout.clone()), skipped));
                layout
            }
        };

        let mut snapshot = std::mem::take(&mut reader.spare);
        snapshot.resize(layout.size(), 0);
        for region in layout.regions() {
            let part = &mut snapshot[region.offset..region.offset + region.length];
            if game.read_into(region.address, part).is_err() {
                if access.game(attach_id).is_none() {
                    return Err(AppError::refused(self.0.link.not_running()));
                }
                self.drop_layout(reader);
                let address = format!("0x{:X}", region.address);
                let text = self.text("EVENTFLAG_Monitor_State_Buffer_Read_Failed", &[&address]);
                self.set_status(MonitorStatus::Failed, text);
                return Ok(());
            }
        }
        if !tables.has_character(&layout, &snapshot) {
            reader.spare = snapshot;
            self.change_if(|data| data.start_again());
            self.show_reason(NoFlags::NoCharacter);
            return Ok(());
        }
        if let Some(before) = self.0.data.lock().compare(&layout, snapshot) {
            reader.spare = before;
        }
        self.set_status(MonitorStatus::Watching, self.text("EVENTFLAG_Monitor_State_Watching", &[]));
        Ok(())
    }

    fn show_reason(&self, reason: NoFlags) {
        let (status, text) = match reason {
            NoFlags::NoCharacter => {
                (MonitorStatus::NoCharacter, self.text("EVENTFLAG_Monitor_State_No_Character", &[]))
            }
            NoFlags::NoManager => (MonitorStatus::NotFound, self.text("EVENTFLAG_Monitor_State_No_Manager", &[])),
            NoFlags::Mismatch(slots, bytes, flags) => {
                let [slots, bytes, flags] = [slots, bytes, flags].map(|number| number.to_string());
                let text = self.text("EVENTFLAG_Monitor_State_Layout_Mismatch", &[&slots, &bytes, &flags]);
                (MonitorStatus::Failed, text)
            }
        };
        self.set_status(status, text);
    }

    fn drop_layout(&self, reader: &mut Reader) {
        reader.identity = None;
        self.change_if(|data| {
            let had = data.layout.take().is_some() | data.start_again();
            data.skipped = 0;
            had
        });
    }

    fn text(&self, key: &str, arguments: &[&str]) -> String {
        self.0.link.text(key, arguments)
    }

    fn set_status(&self, status: MonitorStatus, message: String) {
        self.change_if(|data| {
            let is_new = (data.status, &data.message) != (status, &message);
            (data.status, data.message) = (status, message);
            is_new
        });
    }

    fn change(&self, change: impl FnOnce(&mut Data)) {
        self.change_if(|data| {
            change(data);
            true
        });
    }

    fn change_if(&self, change: impl FnOnce(&mut Data) -> bool) {
        let mut data = self.0.data.lock();
        let is_changed = change(&mut data);
        data.version += u32::from(is_changed);
    }

    // ---------------------------------------------------------------- What the user does

    pub fn set_options(&self, options: MonitorOptions) {
        self.change(|data| data.options = options);
    }

    /// The next read is where it begins. The history stays.
    pub fn reset_baseline(&self) {
        self.change(|data| {
            data.start_again();
        });
    }

    pub fn clear_history(&self) {
        self.change(|data| {
            data.latest.clear();
            data.log.clear();
            data.unknown = 0;
        });
    }

    /// Closes the connection to the game, which other tools use too, and pauses. In a task: it waits for the one that reads.
    pub fn detach(&self) {
        self.change(|data| data.options.paused = true);
        let mut reader = self.0.reader.lock();
        self.0.link.detach();
        reader.found = None;
        self.drop_layout(&mut reader);
        self.set_status(MonitorStatus::Idle, String::new());
    }

    /// Turns a flag on or off in the running game, in a task. The next read shows it as written by the program, and the game
    /// saves it with the character. How it ended is in the [`info`](Self::info).
    pub fn write(&self, flag: i64, on: bool) -> Result<()> {
        let report = |failed: bool, message: String| {
            self.change(|data| data.last_write = Some(LastWrite { message, failed }));
        };
        let operation = match self.0.link.begin(Activity::Sending) {
            Ok(operation) => operation,
            Err(error) => {
                report(true, error.message);
                return Ok(());
            }
        };
        let reader = self.0.reader.lock();
        let result = self.write_flag(&reader, flag, on);
        drop(operation);
        match result {
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => report(true, self.text("EVENTFLAG_Write_Failed", &[&flag.to_string(), &error.message])),
            Ok(Err(message)) => report(true, message),
            Ok(Ok(message)) => report(false, message),
        }
        Ok(())
    }

    /// What to say about it, as an error when nothing could be written.
    fn write_flag(&self, reader: &Reader, flag: i64, on: bool) -> Result<Result<String, String>> {
        let id = flag.to_string();
        let not_watching = || Ok(Err(self.text("EVENTFLAG_Write_Not_Watching", &[])));
        let layout = {
            let data = self.0.data.lock();
            data.layout.clone().filter(|_| data.status == MonitorStatus::Watching)
        };
        let (Some(layout), Some((attach_id, Some(tables)))) = (layout, &reader.found) else { return not_watching() };
        let Some((index, mask)) = layout.locate(flag) else {
            return Ok(Err(self.text("EVENTFLAG_Write_Not_Stored", &[&id])));
        };
        let access = self.0.link.lock();
        let Some(game) = access.game(*attach_id) else { return not_watching() };
        // It has to go where the game keeps the flag now
        if tables.identity(game)?.ok() != reader.identity {
            return not_watching();
        }
        let address = layout.address_of(index).ok_or_else(|| AppError::internal("The flag is in no chunk"))?;
        let current = game.read_u8(address)?;
        let next = if on { current | mask } else { current & !mask };
        let state = self.text(if on { "EVENTFLAG_Tool_On" } else { "EVENTFLAG_Tool_Off" }, &[]);
        if next == current {
            return Ok(Ok(self.text("EVENTFLAG_Write_Already", &[&id, &state])));
        }
        game.write(address, &[next])?;
        self.0.data.lock().written.insert(flag, on);
        tracing::info!("[Event Flags] Set flag {flag} {}.", if on { "ON" } else { "OFF" });
        Ok(Ok(self.text("EVENTFLAG_Write_Done", &[&id, &state])))
    }

    // ---------------------------------------------------------------- What it knows

    pub fn info(&self) -> MonitorInfo {
        let data = self.0.data.lock();
        let stored = data.layout.as_ref().map_or(0, |layout| layout.chunks().len() as u32 * layout.flags_per_chunk());
        MonitorInfo {
            status: data.status,
            message: data.message.clone(),
            options: data.options,
            since: data.since,
            stored,
            skipped: data.skipped,
            unknown: data.unknown,
            last_write: data.last_write.clone(),
            version: data.version,
        }
    }

    /// Whether the flags have been read, so that changes are seen.
    pub fn is_watching(&self) -> bool {
        self.0.data.lock().snapshot.is_some()
    }

    /// Whether the running game stores the flag. None before that is known.
    pub fn is_stored(&self, flag: i64) -> Option<bool> {
        Some(self.0.data.lock().layout.as_ref()?.locate(flag).is_some())
    }

    /// As it was read last. None when it wasn't, or the game doesn't store the flag.
    pub fn is_on(&self, flag: i64) -> Option<bool> {
        self.0.data.lock().is_on(flag)
    }

    /// The last change of each flag, the newest first.
    pub fn latest(&self) -> Vec<FlagChange> {
        let mut changes: Vec<_> = self.0.data.lock().latest.values().copied().collect();
        changes.sort_unstable_by_key(|change| std::cmp::Reverse(change.number));
        changes
    }

    /// Every change, the newest first.
    pub fn log(&self) -> Vec<FlagChange> {
        self.0.data.lock().log.iter().copied().collect()
    }

    /// One change of the log. None when it has been dropped since.
    pub fn change_numbered(&self, number: u32) -> Option<FlagChange> {
        let data = self.0.data.lock();
        let at = data.log.front()?.number.checked_sub(number)?;
        data.log.get(at as usize).copied()
    }

    pub fn last_change(&self, flag: i64) -> Option<FlagChange> {
        self.0.data.lock().latest.get(&flag).copied()
    }

    /// The flags that the running game stores, in order. None before that is known.
    pub fn stored(&self, range: &RangeInclusive<i64>, limit: usize) -> Option<Vec<i64>> {
        let layout = self.0.data.lock().layout.clone()?;
        let flags = layout.stored(range).take(limit).collect();
        Some(flags)
    }

    /// The flags that are on, in order.
    pub fn on(&self, range: &RangeInclusive<i64>) -> Vec<i64> {
        let data = self.0.data.lock();
        match (&data.layout, &data.snapshot) {
            (Some(layout), Some(snapshot)) => layout.on(snapshot, range),
            _ => Vec::new(),
        }
    }
}

impl Data {
    /// Gives whether there was anything.
    fn start_again(&mut self) -> bool {
        self.written.clear();
        self.since = None;
        self.snapshot.take().is_some()
    }

    fn is_on(&self, flag: i64) -> Option<bool> {
        let (index, mask) = self.layout.as_ref()?.locate(flag)?;
        self.snapshot.as_ref()?.get(index).map(|byte| byte & mask != 0)
    }

    /// Records what is different now. Gives the snapshot from before.
    fn compare(&mut self, layout: &EventFlagLayout, snapshot: Vec<u8>) -> Option<Vec<u8>> {
        let before = self.snapshot.take();
        let changed = before.as_ref().map(|before| changed_bytes(before, &snapshot));
        match changed {
            None => self.begin(ChangeKind::Baseline),
            Some(changed) if changed.len() > BULK => self.begin(ChangeKind::Load),
            Some(changed) if !changed.is_empty() => {
                let at = now();
                for index in changed {
                    let old = before.as_ref().map_or(0, |before| before[index]);
                    self.record(layout, index, old, snapshot[index], at);
                }
                self.version += 1;
            }
            Some(_) => {}
        }
        self.snapshot = Some(snapshot);
        before
    }

    fn begin(&mut self, kind: ChangeKind) {
        let at = now();
        self.since = Some(at);
        self.written.clear();
        self.add(FlagChange { kind, flag: 0, on: false, at, number: 0, count: 0, written: false });
        self.version += 1;
    }

    fn record(&mut self, layout: &EventFlagLayout, index: usize, old: u8, new: u8, at: i64) {
        let Some(chunk) = layout.chunk_at(index) else {
            self.unknown += 1;
            return;
        };
        for bit in (0..8).filter(|bit| (old ^ new) & (1 << bit) != 0) {
            let Some(flag) = layout.flag_at(chunk, index, bit) else {
                self.unknown += 1;
                continue;
            };
            let on = new & (1 << bit) != 0;
            let count = self.latest.get(&flag).map_or(0, |last| last.count) + 1;
            let written = self.written.remove(&flag) == Some(on);
            let change = self.add(FlagChange { kind: ChangeKind::Flag, flag, on, at, number: 0, count, written });
            self.latest.insert(flag, change);
        }
    }

    /// Gives it its number.
    fn add(&mut self, change: FlagChange) -> FlagChange {
        self.changes += 1;
        let change = FlagChange { number: self.changes, ..change };
        self.log.push_front(change);
        self.log.truncate(LOG_LENGTH);
        change
    }
}

/// Where two snapshots differ. Stops soon after [`BULK`].
fn changed_bytes(before: &[u8], after: &[u8]) -> Vec<usize> {
    const PIECE: usize = 64;
    let mut changed = Vec::new();
    for (piece, (before, after)) in before.chunks(PIECE).zip(after.chunks(PIECE)).enumerate() {
        if before != after {
            let differs = before.iter().zip(after).enumerate().filter(|(_, (before, after))| before != after);
            changed.extend(differs.map(|(at, _)| piece * PIECE + at));
            if changed.len() > BULK {
                break;
            }
        }
    }
    changed
}
