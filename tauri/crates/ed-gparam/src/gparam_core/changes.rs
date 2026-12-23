use sb_contract::{Action, ChangedIds, Changes, Description, DocId, Project, Result};

use super::doc::{GparamDoc, Objects, State};
use super::edits::gone;
use super::extras::ListChanges;
use super::files::GparamFiles;
use super::value::Value;

/// Which list an object is in: the groups of the file, the fields of a group, or the rows of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    File,
    Group(u32),
    Field(u32),
}

/// One small change of a file. [`GparamDoc::apply`] gives the one that takes it back.
#[derive(Debug, Clone)]
pub(super) enum Step {
    /// Before the object that has this index, or at the end.
    Insert {
        place: Place,
        index: usize,
        object: u32,
    },
    Remove {
        place: Place,
        object: u32,
    },
    Replace {
        place: Place,
        old: u32,
        new: u32,
    },
    Id {
        row: u32,
        id: i32,
    },
    TimeOfDay {
        row: u32,
        time: f32,
    },
    Value {
        row: u32,
        value: Value,
    },
    GroupTexts {
        group: u32,
        name: String,
        comments: Vec<String>,
    },
    FieldTexts {
        field: u32,
        name: String,
        unk: i16,
    },
    /// The numbers of the file itself.
    Header {
        unk0d: bool,
        unk40: f32,
        unk50: f32,
    },
    State(Box<State>),
}

impl Step {
    /// The list that it changes.
    pub fn place(&self) -> Option<Place> {
        match self {
            Self::Insert { place, .. } | Self::Remove { place, .. } | Self::Replace { place, .. } => Some(*place),
            _ => None,
        }
    }

    /// What it puts into the file.
    fn added(&self) -> Option<u32> {
        match self {
            Self::Insert { object, .. } => Some(*object),
            Self::Replace { new, .. } => Some(*new),
            _ => None,
        }
    }

    /// What it changes, with the field or group whose list changes.
    fn objects(&self) -> impl Iterator<Item = u32> {
        let owner = match self.place() {
            Some(Place::Group(id) | Place::Field(id)) => Some(id),
            Some(Place::File) | None => None,
        };
        let changed = match self {
            Self::Insert { object, .. } | Self::Remove { object, .. } => [Some(*object), None],
            Self::Replace { old, new, .. } => [Some(*old), Some(*new)],
            Self::Id { row: id, .. } | Self::TimeOfDay { row: id, .. } | Self::Value { row: id, .. } => {
                [Some(*id), None]
            }
            Self::GroupTexts { group: id, .. } | Self::FieldTexts { field: id, .. } => [Some(*id), None],
            Self::Header { .. } | Self::State(_) => [None; 2],
        };
        changed.into_iter().chain([owner]).flatten()
    }
}

/// What an edit does to one file.
#[derive(Debug, Default)]
pub(super) struct FileEdit {
    pub steps: Vec<Step>,
    /// Whether rows, or their IDs, come or go, so that the lists of IDs have to follow.
    pub are_ids_changed: bool,
    /// What the steps put in, until the document has it.
    pub objects: Objects,
    done: Option<Done>,
    was_done_before: bool,
}

/// What an undo needs.
#[derive(Debug)]
struct Done {
    /// In the order they have to be made.
    undo: Vec<Step>,
    lists: ListChanges,
    /// [`GparamDoc::content`] before and after.
    before: u64,
    after: u64,
    is_first_time: bool,
}

impl FileEdit {
    /// `objects` are what the steps put in.
    pub fn new(steps: Vec<Step>, objects: Objects) -> Self {
        Self { steps, objects, ..Self::default() }
    }

    /// For steps after which rows, or their IDs, have come or gone.
    pub fn of_ids(steps: Vec<Step>, objects: Objects) -> Self {
        Self { are_ids_changed: true, ..Self::new(steps, objects) }
    }

