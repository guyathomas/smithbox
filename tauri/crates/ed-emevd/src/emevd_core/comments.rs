//! The user's comments on events and their lines (`Data/EmevdComments.cs`). They aren't in the event files, but with the project:
//! `.smithbox/Project/EMEVD/Comments/<file>.json` has `{ event ID: { place: text } }`, where the place is `event` or the index of a
//! line in the saved file.
//!
//! A comment belongs to its event or line, so it moves with it, and is there again when a deletion is undone. As the places are
//! those of the saved file, comments are written with the file, or at once while it has no unsaved changes.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_project::vfs::{ProjectFiles, Text, VfsPath, WriteOptions};
use sb_settings::{json, Localization};
use serde::Serialize;

use super::data::{Content, EmevdData, EventFile};
use super::{text_of, words};

/// The place of a comment on the event itself.
const EVENT: &str = "event";

/// By event ID, then by place. The texts are null in no file that this program wrote.
type StoredComments = IndexMap<String, Option<IndexMap<String, Option<String>>>>;

/// The comments of an open file.
#[derive(Debug, Default)]
pub(super) struct FileComments {
    /// By the id of the event or line.
    texts: HashMap<u32, String>,
    /// Those whose place wasn't there, as the file was changed by another program. They are kept while no other has the place.
    lost: IndexMap<String, IndexMap<String, String>>,
    /// What a save would have written when they were read or written the last time. As long as it is the same, there is nothing to
    /// write.
    known: Option<String>,
    /// The user edited a comment or the sidecar failed after an event save.
    /// Most files never need another comparison during an unsaved-files query.
    pub(super) pending: bool,
    on_disk: OnDisk,
}

/// The file with the comments, when it was read or written the last time.
#[derive(Debug, Default, Clone, PartialEq)]
enum OnDisk {
    #[default]
    Missing,
    Found(Arc<[u8]>),
    /// It couldn't be opened, or isn't one with comments.
    Unread,
}

/// The comments of a file that is being read.
#[derive(Default)]
pub(super) struct ReadComments {
    stored: Option<StoredComments>,
    on_disk: OnDisk,
}

fn path_of(name: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("/.smithbox/Project/EMEVD/Comments/{name}.json"))
}

