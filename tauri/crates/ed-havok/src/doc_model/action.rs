use std::ops::Range;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_havok::ObjectId;

use super::change::Edits;
use super::doc::{HavokDoc, HavokDocs};
use super::steps::Steps;

/// Edits of one or more Havok files as one step (`HavokChangeField.cs`, `HavokAddListEntry.cs`, `HavokRemoveListEntry.cs`,
/// `HavokCompoundAction.cs`).
///
/// An undo leaves the objects that were added in the document, where nothing leads to them, so that redo and the steps after
/// it find the same ones.
///
/// Each view of an editor has its own history, so another view can have changed the same lists before a step is undone. The
/// step still changes the same records then, as in C#. It also adds and removes the same elements of a list, where C# only
/// remembers their index and takes the wrong one or fails. A redo right after the undo leads back to what was there before the
/// undo. In C# it sets the step's own values, also where another view had set others since.
pub struct HavokAction {
    description: Description,
    files: Vec<File>,
    reveal: Option<Selection>,
}

struct Selection {
    editor: &'static str,
    view: u32,
    objects: Vec<(DocId, ObjectId)>,
}

struct File {
    doc: DocId,
    /// Empty once they were done for the first time.
    edits: Edits,
    is_value: bool,
    /// The project's ids of the new objects, once they are added.
    added: Option<Range<u32>>,
    steps: Steps,
    states: States,
}

/// The document's state before a step was done or undone the last time, and after that.
#[derive(Debug, Clone, Copy)]
pub(super) struct States {
    pub before: u64,
    pub after: u64,
}

impl States {
    /// Before the first time. No document has this state.
    const NONE: Self = Self { before: u64::MAX, after: u64::MAX };
}

impl File {
    fn run(&mut self, docs: &mut HavokDocs, is_first: bool) -> Result<()> {
        let doc = docs.get_mut(self.doc)?;
        let is_exact = doc.state() == self.states.after;
        match is_first {
            true => self.steps = Steps::first(&self.edits.changes, &mut doc.target(&mut self.edits.new))?,
            false => self.steps.run(&mut doc.target(&mut self.edits.new), is_exact)?,
        }
        Ok(())
    }

    /// Takes back what `run` did.
    fn run_back(&mut self, docs: &mut HavokDocs, is_first: bool) -> Result<()> {
        let mut target = docs.get_mut(self.doc)?.target(&mut self.edits.new);
        self.steps.run(&mut target, true)?;
        if is_first {
            target.parts.forget_from(target.graph.len());
        }
        Ok(())
    }
}

impl HavokAction {
    /// The edits must have been made for the document as it is when this is done.
    pub fn new(description: Description, doc: DocId, edits: Edits) -> Self {
        Self { description, files: Vec::new(), reveal: None }.and(doc, edits)
    }

    /// Edits another file in the same step. The files are changed in this order. Not the same file twice: use [`Edits::join`].
    #[must_use]
    pub fn and(mut self, doc: DocId, edits: Edits) -> Self {
        let is_value = edits.is_value();
        self.files.push(File { doc, edits, is_value, added: None, steps: Steps::default(), states: States::NONE });
        self
    }

    /// Selects objects of the documents afterwards, also new ones.
    #[must_use]
    pub fn reveal(self, editor: &'static str, view: u32, objects: Vec<(DocId, ObjectId)>) -> Self {
        Self { reveal: Some(Selection { editor, view, objects }), ..self }
    }

    /// Makes [`HavokDoc::structure`] go up even when only one value changes. For steps that C# makes with
    /// `HavokCompoundAction.cs`, which always counts as a change of the structure.
    #[must_use]
    pub fn structural(mut self) -> Self {
        self.files.iter_mut().for_each(|file| file.is_value = false);
        self
    }

    /// Whether it changes nothing, so that there should be no step for it. Ask it before it is done.
    pub fn is_empty(&self) -> bool {
        self.files.iter().all(|file| file.edits.is_empty())
    }

    /// Checks that each file is as it was when its edit was made, and gives the new objects the ids that they will have.
    fn prepare(&mut self, docs: &HavokDocs) -> Result<()> {
        for index in 0..self.files.len() {
            let (others, file) = self.files.split_at_mut(index);
            let file = &mut file[0];
            if others.iter().any(|other| other.doc == file.doc) {
                return Err(AppError::internal("One step has two edits of the same file"));
            }
            let doc = docs.get(file.doc)?;
            let first = file.edits.first;
            file.edits.prepare(doc.graph(), doc.state())?;
            let added = file.edits.first - first;
            for (doc, object) in self.reveal.iter_mut().flat_map(|reveal| &mut reveal.objects) {
                if *doc == file.doc && object.0 >= first {
                    object.0 += added;
                }
            }
        }
        Ok(())
    }

    fn changes(&self, docs: &HavokDocs, is_undo: bool) -> Result<Changes> {
        let mut uids = Vec::new();
        for file in &self.files {
            let doc = docs.get(file.doc)?;
            uids.extend(file.steps.objects(doc.graph(), &doc.parts).map(|object| doc.uid(object)));
            uids.extend(file.added.iter().flat_map(Clone::clone));
        }
        uids.sort_unstable();
        uids.dedup();
        let reveal = self.reveal.as_ref().filter(|_| !is_undo).map(|Selection { editor, view, objects }| {
            let uid = |(doc, object): &(DocId, ObjectId)| {
                docs.get(*doc).ok().filter(|doc| (object.0 as usize) < doc.graph().len()).map(|doc| doc.uid(*object))
            };
            Reveal { editor, view: *view, objects: objects.iter().filter_map(uid).collect() }
        });
        let docs = self.files.iter().map(|file| file.doc).collect();
        Ok(Changes { docs, ids: ChangedIds::These(uids), reveal })
    }
}

/// Does or undoes a step in each file. When one fails, those before it are put back.
fn run_all<'a>(
    docs: &mut HavokDocs,
    files: impl DoubleEndedIterator<Item = &'a mut File>,
    is_first: bool,
) -> Result<()> {
    let mut done: Vec<&mut File> = Vec::new();
    for file in files {
        if let Err(error) = file.run(docs, is_first) {
            done.into_iter().rev().try_for_each(|file| file.run_back(docs, is_first))?;
            return Err(error);
        }
        done.push(file);
    }
    Ok(())
}

impl Action for HavokAction {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let is_first = self.files.iter().any(|file| file.added.is_none());
        if is_first {
            self.prepare(project.parts.get::<HavokDocs>()?)?;
        }
        let new = self.files.iter().map(|file| file.edits.new.len() as u32);
        let uids: Vec<_> = new.map(|count| project.ids(count)).collect();
        let docs = project.parts.get_mut::<HavokDocs>()?;
        run_all(docs, self.files.iter_mut(), is_first)?;
        for (file, uids) in self.files.iter_mut().zip(uids) {
            if is_first {
                let edits = std::mem::take(&mut file.edits);
                docs.add_objects(file.doc, uids.clone(), edits.new)?;
                file.added = Some(uids);
            }
            docs.get_mut(file.doc)?.changed(file.is_value, &mut file.states);
        }
        self.changes(docs, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let docs = project.parts.get_mut::<HavokDocs>()?;
        run_all(docs, self.files.iter_mut().rev(), false)?;
        for file in &mut self.files {
            docs.get_mut(file.doc).map(|doc: &mut HavokDoc| doc.changed(file.is_value, &mut file.states))?;
        }
        self.changes(docs, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