    /// Whether there was something to do.
    fn apply(&mut self, doc: &mut GparamDoc) -> bool {
        doc.add_objects(&mut self.objects);
        let before = doc.content();
        let lists_before = self.are_ids_changed.then(|| doc.before_change(&self.steps));
        let mut undo: Vec<_> = self.steps.iter().filter_map(|step| doc.apply(step)).collect();
        undo.reverse();
        self.done = (!undo.is_empty()).then(|| Done {
            lists: lists_before.map_or_else(ListChanges::default, |lists| doc.rebuild_lists(&lists, &undo)),
            undo,
            before,
            after: doc.next_content(),
            is_first_time: !self.was_done_before,
        });
        self.was_done_before = true;
        self.done.is_some()
    }

    fn undo(&mut self, doc: &mut GparamDoc) {
        let Some(done) = self.done.take() else { return };
        let is_unchanged = doc.content() == done.after;
        let rows = (!is_unchanged).then(|| doc.row_ids(&done.lists));
        done.undo.iter().for_each(|step| drop(doc.apply(step)));
        match rows {
            None => {
                doc.restore_lists(done.lists);
                doc.set_content(done.before);
                // Nothing knew them before, so that nothing does now. Otherwise each preview would leave its objects behind.
                // After a redo, the undo or redo of another view may have put something into them
                if done.is_first_time {
                    doc.remove_objects(&mut self.objects);
                }
            }
            // Another view changed the file since. C# puts all lists back as they were, also those of that view's changes
            Some(rows) => {
                doc.take_back_lists(&done.lists, &rows);
                doc.next_content();
            }
        }
    }
}

/// Any edit of open GPARAM files, as one step of a history. The functions of this module make them, one or more for each
/// action in `Actions/*.cs`; run it with `Edit::execute`, or with `Edit::live` while a value is dragged. Several in an
/// `Edit::group` are one step, and each of them is made from what those before it left.
///
/// `GparamMergeAction.cs` is such a group. It isn't here, as it needs the comparison of `script-gparam-merge`.
///
/// An undo only takes back what the edit did: when two views edit the same file, each has a history of its own. The selection
/// stays as it is, as in C#; what an edit removed can't be found by its id any more.
#[derive(Debug)]
pub struct GparamEdit {
    files: Vec<(DocId, FileEdit)>,
    description: Description,
}

impl GparamEdit {
    /// `None` when there is nothing to do.
    pub(super) fn new(files: Vec<(DocId, FileEdit)>, description: Description) -> Option<Self> {
        let files: Vec<_> = files.into_iter().filter(|(_, file)| !file.steps.is_empty()).collect();
        (!files.is_empty()).then_some(Self { files, description })
    }

    /// Another text for the history list, such as the script of a mass edit.
    #[must_use]
    pub fn described(self, description: Description) -> Self {
        Self { description, ..self }
    }

    /// The ids of the groups, fields or rows that it puts in, in their order. None for a whole file.
    pub fn added(&self) -> impl Iterator<Item = u32> + use<'_> {
        self.files.iter().flat_map(|(_, edit)| &edit.steps).filter_map(Step::added)
    }

    fn run(&mut self, project: &mut Project, mut run: impl FnMut(&mut FileEdit, &mut GparamDoc)) -> Result<Changes> {
        let files = project.parts.get_mut::<GparamFiles>()?;
        // Before anything is changed
        if self.files.iter().any(|(doc, _)| files.doc(*doc).is_none()) {
            return Err(gone(project));
        }
        let mut ids = Vec::new();
        let mut is_all = false;
        for (id, edit) in &mut self.files {
            files.add_blocks(*id, edit.objects.blocks());
            if let Some(doc) = files.doc_mut(*id) {
                run(edit, doc);
            }
            is_all |= edit.steps.iter().any(|step| matches!(step, Step::State(_)));
            ids.extend(edit.steps.iter().flat_map(Step::objects));
        }
        ids.sort_unstable();
        ids.dedup();
        Ok(Changes {
            docs: self.files.iter().map(|(doc, _)| *doc).collect(),
            ids: if is_all { ChangedIds::All } else { ChangedIds::These(ids) },
            reveal: None,
        })
    }
}

impl Action for GparamEdit {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let mut is_done = true;
        let changes = self.run(project, |edit, doc| is_done &= edit.apply(doc))?;
        // It was made before the file was read again. A redo may find that another view removed what it is for
        if !is_done && !redo {
            self.undo(project)?;
            return Err(gone(project));
        }
        Ok(changes)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.run(project, FileEdit::undo)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
