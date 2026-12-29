//! The user's comments on states, transitions and commands (`EsdComments.cs`). They aren't in the ESD but in a file of the
//! project for each container. There a comment has an anchor, the place of its block in its machine:
//!
//! - `12`: a state
//! - `12/entry/0`: a command of a state, also `while` and `exit`
//! - `12/c1/c0`: a transition, here a subcondition of the state's second one
//! - `12/c1/p2`: a command of a transition
//!
//! In memory a comment belongs to its block, so it stays with it when the block is moved or its deletion undone. That is
//! why the file is written with the container: only then do the anchors fit the ESDs that are saved.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use indexmap::IndexMap;
use sb_contract::event::{Cause, DocChanged};
use sb_contract::{AppError, ChangedIds, DocId, Event, Project, Result, TaskContext};
use sb_edit::{Edit, SaveFiles};
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::json::{self, Encoder};

use super::containers::{no_block, no_file, Scripts};
use super::loading::Reading;
use super::saving::comments_file;
use super::{Container, EsdBank};
use crate::esd_core::{Block, EsdModel, Machine, ObjectId};

const FOLDER: &str = ".smithbox/Project/ESD/Comments";

/// Comments by their anchors. C# reads a null anywhere in the file, and keeps it for an ESD that it can't read.
type Anchors = IndexMap<String, Option<String>>;
type Machines = IndexMap<String, Option<Anchors>>;
/// By the name of the ESD.
type CommentsJson = IndexMap<String, Option<Machines>>;

pub(super) struct ReadComments {
    values: CommentsJson,
    disk: Option<Scripts>,
}

#[derive(Debug, Default)]
pub(super) struct FileComments {
    pub texts: HashMap<u32, String>,
    /// Those without a block, which go back into the file as long as no other comment takes their place. All of an ESD that
    /// can't be read are here.
    lost: Machines,
}

/// The state of the file with the comments of a container.
#[derive(Debug, Default)]
pub(super) struct Sidecar {
    /// What it was last read or written as. Empty without comments.
    json: String,
    /// The file can contain comments for other scripts and formatting not in the editor.
    disk: Option<Scripts>,
    /// How often a comment was set, and how often when the file was last written.
    changes: u32,
    saved: u32,
}

/// The new content of such a file.
pub(super) struct CommentsFile {
    pub path: VfsPath,
    json: String,
    expected: Option<Scripts>,
    changes: u32,
}

impl FileComments {
    fn new(model: Option<&EsdModel>, machines: Machines) -> Self {
        let Some(model) = model else { return Self { lost: machines, ..Self::default() } };
        let mut comments = Self::default();
        for (key, anchors) in machines {
            let machine = parse_id(&key).and_then(|id| model.machine(id));
            for (anchor, text) in anchors.unwrap_or_default() {
                let Some(text) = text.filter(|text| !text.trim().is_empty()) else { continue };
                let block = machine.and_then(|machine| resolve(model, machine, &anchor));
                match block.map(|block| comments.texts.entry(block.uid())) {
                    Some(Entry::Vacant(place)) => drop(place.insert(text)),
                    _ => {
                        let lost = comments.lost.entry(key.clone()).or_default();
                        lost.get_or_insert_default().insert(anchor, Some(text));
                    }
                }
            }
        }
        comments
    }

    /// `false` when it is as it was.
    fn set(&mut self, block: u32, text: &str) -> bool {
        let text = text.trim_end();
        match text.is_empty() {
            true => self.texts.remove(&block).is_some(),
            false => self.texts.insert(block, text.to_owned()).is_none_or(|old| old != text),
        }
    }

