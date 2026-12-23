use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_scripts::gparam::UnkParamExtra;

use super::doc::{GparamDoc, Objects, State};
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
    State(Box<State>),
}

impl Step {
    /// What it changes, with the field or group whose list changes.
    fn objects(&self) -> impl Iterator<Item = u32> {
        let owner = |place: &Place| match place {
            Place::File => None,
            Place::Group(id) | Place::Field(id) => Some(*id),
        };
        let ids = match self {
            Self::Insert { place, object, .. } | Self::Remove { place, object } => [Some(*object), owner(place), None],
            Self::Replace { place, old, new } => [Some(*old), Some(*new), owner(place)],
            Self::Id { row, .. } | Self::TimeOfDay { row, .. } | Self::Value { row, .. } => [Some(*row), None, None],
            Self::State(_) => [None; 3],
        };
        ids.into_iter().flatten()
    }
}

/// What an edit does to one file.
#[derive(Debug, Default)]
pub(super) struct FileEdit {
    pub steps: Vec<Step>,
    /// Whether rows, or their IDs, come or go, so that the lists of IDs have to follow.
    pub are_ids_changed: bool,
    /// What the steps put in. The document has it from the first time on.
    pub objects: Objects,
    /// In the order they have to be made.
    undo: Vec<Step>,
    /// The lists of IDs before and after.
    extras: Option<(Vec<UnkParamExtra>, Vec<UnkParamExtra>)>,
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

    fn apply(&mut self, doc: &mut GparamDoc) {
        doc.add_objects(&mut self.objects);
        let old_extras = doc.extras().to_vec();
        self.undo = run(doc, &self.steps, self.are_ids_changed);
        self.extras = self.are_ids_changed.then(|| (old_extras, doc.extras().to_vec()));
    }

    fn undo(&mut self, doc: &mut GparamDoc) {
        let steps = std::mem::take(&mut self.undo);
        match self.extras.take() {
            Some((before, after)) if doc.extras() == after => {
                run(doc, &steps, false);
                doc.set_extras(before);
            }
            // Another view changed the file since. C# puts the old lists back all the same, and then they lack the IDs that
            // the other view added
            extras => drop(run(doc, &steps, extras.is_some())),
        }
    }
}

/// Makes the steps and gives those that take them back.
fn run(doc: &mut GparamDoc, steps: &[Step], are_ids_changed: bool) -> Vec<Step> {
    let before = are_ids_changed.then(|| doc.before_change());
    let mut undo: Vec<_> = steps.iter().filter_map(|step| doc.apply(step)).collect();
    if let Some(before) = before {
        let replaced = steps.iter().filter_map(|step| match step {
            Step::Replace { place: Place::File, old, new } => Some((*old, *new)),
            _ => None,
        });
        doc.rebuild_extras(&before, &replaced.collect::<Vec<_>>());
    }
    undo.reverse();
    undo
}

/// Any edit of open GPARAM files, as one step of a history. The functions of this module make them, one for each action in
/// `Actions/*.cs`; run it with `Edit::execute`, or with `Edit::live` while a value is dragged.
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

    fn run(&mut self, project: &mut Project, run: impl Fn(&mut FileEdit, &mut GparamDoc)) -> Result<Changes> {
        let files = project.parts.get_mut::<GparamFiles>()?;
        // Before anything is changed
        if self.files.iter().any(|(doc, _)| files.doc(*doc).is_none()) {
            return Err(AppError::not_found("The file isn't open any more"));
        }
        let mut ids = Vec::new();
        let mut is_all = false;
        for (id, edit) in &mut self.files {
            files.add_blocks(*id, &edit.objects.blocks);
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
