//! The user's comments on events and their lines (`Data/EmevdComments.cs`). They aren't in the event files, but with the project:
//! `.smithbox/Project/EMEVD/Comments/<file>.json` has `{ event ID: { place: text } }`, where the place is `event` or the index of a
//! line in the saved file.
//!
//! A comment belongs to its event or line, so it moves with it, and is there again when a deletion is undone. As the places are
//! those of the saved file, comments are written with the file, or at once while it has no unsaved changes.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;

use indexmap::IndexMap;
use sb_contract::{Project, Result, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_project::vfs::{ProjectFiles, Text, VfsPath, WriteOptions};
use sb_settings::{json, Localization};
use serde::Serialize;

use super::data::{Content, EmevdData, EventFile};
use super::{text_of, words};

/// The place of a comment on the event itself.
const EVENT: &str = "event";

/// By event ID, then by place. The texts are null in no file that this program wrote.
pub(super) type StoredComments = IndexMap<String, Option<IndexMap<String, Option<String>>>>;

/// The comments of an open file.
#[derive(Debug, Default)]
pub(super) struct FileComments {
    /// By the id of the event or line.
    texts: HashMap<u32, String>,
    /// Those whose place wasn't there, as the file was changed by another program. They are kept while no other has the place.
    lost: IndexMap<String, IndexMap<String, String>>,
    /// Goes up with every change.
    changes: u64,
    /// `changes` when they were written the last time.
    written: u64,
}

fn path_of(name: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("/.smithbox/Project/EMEVD/Comments/{name}.json"))
}

/// The comments of a file, or `None` when it has none. What can't be read is in the log.
pub(super) fn read(files: &ProjectFiles, name: &str, text: &Text) -> Option<StoredComments> {
    let path = path_of(name).ok()?;
    let read = || -> Result<_> {
        let Some(data) = files.project().try_read(&path)? else { return Ok(None) };
        parse(&data)
    };
    read().unwrap_or_else(|error| {
        tracing::error!("{}: {error}", text("EMEVD_Comments_Failed_Load", &[path.as_str()]));
        None
    })
}

fn parse(data: &[u8]) -> Result<Option<StoredComments>> {
    // `null` is a file too
    json::from_str(&json::decode(data))
}

/// As `long.TryParse`.
fn number(text: &str) -> Option<i64> {
    text.trim_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c)).parse().ok()
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

impl Content {
    /// Gives the events and lines of a file that was just read their comments.
    pub(super) fn attach(&mut self, stored: StoredComments) {
        for (key, places) in stored {
            let event = number(&key).and_then(|id| self.with_id(id)).map(|event| (event.uid, event.lines().to_vec()));
            for (place, text) in places.into_iter().flatten() {
                let Some(text) = text.filter(|text| !is_blank(text)) else { continue };
                let block = event.as_ref().and_then(|(event, lines)| match place == EVENT {
                    true => Some(*event),
                    false => lines.get(usize::try_from(number(&place)?).ok()?).copied(),
                });
                match block.filter(|block| !self.comments.texts.contains_key(block)) {
                    Some(block) => drop(self.comments.texts.insert(block, text)),
                    None => drop(self.comments.lost.entry(key.clone()).or_default().insert(place, text)),
                }
            }
        }
    }

    /// The comment on an event or line, by its id.
    pub fn comment(&self, uid: u32) -> Option<&str> {
        self.comments.texts.get(&uid).map(String::as_str)
    }

    /// An empty text takes the comment away. False when that is what it was.
    fn set_comment(&mut self, uid: u32, text: &str) -> bool {
        let text = Some(text.trim_end()).filter(|text| !text.is_empty());
        if self.comment(uid) == text {
            return false;
        }
        match text {
            Some(text) => drop(self.comments.texts.insert(uid, text.to_owned())),
            None => drop(self.comments.texts.remove(&uid)),
        }
        self.comments.changes += 1;
        true
    }

    /// The comments by their places as the file is now.
    fn stored_comments(&self) -> BTreeMap<Key, BTreeMap<Key, &str>> {
        let mut all: BTreeMap<Key, BTreeMap<Key, &str>> = BTreeMap::new();
        let mut add = |event: String, place: String, text| {
            // With two events of one ID the first has the place
            all.entry(Key(event)).or_default().entry(Key(place)).or_insert(text);
        };
        for event in self.events() {
            let id = event.event().id.to_string();
            let lines = event.lines().iter().enumerate().map(|(index, line)| (index.to_string(), *line));
            for (place, uid) in std::iter::once((EVENT.to_owned(), event.uid)).chain(lines) {
                if let Some(text) = self.comment(uid) {
                    add(id.clone(), place, text);
                }
            }
        }
        for (event, places) in &self.comments.lost {
            for (place, text) in places {
                add(event.clone(), place.clone(), text);
            }
        }
        all
    }
}

/// An event ID or a place, sorted as in the files: `event`, then numbers, then anything else.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
struct Key(String);