    fn to_json(&self, model: Option<&EsdModel>) -> Machines {
        let Some(model) = model else { return self.lost.clone() };
        let mut json = Machines::new();
        if self.texts.is_empty() && self.lost.is_empty() {
            return json;
        }
        let mut machines: Vec<_> = model.machines().iter().collect();
        machines.sort_unstable_by_key(|(id, _)| **id);
        for (id, machine) in machines {
            let key = id.to_string();
            let mut anchors = self.anchors(model, machine);
            for (anchor, text) in self.lost.get(&key).into_iter().flatten().flatten() {
                anchors.entry(anchor.clone()).or_insert_with(|| text.clone());
            }
            sort(&mut anchors);
            if !anchors.is_empty() {
                json.insert(key, Some(anchors));
            }
        }
        for (key, lost) in &self.lost {
            if parse_id(key).is_none_or(|id| model.machine(id).is_none()) {
                json.insert(key.clone(), lost.clone());
            }
        }
        json
    }

    /// The comments of a machine by where their blocks are now. One that is in several places counts at the first.
    fn anchors(&self, model: &EsdModel, machine: &Machine) -> Anchors {
        let mut anchors = Anchors::new();
        let mut seen = HashSet::new();
        let mut add = |uid: u32, anchor: &dyn Fn() -> String| {
            let is_first = seen.insert(uid);
            if let Some(text) = self.texts.get(&uid).filter(|_| is_first) {
                anchors.insert(anchor(), Some(text.clone()));
            }
            is_first
        };
        let mut states: Vec<_> = machine.iter().collect();
        states.sort_unstable_by_key(|(id, _)| **id);
        for (id, state) in states {
            add(state.uid(), &|| id.to_string());
            let state = &model[*state];
            for (name, list) in [("entry", &state.entry), ("while", &state.during), ("exit", &state.exit)] {
                for (index, command) in list.iter().enumerate() {
                    add(command.uid(), &|| format!("{id}/{name}/{index}"));
                }
            }
            // The lists that lead to the current condition, each with the place after it. C# calls itself, which ends the
            // program when a damaged file nests too many
            let mut open = vec![(&state.conditions, 0)];
            while let Some((list, next)) = open.last_mut() {
                let Some(condition) = list.get(*next) else {
                    open.pop();
                    continue;
                };
                *next += 1;
                let place = || {
                    open.iter().fold(id.to_string(), |mut place, (_, next)| {
                        let _ = write!(place, "/c{}", next - 1);
                        place
                    })
                };
                if !add(condition.uid(), &place) {
                    continue;
                }
                let condition = &model[*condition];
                for (index, command) in condition.pass.iter().enumerate() {
                    add(command.uid(), &|| format!("{}/p{index}", place()));
                }
                open.push((&condition.subconditions, 0));
            }
        }
        anchors
    }
}

/// The block at an anchor.
fn resolve(model: &EsdModel, machine: &Machine, anchor: &str) -> Option<Block> {
    let mut parts = anchor.split('/');
    let state_id = *machine.get(&parse_id(parts.next()?)?)?;
    let state = &model[state_id];
    let parts: Vec<_> = parts.collect();
    let commands = match parts.first() {
        None => return Some(Block::State(state_id)),
        Some(&"entry") => &state.entry,
        Some(&"while") => &state.during,
        Some(&"exit") => &state.exit,
        Some(_) => {
            let mut conditions = &state.conditions;
            let mut found = None;
            for (at, part) in parts.iter().enumerate() {
                if let Some(index) = part.strip_prefix('c') {
                    let condition = *conditions.get(parse_index(index)?)?;
                    conditions = &model[condition].subconditions;
                    found = Some(condition);
                } else {
                    let index = part.strip_prefix('p').filter(|_| at + 1 == parts.len())?;
                    return model[found?].pass.get(parse_index(index)?).copied().map(Block::Command);
                }
            }
            return found.map(Block::Condition);
        }
    };
    match parts[..] {
        [_, index] => commands.get(parse_index(index)?).copied().map(Block::Command),
        _ => None,
    }
}

/// As `long.TryParse`, which allows spaces around the number, a sign, and nulls behind it.
fn parse_id(text: &str) -> Option<i64> {
    let is_space = |c: char| matches!(c, ' ' | '\t'..='\r');
    text.trim_end_matches('\0').trim_matches(is_space).parse().ok()
}

fn parse_index(text: &str) -> Option<usize> {
    parse_id(text).and_then(|index| usize::try_from(index).ok())
}