/// The comments of a file. What can't be read is in the log.
pub(super) fn read(files: &ProjectFiles, name: &str, text: &Text) -> ReadComments {
    let Ok(path) = path_of(name) else { return ReadComments::default() };
    let read = || -> Result<_> {
        let Some(data) = files.project().try_read(&path)? else { return Ok(ReadComments::default()) };
        Ok(ReadComments { stored: parse(&data)?, on_disk: OnDisk::Found(data) })
    };
    read().unwrap_or_else(|error| {
        tracing::error!("{}: {error}", text("EMEVD_Comments_Failed_Load", &[path.as_str()]));
        ReadComments { stored: None, on_disk: OnDisk::Unread }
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
    pub(super) fn attach(&mut self, comments: ReadComments) {
        self.comments.on_disk = comments.on_disk;
        for (key, places) in comments.stored.into_iter().flatten() {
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
        // Without it they would only be written again
        self.comments.known = self.comments_as_json().unwrap_or_default();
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
        self.comments.pending = true;
        true
    }

    /// Undo can put comments back in their old places without a sidecar write.
    pub(super) fn pending_comments(&self) -> bool {
        self.comments.pending && !matches!(self.comments_as_json(), Ok(json) if json == self.comments.known)
    }

    /// The file with the comments as a save would write it now, or `None` when there are none, so that the file goes.
    fn comments_as_json(&self) -> Result<Option<String>> {
        if self.comments.texts.is_empty() && self.comments.lost.is_empty() {
            return Ok(None);
        }
        let stored = self.stored_comments();
        if stored.is_empty() {
            return Ok(None);
        }
        Ok(Some(json::to_string(&stored, json::Encoder::Default)?))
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
            if let Some(text) = self.comment(event.uid) {
                add(id.clone(), EVENT.to_owned(), text);
            }
            for (index, line) in event.lines().iter().enumerate() {
                if let Some(text) = self.comment(*line) {
                    add(id.clone(), index.to_string(), text);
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
    doc: DocId,
    path: VfsPath,
    /// Where one goes that has other comments than those that were read.
    copy: VfsPath,
    /// `None` when there are none, so that the file goes.
    json: Option<String>,
    on_disk: OnDisk,
    text: Text,
}

impl CommentFile {
    /// `None` when there is nothing to write: no comment and no place of one is another than in the file. C# only writes them when a
    /// comment was changed, and they belong to other lines after an edit that moves lines.
    pub fn new(file: &EventFile, text: &Text) -> Result<Option<Self>> {
        let Some(content) = &file.content else { return Ok(None) };
        let json = content.comments_as_json()?;
        if json == content.comments.known {
            return Ok(None);
        }
        let path = path_of(&file.name)?;
        let copy = path.with_suffix(".bak")?;
        let on_disk = content.comments.on_disk.clone();
        Ok(Some(Self { file: file.id, doc: content.doc, path, copy, json, on_disk, text: text.clone() }))
    }

    /// The files that it writes.
    pub fn paths(&self) -> [&VfsPath; 2] {
        [&self.path, &self.copy]
    }

    /// A retry can find the same copy again. Keep all distinct outside revisions.
    fn keep_copy(&self, files: &ProjectFiles, review: &mut sb_project::vfs::WriteReview, old: &[u8]) -> Result<()> {
        for index in 0.. {
            let copy = if index == 0 { self.copy.clone() } else { self.copy.with_suffix(&format!(".{index}"))? };
            match files.project().try_read(&copy)? {
                // A link back to the JSON would track the replacement instead of keeping these bytes.
                Some(existing) if &*existing != old || files.check_unlinked(&copy).is_err() => continue,
                Some(_) => {}
                None => files.write_new(&copy, old)?,
            }
            files.protect_copy(review, &copy, old)?;
            let message = (self.text)("EMEVD_Comments_Others_Kept", &[self.path.as_str(), copy.as_str()]);
            tracing::warn!("{message}");
            break;
        }
        Ok(())
    }

    /// Writes it if it is different. An old file without comments isn't deleted, but moved to the project's backups.
    fn write(&self, files: &ProjectFiles) -> Result<()> {
        let mut review = files.review_write(std::slice::from_ref(&self.path))?;
        if files.writes_redirected() {
            // Recovery leaves the live file alone. An empty object lets the user
            // restore removal of the last comment by copying this file back.
            let json = self.json.as_deref().unwrap_or("{}");
            return files.write_reviewed(review, &[(&self.path, json.as_bytes())], &WriteOptions::NO_COPIES);
        }
        let old = files.project().try_read(&self.path)?;
        let changed = old.as_ref().filter(|old| !matches!(&self.on_disk, OnDisk::Found(known) if known == *old));
        match &self.json {
            Some(json) if old.as_deref() != Some(json.as_bytes()) => {
                // Nobody has seen those that couldn't be read, or that another program wrote meanwhile
                if let Some(old) = changed {
                    self.keep_copy(files, &mut review, old)?;
                }
                files.write_reviewed(review, &[(&self.path, json.as_bytes())], &WriteOptions::NO_COPIES)
            }
            None if changed.is_some() => {
                Err(AppError::conflict((self.text)("EMEVD_Comments_Changed", &[self.path.as_str()])))
            }
            None if old.is_some() => files.remove_reviewed(review, &self.path).map(drop),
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
        let content = data.and_then(|data| data.file_mut(self.file)?.content.as_mut());
        if let Some(content) = content.filter(|content| content.doc == self.doc) {
            content.comments.known = self.json.clone();
            let data = self.json.as_ref().map(|json| Arc::from(json.as_bytes()));
            content.comments.on_disk = data.map_or(OnDisk::Missing, OnDisk::Found);
            // A new comment may have arrived while the saved snapshot was being written.
            content.comments.pending = content.pending_comments();
        }
    }
}

/// A comment gets a separate job only when its event file is not being
/// written, including an unmodified file explicitly saved from a view.
pub(super) fn pending_files(project: &Project, shown: Option<u32>) -> Result<Vec<PendingFile>> {
    let data = EmevdData::of(project)?;
    let text = text_of(words(project));
    let is_waiting =
        |file: &&EventFile| file.content.as_ref().is_some_and(|content| !project.documents().is_unsaved(content.doc));
    let mut pending = Vec::new();
    for file in data.files().iter().filter(is_waiting) {
        if Some(file.id) == shown {
            continue;
        }
        let Some(comments) = CommentFile::new(file, &text)? else { continue };
        let comments = Arc::new(comments);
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
            super::reading::announce(project, version, Some(doc), &[uid]);
            project.update_unsaved();
        }
        Ok(is_new)
    })?;
    if is_new {
        write_comments(cx)
    } else {
        Ok(())
    }
}

/// Sets the comments of several events or lines of a file. The answer is whether any is another now. [`write_comments`] writes them.
pub(crate) fn set_comments<'a>(
    project: &mut Project,
    file: u32,
    comments: impl Iterator<Item = (u32, &'a str)>,
) -> Result<bool> {
    let doc = EmevdData::of(project)?.file(file)?.read()?.doc;
    let content = project.parts.get_mut::<EmevdData>()?.file_mut(file).and_then(|file| file.content.as_mut());
    let Some(content) = content else { return Ok(false) };
    let new: Vec<u32> = comments.filter(|(uid, text)| content.set_comment(*uid, text)).map(|(uid, _)| uid).collect();
    if !new.is_empty() {
        let version = project.next_version();
        super::reading::announce(project, version, Some(doc), &new);
        project.update_unsaved();
    }
    Ok(!new.is_empty())
}

/// Writes the comments of all files that have no unsaved changes.
pub(crate) fn write_comments(cx: &TaskContext) -> Result<()> {
    let report = sb_edit::save(cx, |project| pending_files(project, None))?;
    match report.failed.into_iter().next() {
        Some(failed) => {
            let message = cx.shared().get::<Localization>().format("EMEVD_Comments_Failed_Save", &[&failed.name]);
            Err(sb_contract::AppError { message, ..failed.error.clone().with_details(failed.error.message) })
        }
        None => Ok(()),
    }
}