impl Ord for Key {
    fn cmp(&self, other: &Self) -> Ordering {
        let rank = |key: &Self| match number(&key.0) {
            _ if key.0 == EVENT => (0, 0),
            Some(number) => (1, number),
            None => (2, 0),
        };
        // C# takes `1` and `01` for one key, and loses the text of the second
        let by_text = || self.0.encode_utf16().cmp(other.0.encode_utf16());
        rank(self).cmp(&rank(other)).then_with(by_text)
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The comments of a file as a save writes them, with those of the events that it writes.
pub(super) struct CommentFile {
    file: u32,
    path: VfsPath,
    /// Where one goes that couldn't be read.
    copy: VfsPath,
    /// `None` when there are none, so that the file goes.
    json: Option<String>,
    changes: u64,
    text: Text,
}

impl CommentFile {
    /// `None` when there is nothing to write. A file with comments always is something, as edits move their places: C# only writes
    /// them when a comment was changed, and they belong to other lines afterwards.
    pub fn new(file: &EventFile, text: &Text) -> Result<Option<Self>> {
        let Some(content) = &file.content else { return Ok(None) };
        let FileComments { changes, written, .. } = content.comments;
        let stored = content.stored_comments();
        if stored.is_empty() && changes == written {
            return Ok(None);
        }
        let json = match stored.is_empty() {
            true => None,
            false => Some(json::to_string(&stored, json::Encoder::Default)?),
        };
        let path = path_of(&file.name)?;
        let copy = path.with_suffix(".bak")?;
        Ok(Some(Self { file: file.id, path, copy, json, changes, text: text.clone() }))
    }

    /// The files that it writes.
    pub fn paths(&self) -> [&VfsPath; 2] {
        [&self.path, &self.copy]
    }

    /// Writes it if it is different. An old file without comments isn't deleted, but moved to the project's backups.
    fn write(&self, files: &ProjectFiles) -> Result<()> {
        let old = files.project().try_read(&self.path)?;
        match &self.json {
            Some(json) if old.as_deref() != Some(json.as_bytes()) => {
                // It was shown as one without comments
                if let Some(old) = old.filter(|old| parse(old).is_err()) {
                    files.write(&self.copy, &old, &WriteOptions::NO_COPIES)?;
                }
                files.write(&self.path, json.as_bytes(), &WriteOptions::NO_COPIES)
            }
            None if old.is_some() => files.remove(&self.path).map(drop),
            _ => Ok(()),
        }
    }

    /// With the event file, which is written already: a failure is only a warning, and the comments wait for the next save.
    pub fn write_or_warn(&self, files: &SaveFiles) -> bool {
        let Err(error) = self.write(files.files()) else { return true };
        let message = self.failed(&error);
        tracing::error!("{message}");
        files.warn(message);
        false
    }

    fn failed(&self, error: &dyn Display) -> String {
        format!("{}: {error}", (self.text)("EMEVD_Comments_Failed_Save", &[self.path.as_str()]))
    }

    /// To be called with the project locked, after it was written.
    pub fn note(&self, project: &mut Project) {
        let data = project.parts.get_mut::<EmevdData>().ok();
        if let Some(content) = data.and_then(|data| data.file_mut(self.file)?.content.as_mut()) {
            content.comments.written = self.changes;
        }
    }
}

/// The files of comments that were changed while their event file has no unsaved changes.
pub(super) fn pending_files(project: &Project) -> Result<Vec<PendingFile>> {
    let data = EmevdData::of(project)?;
    let text = text_of(words(project));
    let is_waiting = |file: &&EventFile| {
        file.content.as_ref().is_some_and(|content| {
            content.comments.changes != content.comments.written && !project.documents().is_unsaved(content.doc)
        })
    };
    let mut pending = Vec::new();
    for file in data.files().iter().filter(is_waiting) {
        let Some(comments) = CommentFile::new(file, &text)? else { continue };
        let comments = std::sync::Arc::new(comments);
        let written = comments.clone();
        let (name, paths) = (comments.path.relative().to_owned(), comments.paths().map(VfsPath::clone).to_vec());
        let write = move |files: &SaveFiles| {
            comments.write(files.files()).inspect_err(|error| tracing::error!("{}", comments.failed(error)))
        };
        pending.push(PendingFile::new(name, Vec::new(), paths, write).on_saved(move |project| written.note(project)));
    }
    Ok(pending)
}

/// Sets the comment of an event or line, or takes it away with an empty text. It is written at once, unless its file has unsaved
/// changes: then it comes with that. No step to undo, as in C#.
pub fn set_comment(cx: &TaskContext, uid: u32, comment: &str) -> Result<()> {
    let is_new = cx.edit(|project| {
        let place = EmevdData::of(project)?.find(uid)?;
        let (file, doc) = (place.file.id, place.content.doc);
        let content = project.parts.get_mut::<EmevdData>()?.file_mut(file).and_then(|file| file.content.as_mut());
        let is_new = content.is_some_and(|content| content.set_comment(uid, comment));
        if is_new {
            let version = project.next_version();
            super::reading::announce(project, version, doc, &[uid]);
        }
        Ok(is_new)
    })?;
    if !is_new {
        return Ok(());
    }
    let report = sb_edit::save(cx, pending_files)?;
    match report.failed.into_iter().next() {
        Some(failed) => {
            let message = cx.shared().get::<Localization>().format("EMEVD_Comments_Failed_Save", &[&failed.name]);
            Err(sb_contract::AppError { message, ..failed.error.clone().with_details(failed.error.message) })
        }
        None => Ok(()),
    }
}