fn sort<T>(map: &mut IndexMap<String, T>) {
    map.sort_by(|a, _, b, _| a.encode_utf16().cmp(b.encode_utf16()));
}

fn parse(data: &[u8]) -> Result<CommentsJson> {
    // C# reads a file that is only "null" as one without comments
    Ok(json::from_str::<Option<CommentsJson>>(&json::decode(data))?.unwrap_or_default())
}

/// The file with a container's comments.
fn path_of(container: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("{FOLDER}/{container}.json"))
}

/// Reads the comments of a container. None when there is no such file, or one that can't be read.
pub(super) fn read(reading: &Reading, container: &str) -> ReadComments {
    let data = path_of(container).and_then(|path| reading.model.files.project().try_read(&path));
    let disk = data.as_ref().ok().and_then(|data| data.as_deref()).map(Scripts::file);
    let comments = data.and_then(|data| data.map_or(Ok(CommentsJson::new()), |data| parse(&data)));
    let values = comments.unwrap_or_else(|error| {
        tracing::error!("{}: {error}", (reading.text)("ESD_Comments_Failed_Load", &[container]));
        CommentsJson::new()
    });
    ReadComments { values, disk }
}

impl Sidecar {
    pub fn mark_unsaved(&mut self) {
        self.changes += 1;
    }
}

impl CommentsFile {
    pub fn write(&self, files: &SaveFiles) -> Result<()> {
        let files = files.files();
        let mut review = files.review_write(std::slice::from_ref(&self.path))?;
        if files.writes_redirected() {
            // Recovery is restored by copying files. An empty object carries
            // a pending removal without touching the original comments.
            let json = if self.json.is_empty() { "{}" } else { &self.json };
            return files.write_reviewed(review, &[(&self.path, json.as_bytes())], &WriteOptions::NO_COPIES);
        }
        let old = files.project().try_read(&self.path)?;
        let damaged = old.as_deref().filter(|bytes| parse(bytes).is_err());
        if old.as_deref().map(Scripts::file) != self.expected && (damaged.is_none() || self.json.is_empty()) {
            return Err(AppError::conflict(format!("{} changed outside Smithbox", self.path)));
        }
        if self.json.is_empty() {
            return files.remove_reviewed(review, &self.path).map(drop);
        }
        // Keep the first damaged file and any distinct later revisions. A
        // failed write can be retried without creating another identical copy.
        if let Some(old) = damaged {
            for index in 0.. {
                let suffix = if index == 0 { ".bak".to_owned() } else { format!(".bak.{index}") };
                let copy = self.path.with_suffix(&suffix)?;
                // A link to the damaged file would also point at its replacement.
                files.check_unlinked(&copy)?;
                match files.project().try_read(&copy)? {
                    Some(existing) if &*existing != old => continue,
                    Some(_) => {}
                    None => files.write_new(&copy, old)?,
                }
                files.protect_copy(&mut review, &copy, old)?;
                break;
            }
        }
        files.write_reviewed(review, &[(&self.path, self.json.as_bytes())], &WriteOptions::NO_COPIES)
    }

    pub fn note_saved(&self, sidecar: &mut Sidecar) {
        sidecar.json.clone_from(&self.json);
        sidecar.disk = (!self.json.is_empty()).then(|| Scripts::file(self.json.as_bytes()));
        sidecar.saved = self.changes;
    }
}

impl EsdBank {
    /// Gives the files of a container the comments that were read with them.
    pub(super) fn attach_comments(&mut self, doc: DocId, comments: &ReadComments) -> Result<()> {
        for file in self.files.values_mut().filter(|file| file.container == doc) {
            let machines = comments.values.get(&file.name).cloned().flatten().unwrap_or_default();
            file.comments = FileComments::new(file.model(), machines);
        }
        let json = self.containers.get(&doc).map(|container| self.comments_json(container)).transpose()?;
        if let Some(container) = self.containers.get_mut(&doc) {
            container.comments.json = json.unwrap_or_default();
            container.comments.disk = comments.disk;
        }
        Ok(())
    }

