//! The bookmarks of objects in behavior files, which a project keeps in a file of its own (`HavokBehaviorBookmarks.cs`).

use sb_contract::{AppError, Part, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{json, Localization};

use super::file_index::same;
use super::{Behavior, Locators, ObjectLocator};
use crate::bank::file_name;
use crate::doc_model::Place;

/// A line for each: binder, file, class, name, ordinal and label, with tabs between them.
const FILE: &str = "/.smithbox/BehaviorBookmarks.txt";

/// To open its file, find the binder with [`find_behavior_binder`](super::find_behavior_binder).
#[derive(Debug, Clone, PartialEq, Eq)]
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

    /// Whether it is of the same object. The label doesn't count.
    pub fn is_same(&self, other: &Self) -> bool {
        same(&self.binder, &other.binder) && same(&self.file, &other.file) && self.object == other.object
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
        parts.map(|part| part.replace(['\t', '\r', '\n'], " ")).join("\t") + json::NEWLINE
    }
}

/// The bookmarks of a project, in the order that they were made. C# has a list of them for each view, and the one that changes
/// last overwrites those of the others.
#[derive(Debug, Default)]
pub struct Bookmarks(Vec<Bookmark>);

impl Part for Bookmarks {}

impl Bookmarks {
    pub fn list(&self) -> &[Bookmark] {
        &self.0
    }

    pub fn has(&self, bookmark: &Bookmark) -> bool {
        self.0.iter().any(|other| other.is_same(bookmark))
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
            bookmarks.0.extend(is_new.then_some(bookmark));
            is_new
        })
    }

    pub fn remove(cx: &TaskContext, bookmark: &Bookmark) -> Result<()> {
        Self::change(cx, |bookmarks| {
            let count = bookmarks.0.len();
            bookmarks.0.retain(|other| !other.is_same(bookmark));
            bookmarks.0.len() < count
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
        // Until the project has the list too, so that of two changes at once the same is last in both
        let reservation = files.reserve(std::slice::from_ref(&path));
        let bookmarks = reservation.run(|| -> Result<_> {
            let mut bookmarks =
                Self::read(&files, &path).map_err(|error| explain("HAVOK_Bookmarks_Load_Failed", error))?;
            if change(&mut bookmarks) {
                let text: String = bookmarks.0.iter().map(Bookmark::line).collect();
                let written = files.write(&path, text.as_bytes(), &WriteOptions::NO_COPIES);
                written.map_err(|error| explain("HAVOK_Bookmarks_Save_Failed", error))?;
            }
            Ok(bookmarks)
        })?;
        cx.uncancellable().edit(|project| {
            project.parts.insert(bookmarks);
            Ok(())
        })
    }

    /// Lines that are something else are left out, and so is the second of two that are the same.
    fn read(files: &ProjectFiles, path: &VfsPath) -> Result<Self> {
        let mut bookmarks = Self::default();
        let Some(data) = files.project().try_read(path)? else { return Ok(bookmarks) };
        for bookmark in json::decode(&data).split(['\r', '\n']).filter_map(Bookmark::parse) {
            if !bookmarks.has(&bookmark) {
                bookmarks.0.push(bookmark);
            }
        }
        Ok(bookmarks)
    }
}
