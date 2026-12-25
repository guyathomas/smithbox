use parking_lot::Mutex;
use sb_contract::{DocId, Project};

use crate::doc_model::{HavokDoc, HavokDocs, Place};

/// Ids for records that are stored in another object, such as a transition in a list. One keeps its id when others are added or
/// removed before it, and has it again when its removal is undone.
#[derive(Debug, Default)]
pub(crate) struct PartIds(Mutex<Vec<Part>>);

#[derive(Debug)]
struct Part {
    id: u32,
    doc: DocId,
    place: Place,
    /// When it was there.
    moment: usize,
}

impl PartIds {
    /// The id of an object of a document, or of a record in one.
    pub fn id(&self, project: &Project, doc: &HavokDoc, place: &Place) -> u32 {
        if let Some(object) = place.as_object() {
            return doc.uid(object);
        }
        let mut parts = self.0.lock();
        let is_it = |part: &&Part| part.doc == doc.id && doc.follow(&part.place, part.moment) == *place;
        if let Some(part) = parts.iter().find(is_it) {
            return part.id;
        }
        let id = project.new_id();
        parts.push(Part { id, doc: doc.id, place: place.clone(), moment: doc.moment() });
        id
    }

    /// Where the record with an id is now. It isn't in the document while it is removed.
    pub fn find<'a>(&self, docs: &'a HavokDocs, id: u32) -> Option<(&'a HavokDoc, Place)> {
        let parts = self.0.lock();
        let part = parts.iter().find(|part| part.id == id)?;
        let doc = docs.get(part.doc).ok()?;
        Some((doc, doc.follow(&part.place, part.moment)))
    }

    /// Forgets those of documents that were closed.
    pub fn forget_closed(&self, docs: &HavokDocs) {
        self.0.lock().retain(|part| docs.get(part.doc).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use sb_contract::{Description, HistoryId, ProjectId, Shared};
    use sb_edit::{DocKey, Edit, UnsavedRule};
    use sb_havok::{profile, HavokDocument, Record};

    use super::*;
    use crate::doc_model::HavokAction;

    const HISTORY: HistoryId = HistoryId { editor: "behavior", view: 0 };

    #[test]
    fn a_record_keeps_its_id() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/doc_model/er.hkx");
        let mut document = HavokDocument::read(&std::fs::read(path).unwrap(), &profile::ER, None).unwrap();
        let mut array = document.objects.new_record("hkbStateMachine::TransitionInfoArray").unwrap();
        let transition = |event: i32| {
            let mut transition = document.objects.new_record("hkbStateMachine::TransitionInfo").unwrap();
            transition.set("eventId", event).unwrap();
            transition
        };
        array.set("transitions", (0..3).map(transition).collect::<Vec<Record>>()).unwrap();
        let object = document.objects.add(array);
        let list = Place::from(object).field(&document, "transitions").unwrap();

        let mut project = Project::new(ProjectId(1), Shared::default());
        let key = DocKey::new("behavior", "file");
        let doc = HavokDocs::open(&mut project, key, UnsavedRule::AnyEdit, document).unwrap();
        let parts = PartIds::default();
        let id = |project: &Project, place: &Place| {
            parts.id(project, project.parts.get::<HavokDocs>().unwrap().get(doc).unwrap(), place)
        };
        // The event of the record with an id, if it is there
        let event = |project: &Project, id: u32| {
            let (doc, place) = parts.find(project.parts.get::<HavokDocs>().unwrap(), id)?;
            let document = doc.document();
            place.field(document, "eventId")?.value(document).map(|value| format!("{value:?}"))
        };
        let remove = |project: &mut Project, index: usize| {
            let mut draft = project.parts.get::<HavokDocs>().unwrap().get(doc).unwrap().draft();
            draft.remove(&list, index).unwrap();
            let action = HavokAction::new(Description::new("Remove"), doc, draft.finish().unwrap());
            project.execute(HISTORY, Box::new(action)).unwrap();
        };

        let uid = project.parts.get::<HavokDocs>().unwrap().get(doc).unwrap().uid(object);
        assert_eq!(id(&project, &Place::from(object)), uid, "objects have ids already");
        let last = id(&project, &list.item(2));
        assert_ne!(id(&project, &list.item(1)), last);
        let there = event(&project, last);
        assert!(there.is_some());
        remove(&mut project, 0);
        assert_eq!(event(&project, last), there);
        assert_eq!(id(&project, &list.item(1)), last);
        remove(&mut project, 1);
        assert_eq!(event(&project, last), None);
        project.undo(HISTORY).unwrap();
        assert_eq!(event(&project, last), there);
        project.undo(HISTORY).unwrap();
        assert_eq!(id(&project, &list.item(2)), last);

        parts.forget_closed(&HavokDocs::default());
        assert!(parts.0.lock().is_empty());
    }
}
