use std::ops::Range;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_havok::ObjectId;

use super::change::{run, Change, Edits};
use super::doc::{HavokDoc, HavokDocs};

/// Edits of one or more Havok files as one step (`HavokChangeField.cs`, `HavokAddListEntry.cs`, `HavokRemoveListEntry.cs`,
/// `HavokCompoundAction.cs`).
///
/// An undo leaves the objects that were added in the document, where nothing leads to them, so that redo and the steps after
/// it find the same ones.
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
    edits: Edits,
    is_value: bool,
    /// The project's ids of the new objects, once they are added.
    added: Option<Range<u32>>,
    /// The changes that undo it, while it is done.
    back: Vec<Change>,
}

impl HavokAction {
    /// The edits must have been made for the document as it is now.
    pub fn new(description: Description, doc: DocId, edits: Edits) -> Self {
        Self { description, files: Vec::new(), reveal: None }.and(doc, edits)
    }

    /// Edits another file in the same step. The files are changed in this order. Not the same file twice: use [`Edits::join`].
    #[must_use]
    pub fn and(mut self, doc: DocId, edits: Edits) -> Self {
        let is_value = edits.is_value();
        self.files.push(File { doc, edits, is_value, added: None, back: Vec::new() });
        self
    }

    /// Selects objects of the documents afterwards, also new ones.
    #[must_use]
    pub fn reveal(self, editor: &'static str, view: u32, objects: Vec<(DocId, ObjectId)>) -> Self {
        Self { reveal: Some(Selection { editor, view, objects }), ..self }
    }

    /// Whether it changes nothing, so that there should be no step for it.
    pub fn is_empty(&self) -> bool {
        self.files.iter().all(|file| file.edits.is_empty())
    }

    fn changes(&self, docs: &HavokDocs, is_undo: bool) -> Result<Changes> {
        let mut uids = Vec::new();
        for file in &self.files {
            let doc = docs.get(file.doc)?;
            uids.extend(file.edits.changes.iter().map(|change| doc.uid(change.object())));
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

/// Runs a step on each file. When one fails, those before it are put back.
fn run_all<'a>(
    docs: &mut HavokDocs,
    files: impl Iterator<Item = (&'a File, &'a [Change])> + Clone,
) -> Result<Vec<Vec<Change>>> {
    let mut done: Vec<Vec<Change>> = Vec::new();
    for (file, changes) in files.clone() {
        let new = if file.added.is_some() { &[] } else { &*file.edits.new };
        let result = docs.get_mut(file.doc).and_then(|doc| run(doc.graph_mut(), new, changes));
        match result {
            Ok(back) => done.push(back),
            Err(error) => {
                for ((file, _), back) in files.zip(&done).collect::<Vec<_>>().into_iter().rev() {
                    run(docs.get_mut(file.doc)?.graph_mut(), &file.edits.new, back)?;
                }
                return Err(error);
            }
        }
    }
    Ok(done)
}

impl Action for HavokAction {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let docs = project.parts.get::<HavokDocs>()?;
        for (index, file) in self.files.iter().enumerate() {
            if self.files[..index].iter().any(|other| other.doc == file.doc) {
                return Err(AppError::internal("One step has two edits of the same file"));
            }
            let doc = docs.get(file.doc)?;
            if file.added.is_none() {
                file.edits.check(doc.graph())?;
            }
        }
        let uids: Vec<_> = self.files.iter().map(|file| project.ids(file.edits.new.len() as u32)).collect();
        let docs = project.parts.get_mut::<HavokDocs>()?;
        let back = run_all(docs, self.files.iter().map(|file| (file, &*file.edits.changes)))?;
        for ((file, back), uids) in self.files.iter_mut().zip(back).zip(uids) {
            file.back = back;
            if file.added.is_none() {
                docs.add_objects(file.doc, uids.clone(), std::mem::take(&mut file.edits.new))?;
                file.added = Some(uids);
            }
            docs.get_mut(file.doc).map(|doc: &mut HavokDoc| doc.changed(file.is_value))?;
        }
        self.changes(docs, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let docs = project.parts.get_mut::<HavokDocs>()?;
        run_all(docs, self.files.iter().rev().map(|file| (file, &*file.back)))?;
        for file in &mut self.files {
            file.back = Vec::new();
            docs.get_mut(file.doc)?.changed(file.is_value);
        }
        self.changes(docs, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
