use sb_contract::{Action, ChangedIds, Changes, Description, DocId, Project, Result};

use super::doc::{GparamDoc, Objects};
use super::edits::gone;
use super::extras::ListChanges;
use super::files::GparamFiles;
use super::value::Value;

/// Which list an object is in: the groups of a [`State`](super::doc::State) of the file, the fields of a group, or the rows of
/// a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    File(u32),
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
        state: u32,
        unk0d: bool,
        unk40: f32,
        unk50: f32,
    },
    /// Only for a [`Merge`].
    Lists {
        state: u32,
    },
    /// Replaces everything.
    Show {
        old: u32,
        new: u32,
    },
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
            Some(Place::File(_)) | None => None,
        };
        let changed = match self {
            Self::Insert { object, .. } | Self::Remove { object, .. } => [Some(*object), None],
            Self::Replace { old, new, .. } => [Some(*old), Some(*new)],
            Self::Id { row: id, .. } | Self::TimeOfDay { row: id, .. } | Self::Value { row: id, .. } => {
                [Some(*id), None]
            }
            Self::GroupTexts { group: id, .. } | Self::FieldTexts { field: id, .. } => [Some(*id), None],
            Self::Header { .. } | Self::Lists { .. } | Self::Show { .. } => [None; 2],
        };
        changed.into_iter().chain([owner]).flatten()
    }

    /// The state that it needs. An import needs nothing of what it replaces.
    fn state(&self) -> Option<u32> {
        match (self, self.place()) {
            (Self::Header { state, .. } | Self::Lists { state } | Self::Show { new: state, .. }, _) => Some(*state),
            (_, Some(Place::File(state))) => Some(state),
            _ => None,
        }
    }
}

/// The first and the last edit of a merge, with the edits that change something between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Merge {
    Begin,
    End,
}

/// What an edit does to one file.
#[derive(Debug, Default)]
pub(super) struct FileEdit {
    pub steps: Vec<Step>,
    /// Whether rows, or their IDs, come or go, so that the lists of IDs have to follow.
    pub are_ids_changed: bool,
    /// What the steps put in, until the document has it.
    pub objects: Objects,
    pub merge: Option<Merge>,
    done: Option<Done>,
    was_done_before: bool,
}

/// What an undo needs.
#[derive(Debug)]
struct Done {
    /// In the order they have to be made.
    undo: Vec<Step>,
    /// With the state that they are of.
    lists: Option<(u32, ListChanges)>,
    /// [`GparamDoc::content`] before and after.
    before: u64,
    after: u64,
    /// Whether the undo gives what was there before, as long as nothing else changes.
    is_exact: bool,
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

    /// Whether the document has all that the steps name. It hasn't after it was read again, or while the undone edit of another
    /// view has it, or the field, group or file that it is in.
    fn is_known(&self, doc: &GparamDoc) -> bool {
        let is_known = |id| doc.has_object(&self.objects, id);
        self.steps.iter().all(|step| step.objects().chain(step.state()).all(is_known))
    }

    fn apply(&mut self, doc: &mut GparamDoc) {
        doc.add_objects(&mut self.objects);
        let before = doc.content();
        let is_exact = !self.steps.iter().any(|step| doc.is_there(step));
        let state = self.steps.iter().find_map(|step| doc.state_of_step(step)).filter(|_| self.are_ids_changed);
        if self.merge == Some(Merge::Begin) {
            // Anew for each redo, as another view may have changed the file since
            state.into_iter().for_each(|state| doc.begin_merge(state));
            return;
        }
        let lists = state.map(|state| {
            let begun = self.merge.and_then(|_| doc.end_merge(state));
            (state, begun.unwrap_or_else(|| doc.before_change(state, &self.steps)))
        });
        let mut undo: Vec<_> = self.steps.iter().filter_map(|step| doc.apply(step)).collect();
        undo.reverse();
        self.done = (!undo.is_empty()).then(|| Done {
            lists: lists.map(|(state, before)| (state, doc.make_lists(state, &before, &undo))),
            undo,
            before,
            after: doc.next_content(),
            is_exact,
            is_first_time: !self.was_done_before,
        });
        self.was_done_before = true;
    }

    fn undo(&mut self, doc: &mut GparamDoc) {
        let Some(done) = self.done.take() else { return };
        done.undo.iter().for_each(|step| drop(doc.apply(step)));
        if done.is_exact && doc.content() == done.after {
            if let Some((state, lists)) = done.lists {
                doc.restore_lists(state, lists);
            }
            doc.set_content(done.before);
            // Otherwise each preview would leave its objects behind. After a redo, the undo or redo of another view may have
            // put something into them
            if done.is_first_time {
                doc.remove_objects(&mut self.objects);
            }
        } else {
            // Another view changed the file since. C# puts all lists back as they were, also those of that view's changes
            if let Some((_, lists)) = done.lists {
                doc.take_back_lists(lists);
            }
            doc.next_content();
        }
    }
}

/// Any edit of open GPARAM files, as one step of a history. The functions of this module make them, one or more for each
/// action in `Actions/*.cs`; run it with `Edit::execute`, or with `Edit::live` while a value is dragged. Several in an
/// `Edit::group` are one step, and each of them is made from what those before it left.
///
/// `GparamMergeAction.cs` isn't here, as it needs the comparison of `script-gparam-merge`. It can be such a group, from
/// [`begin_merge`](Self::begin_merge) to [`end_merge`](Self::end_merge).
///
/// When two views edit the same file, each has a history of its own, and an undo leaves alone what the other view did to
/// other rows, fields and groups. When both changed the same one, it puts back what it found, as in C#: after an ID was set in
/// one view and then in the other, an undo in the first one gives the ID from before both. What the other view deleted or
/// replaced isn't there to take back, and comes back with the undo of that; a redo and an undo take it out then.
///
/// The selection stays as it is, as in C#; what an edit removed can't be found by its id any more.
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

    fn run(&mut self, project: &mut Project, run: impl Fn(&mut FileEdit, &mut GparamDoc)) -> Result<Changes> {
        let files = project.parts.get_mut::<GparamFiles>()?;
        // Before anything is changed. After an error the step stays where it is in the history
        if !self.files.iter().all(|(doc, edit)| files.doc(*doc).is_some_and(|doc| edit.is_known(doc))) {
            return Err(gone(project));
        }
        let mut ids = Vec::new();
        let mut is_all = false;
        for (id, edit) in &mut self.files {
            files.add_blocks(*id, edit.objects.blocks());
            if let Some(doc) = files.doc_mut(*id) {
                run(edit, doc);
            }
            is_all |= edit.steps.iter().any(|step| matches!(step, Step::Show { .. }));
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
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.run(project, FileEdit::apply)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.run(project, FileEdit::undo)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
