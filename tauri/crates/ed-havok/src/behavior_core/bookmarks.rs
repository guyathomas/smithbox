//! The bookmarks of objects in behavior files, which a project keeps in a file of its own (`HavokBehaviorBookmarks.cs`).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use sb_contract::{AppError, Part, Project, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{json, Localization};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::file_index::same;
use super::{Behavior, Locators, ObjectLocator};
use crate::bank::file_name;
use crate::doc_model::Place;

/// A line for each: binder, file, class, name, ordinal and label, with tabs between them.
const FILE: &str = "/.smithbox/BehaviorBookmarks.txt";

/// To open its file, find the binder with [`find_behavior_binder`](super::find_behavior_binder).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "BehaviorBookmark")]
pub struct Bookmark {
    /// `c0000`.
    pub binder: String,
    /// The name of the file as it is in the binder.
    pub file: String,
    pub object: ObjectLocator,
    /// What the outline called the object.
    pub label: String,
}

impl Bookmark {
    /// `None` when the file has no such object.
    pub fn new(behavior: &Behavior, binder: &str, file: &str, object: &Place) -> Option<Self> {
        Some(Self {
            binder: binder.to_owned(),
            file: file.to_owned(),
            object: Locators::new(*behavior).get(object)?,
            label: behavior.outline_label(object),
        })
    }

    /// `c0000/c0000.hkx`.
    pub fn file_label(&self) -> String {
        format!("{}/{}", self.binder, file_name(&self.file))
    }

    /// Whether it is of the same object. The label doesn't count, nor does what the file with the bookmarks can't keep of a
    /// name.
    pub fn is_same(&self, other: &Self) -> bool {
        let (own, others) = (&self.object, &other.object);
        same(&self.binder, &other.binder)
            && same(&self.file, &other.file)
            && (&own.class, own.ordinal) == (&others.class, others.ordinal)
            && in_line(&own.name) == in_line(&others.name)
    }

    fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split('\t');
        let mut next = || parts.next().map(str::to_owned);
        let (binder, file, class, name) = (next()?, next()?, next()?, next()?);
        let ordinal = next()?.trim().parse().ok()?;
        Some(Self { binder, file, object: ObjectLocator { class, name, ordinal }, label: next()? })
    }

    fn line(&self) -> String {
        let ObjectLocator { class, name, ordinal } = &self.object;
        let parts = [&self.binder, &self.file, class, name, &ordinal.to_string(), &self.label];
        parts.map(|part| in_line(part)).join("\t") + json::NEWLINE
    }
}

/// A part of a line in the file.
fn in_line(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
}

/// The bookmarks of a project, in the order that they were made. C# has a list of them for each view, and the one that changes
/// last overwrites those of the others.
#[derive(Debug, Default)]
pub struct Bookmarks {
    list: Vec<Bookmark>,
    /// Higher for a list that was read from the file later.
    number: u64,
}

impl Part for Bookmarks {}

impl Bookmarks {
    pub fn list(&self) -> &[Bookmark] {
        &self.list
    }

    pub fn has(&self, bookmark: &Bookmark) -> bool {
        self.list.iter().any(|other| other.is_same(bookmark))
    }

    /// Reads the file of the project again.
    pub fn load(cx: &TaskContext) -> Result<()> {
        Self::change(cx, |_| false)
    }

    /// Removes a bookmark that the project [has](Self::has), or adds it.
    pub fn toggle(cx: &TaskContext, bookmark: Bookmark) -> Result<()> {
        if cx.read(|project| Ok(project.parts.get::<Self>().is_ok_and(|bookmarks| bookmarks.has(&bookmark))))? {
            return Self::remove(cx, &bookmark);
        }
        Self::change(cx, |bookmarks| {
            let is_new = !bookmarks.has(&bookmark);
            bookmarks.list.extend(is_new.then_some(bookmark));
            is_new
        })
    }

    pub fn remove(cx: &TaskContext, bookmark: &Bookmark) -> Result<()> {
        Self::change(cx, |bookmarks| {
            let count = bookmarks.list.len();
            bookmarks.list.retain(|other| !other.is_same(bookmark));
            bookmarks.list.len() < count
        })
    }

    /// Changes the list in the file, which another program may have changed since it was read. `change` tells whether it did
    /// something. A file that can't be read isn't written: C# loses the bookmarks in it then.
    fn change(cx: &TaskContext, change: impl FnOnce(&mut Self) -> bool) -> Result<()> {
        let files = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.files.clone()))?;
        let path = VfsPath::new(FILE)?;
        let explain = |key: &str, error: AppError| {
            let file = files.root().join(path.relative()).display().to_string();
            let text = cx.shared().get::<Localization>().format(key, &[&file]);
            AppError { message: format!("{text} {}", error.message), ..error }
        };
        let bookmarks = files.reserve(std::slice::from_ref(&path)).run(|| -> Result<_> {
            let mut bookmarks =
                Self::read(&files, &path).map_err(|error| explain("HAVOK_Bookmarks_Load_Failed", error))?;
            if change(&mut bookmarks) {
                let text: String = bookmarks.list.iter().map(Bookmark::line).collect();
                let written = files.write(&path, text.as_bytes(), &WriteOptions::NO_COPIES);
                written.map_err(|error| explain("HAVOK_Bookmarks_Save_Failed", error))?;
            }
            Ok(bookmarks)
        })?;
        cx.uncancellable().edit(|project| {
            bookmarks.keep(project);
            Ok(())
        })
    }

    /// Unless another change wrote the file later but was here first. Its list has this change too.
    fn keep(self, project: &mut Project) {
        if project.parts.get_or_default::<Self>().number < self.number {
            project.parts.insert(self);
        }
    }

    /// Lines that are something else are left out, and so is the second of two that are the same.
    fn read(files: &ProjectFiles, path: &VfsPath) -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut bookmarks = Self { list: Vec::new(), number: NEXT.fetch_add(1, Relaxed) };
        let Some(data) = files.project().try_read(path)? else { return Ok(bookmarks) };
        for bookmark in json::decode(&data).split(['\r', '\n']).filter_map(Bookmark::parse) {
            if !bookmarks.has(&bookmark) {
                bookmarks.list.push(bookmark);
            }
        }
        Ok(bookmarks)
    }
}

#[cfg(test)]
mod tests {
    use sb_contract::{Host, Registry, Shared};

    use super::*;

    #[test]
    fn an_older_list_replaces_no_newer_one() {
        let kept = |project: &mut Project| {
            for number in [2, 1] {
                Bookmarks { list: Vec::new(), number }.keep(project);
            }
            assert_eq!(project.parts.get::<Bookmarks>()?.number, 2);
            Ok(())
        };
        Host::new(Shared::default(), Registry::default()).add_project(kept).unwrap();
    }
}