    /// Empty without comments.
    fn comments_json(&self, container: &Container) -> Result<String> {
        let mut json = CommentsJson::new();
        for file in self.files_of(container) {
            let machines = file.comments.to_json(file.model());
            if !machines.is_empty() {
                json.insert(file.name.clone(), Some(machines));
            }
        }
        sort(&mut json);
        match json.is_empty() {
            true => Ok(String::new()),
            false => json::to_string(&json, Encoder::Default),
        }
    }

    /// Only compare a clean script's comments if an edit or a failed write could have left them pending.
    /// Setting the old text back cancels the pending write, including after an external change.
    pub(super) fn pending_comments(&self, container: &Container) -> bool {
        let sidecar = &container.comments;
        sidecar.changes != sidecar.saved && !matches!(self.comments_to_save(container), Ok(None))
    }

    /// The comments of a container when its file with them isn't up to date. That is also so when a block was moved or an
    /// ESD renamed; C# only looks whether a comment was set, and the others are then at the wrong places.
    pub(super) fn comments_to_save(&self, container: &Container) -> Result<Option<CommentsFile>> {
        let Sidecar { json: old, changes, .. } = &container.comments;
        let json = self.comments_json(container)?;
        if json == *old {
            return Ok(None);
        }
        Ok(Some(CommentsFile {
            path: path_of(&container.name)?,
            json,
            expected: container.comments.disk,
            changes: *changes,
        }))
    }
}

/// Sets the comment of a state, condition or command, or removes it when the text is empty. This is no step that can be
/// undone. The answer is the container when the comment changed: it is unsaved until the next save.
pub fn change_comment(project: &mut Project, block: u32, text: &str) -> Result<Option<DocId>> {
    let (file, _) = project.parts.get::<EsdBank>()?.find_block(block).ok_or_else(no_block)?;
    let (file, doc) = (file.id, file.container);
    Ok(change_comments(project, file, [(block, text)])?.then_some(doc))
}

/// [`change_comment`] for blocks of one file. The answer is whether any comment changed.
pub fn change_comments<'a>(
    project: &mut Project,
    file: u32,
    comments: impl IntoIterator<Item = (u32, &'a str)>,
) -> Result<bool> {
    let bank = project.parts.get_mut::<EsdBank>()?;
    let file = bank.files.get_mut(&file).ok_or_else(no_file)?;
    let doc = file.container;
    let changed = comments.into_iter().filter(|(block, text)| file.comments.set(*block, text));
    let changed: Vec<_> = changed.map(|(block, _)| block).collect();
    if changed.is_empty() {
        return Ok(false);
    }
    if let Some(container) = bank.containers.get_mut(&doc) {
        container.comments.mark_unsaved();
    }
    let version = project.next_version();
    project.emit(Event::DocChanged(DocChanged {
        project: project.id,
        cause: Cause::Replace,
        version,
        docs: vec![doc],
        ids: ChangedIds::These(changed),
    }));
    project.update_unsaved();
    Ok(true)
}

/// [`change_comment`], and writes it at once, unless its container is unsaved: then it is saved with it.
pub fn set_comment(cx: &TaskContext, block: u32, text: &str) -> Result<()> {
    match cx.edit(|project| change_comment(project, block, text))? {
        Some(container) => write_of(cx, container),
        None => Ok(()),
    }
}

/// Writes the comments of the container of a file, unless it is unsaved: then they are saved with it.
pub fn write_comments(cx: &TaskContext, file: u32) -> Result<()> {
    let container = cx.read(|project| {
        let file = project.parts.get::<EsdBank>()?.file(file);
        file.map(|file| file.container).ok_or_else(no_file)
    })?;
    write_of(cx, container)
}

fn write_of(cx: &TaskContext, container: DocId) -> Result<()> {
    let report = sb_edit::save(cx, |project| Ok(comments_file(project, container)?.into_iter().collect()))?;
    match report.failed.into_iter().next() {
        Some(failed) => Err(failed.error),
        None => Ok(()),
    }
}
