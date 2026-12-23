// What edits of Havok files do beyond single steps: in several views, before and after others, and when they fail.

use std::path::Path;
use std::sync::Arc;

use ed_havok::doc_model::{
    is_fixed, Comparison, Draft, Edits, FileAliases, HavokAction, HavokDoc, HavokDocs, Objects, Order, Outline, Place,
    Walk,
};
use sb_contract::{
    ChangedIds, Description, DocId, ErrorCode, HistoryId, Project, ProjectId, Result, Shared, VanillaStatus,
};
use sb_edit::testing::assert_undo;
use sb_edit::{DocKey, Edit as _, UnsavedRule};
use sb_havok::{profile, HavokDocument, HavokProfile, Items, ObjectId, Record, Value};

const TRANSITION: &str = "hkbStateMachine::TransitionInfo";
const VIEWS: [HistoryId; 3] = [view(0), view(1), view(2)];

const fn view(view: u32) -> HistoryId {
    HistoryId { editor: "behavior", view }
}

fn document(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/doc_model").join(format!("{name}.hkx"));
    HavokDocument::read(&std::fs::read(path).unwrap(), profile, None).unwrap()
}

/// Adds an object that the root leads to.
fn with(document: &mut HavokDocument, record: Record) -> ObjectId {
    let id = document.objects.add(record);
    let mut variant = document.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("name", "Test").unwrap();
    variant.set("variant", id).unwrap();
    let root = document.root;
    document.objects[root].list_mut::<Record>("namedVariants").unwrap().insert(0, variant);
    id
}

/// A file with a list of transitions, which have the numbers from 0 as their events.
fn transitions(count: i32) -> (HavokDocument, Place) {
    let mut document = document("er", &profile::ER);
    let transition = |event: i32| {
        let mut transition = document.objects.new_record(TRANSITION).unwrap();
        transition.set("eventId", event).unwrap();
        transition
    };
    let records: Vec<_> = (0..count).map(transition).collect();
    let mut array = document.objects.new_record("hkbStateMachine::TransitionInfoArray").unwrap();
    array.set("transitions", records).unwrap();
    let id = with(&mut document, array);
    let list = Place::from(id).field(&document, "transitions").unwrap();
    (document, list)
}

fn events(document: &HavokDocument, list: &Place) -> Vec<i32> {
    let Some(Items::Records(records)) = list.items(document) else { panic!("no records") };
    records.iter().map(|transition| transition.int("eventId").unwrap()).collect()
}

fn transition(draft: &Draft, event: i32) -> Record {
    let mut transition = draft.record(TRANSITION).unwrap();
    transition.set("eventId", event).unwrap();
    transition
}

struct Open {
    project: Project,
    id: DocId,
}

impl Open {
    fn new(document: &HavokDocument) -> Self {
        let mut project = Project::new(ProjectId(1), Shared::default());
        let id = HavokDocs::open(&mut project, DocKey::new("behavior", "file"), UnsavedRule::Differs, document.clone());
        Self { id: id.unwrap(), project }
    }

    fn doc(&self) -> &HavokDoc {
        self.project.parts.get::<HavokDocs>().unwrap().get(self.id).unwrap()
    }

    fn document(&self) -> &HavokDocument {
        self.doc().document()
    }

    fn bytes(&self) -> Vec<u8> {
        self.document().write().unwrap()
    }

    fn plan(&self, edit: impl FnOnce(&mut Draft) -> Result<()>) -> Edits {
        let mut draft = self.doc().draft();
        edit(&mut draft).unwrap();
        draft.finish().unwrap()
    }

    fn action(&self, edits: Edits) -> Box<HavokAction> {
        Box::new(HavokAction::new(Description::new("Edit"), self.id, edits))
    }

    fn execute(&mut self, view: usize, edits: Edits) -> Result<()> {
        let action = self.action(edits);
        self.project.execute(VIEWS[view], action).map(drop)
    }

    fn edit(&mut self, view: usize, edit: impl FnOnce(&mut Draft) -> Result<()>) {
        let edits = self.plan(edit);
        self.execute(view, edits).unwrap();
    }

    fn undo(&mut self, view: usize) {
        self.project.undo(VIEWS[view]).unwrap().unwrap();
    }

    fn redo(&mut self, view: usize) {
        self.project.redo(VIEWS[view]).unwrap().unwrap();
    }
}

#[test]
fn undo_after_another_view() {
    let (document, list) = transitions(5);
    let mut open = Open::new(&document);
    let events = |open: &Open| events(open.document(), &list);
    open.edit(0, |draft| draft.set_field(&list.item(3), "eventId", 99));
    open.edit(1, |draft| draft.remove(&list, 0));
    assert_eq!(events(&open), [1, 2, 99, 4]);
    open.undo(0);
    assert_eq!(events(&open), [1, 2, 3, 4]);
    open.undo(1);
    assert_eq!(events(&open), [0, 1, 2, 3, 4]);
    assert_eq!(open.bytes(), document.write().unwrap());
    open.redo(0);
    open.redo(1);
    assert_eq!(events(&open), [1, 2, 99, 4]);
    open.undo(1);
    open.undo(0);
    assert_eq!(open.bytes(), document.write().unwrap());

    // What another view sets in an added record stays in it while it is gone
    open.edit(0, |draft| draft.push(&list, transition(draft, 7)).map(drop));
    open.edit(1, |draft| draft.set_field(&list.item(5), "eventId", 50));
    open.undo(0);
    assert_eq!(events(&open), [0, 1, 2, 3, 4]);
    open.redo(0);
    assert_eq!(events(&open), [0, 1, 2, 3, 4, 50]);
    open.undo(0);
    open.undo(1);
    open.redo(0);
    assert_eq!(events(&open), [0, 1, 2, 3, 4, 7]);
    open.redo(1);
    assert_eq!(events(&open), [0, 1, 2, 3, 4, 50]);

    // An added record that another view removed. C# removes another one, or fails when there is none
    open.edit(2, |draft| draft.remove(&list, 5));
    open.undo(1);
    open.undo(0);
    assert_eq!(events(&open), [0, 1, 2, 3, 4]);
    open.undo(2);
    assert_eq!(events(&open), [0, 1, 2, 3, 4, 7]);
    open.redo(0);
    open.undo(0);
    assert_eq!(events(&open), [0, 1, 2, 3, 4]);

    // A removed one goes back beside the same elements. C# fails, because the list is shorter than it was
    open.edit(0, |draft| draft.remove(&list, 4));
    open.edit(1, |draft| draft.remove(&list, 0).and_then(|()| draft.remove(&list, 0)));
    open.undo(0);
    assert_eq!(events(&open), [2, 3, 4]);
    open.undo(1);
    assert_eq!(events(&open), [0, 1, 2, 3, 4]);

    // The same field: each step sets its own values, whatever is there
    let field = list.item(0).field(&document, "eventId").unwrap();
    open.edit(0, |draft| draft.set(&field, 10));
    open.edit(1, |draft| draft.set(&field, 20));
    open.undo(0);
    assert_eq!(events(&open)[0], 0);
    open.redo(0);
    assert_eq!(events(&open)[0], 10);
    open.undo(1);
    open.undo(0);
    assert_eq!(open.bytes(), document.write().unwrap());
}

/// What the C# app would have: records that steps have references to. It only differs in how a list is changed: by the element,
/// where C# has nothing but the index.
#[derive(Default)]
struct Model {
    /// The event and the event of the record in it.
    records: Vec<(i32, i32)>,
    /// Which record an element of the list is.
    elements: Vec<usize>,
    list: Vec<usize>,
}

#[derive(Clone)]
enum Step {
    Event {
        record: usize,
        value: i32,
        other: i32,
    },
    Inner {
        record: usize,
        value: i32,
        other: i32,
    },
    Replace {
        element: usize,
        record: usize,
        other: usize,
    },
    /// With the elements that were before it.
    Add {
        element: usize,
        before: Vec<usize>,
    },
    Remove {
        element: usize,
    },
    /// The element was gone already.
    Skipped {
        element: usize,
    },
}

impl Model {
    fn run(&mut self, step: Step) -> Step {
        match step {
            Step::Event { record, value, other } => {
                self.records[record].0 = value;
                Step::Event { record, value: other, other: value }
            }
            Step::Inner { record, value, other } => {
                self.records[record].1 = value;
                Step::Inner { record, value: other, other: value }
            }
            Step::Replace { element, record, other } => {
                self.elements[element] = record;
                Step::Replace { element, record: other, other: record }
            }
            Step::Add { element, before } => {
                let last = before.iter().rev().find_map(|before| self.list.iter().position(|e| e == before));
                self.list.insert(last.map_or(0, |last| last + 1), element);
                Step::Remove { element }
            }
            Step::Remove { element } => match self.list.iter().position(|e| *e == element) {
                Some(index) => {
                    self.list.remove(index);
                    Step::Add { element, before: self.list[..index].to_vec() }
                }
                None => Step::Skipped { element },
            },
            Step::Skipped { element } => Step::Remove { element },
        }
    }

    fn run_all(&mut self, steps: Vec<Step>) -> Vec<Step> {
        let mut back: Vec<_> = steps.into_iter().map(|step| self.run(step)).collect();
        back.reverse();
        back
    }

    fn values(&self) -> Vec<(i32, i32)> {
        self.list.iter().map(|element| self.records[self.elements[*element]]).collect()
    }

    fn new_record(&mut self, event: i32) -> usize {
        self.records.push((event, 0));
        self.records.len() - 1
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end as u64) as usize
    }
}

/// Edits, undos and redos in three views in any order, against the model.
#[test]
fn views_in_any_order() {
    let mut random = Random(88_172_645_463_325_252);
    for round in 0..400 {
        let (document, list) = transitions(5);
        let mut open = Open::new(&document);
        let mut model = Model::default();
        for event in 0..5 {
            let record = model.new_record(event);
            model.elements.push(record);
            model.list.push(record);
        }
        let values = |open: &Open| -> Vec<(i32, i32)> {
            let Some(Items::Records(records)) = list.items(open.document()) else { panic!("no records") };
            let inner = |record: &Record| record.record("triggerInterval").unwrap().int("enterEventId").unwrap();
            records.iter().map(|record| (record.int("eventId").unwrap(), inner(record))).collect()
        };
        assert_eq!(values(&open), model.values());
        let (mut done, mut undone): ([Vec<_>; 3], [Vec<_>; 3]) = Default::default();
        let mut next = 100;
        for _ in 0..40 {
            let view = random.below(3);
            let action = random.below(5);
            if action == 0 {
                assert_eq!(open.project.undo(VIEWS[view]).unwrap().is_some(), !done[view].is_empty());
                if let Some(steps) = done[view].pop() {
                    undone[view].push(model.run_all(steps));
                }
            } else if action == 1 {
                assert_eq!(open.project.redo(VIEWS[view]).unwrap().is_some(), !undone[view].is_empty());
                if let Some(steps) = undone[view].pop() {
                    done[view].push(model.run_all(steps));
                }
            } else {
                let mut back = Vec::new();
                let before = model.list.clone();
                let mut draft = open.doc().draft();
                for _ in 0..=random.below(4) {
                    next += 1;
                    let len = model.list.len();
                    assert_eq!(draft.len(&list).unwrap(), len);
                    let kind = random.below(6);
                    if kind < 2 {
                        let index = random.below(len + 1);
                        let record = model.new_record(next);
                        model.elements.push(record);
                        draft.insert(&list, index, transition(&draft, next)).unwrap();
                        let element = model.elements.len() - 1;
                        model.list.insert(index, element);
                        back.push(Step::Remove { element });
                    } else if kind == 2 && len > 0 {
                        let index = random.below(len);
                        draft.remove(&list, index).unwrap();
                        back.push(model.run(Step::Remove { element: model.list[index] }));
                    } else if kind == 3 && len > 0 {
                        let index = random.below(len);
                        draft.set_item(&list, index, transition(&draft, next)).unwrap();
                        let (record, element) = (model.new_record(next), model.list[index]);
                        let step = Step::Replace { element, record, other: model.elements[element] };
                        back.push(model.run(step));
                    } else if !before.is_empty() {
                        // By the place that it had before the draft
                        let index = random.below(before.len());
                        let place = list.item(index);
                        let is_there = model.list.contains(&before[index]);
                        assert_eq!(draft.now(&place).is_some(), is_there);
                        // A record that the draft put in its place has no place from before
                        let is_other =
                            |step: &Step| matches!(step, Step::Replace { element, .. } if *element == before[index]);
                        if !is_there || back.iter().any(is_other) {
                            continue;
                        }
                        let record = model.elements[before[index]];
                        if kind == 4 {
                            draft.set_field(&place, "eventId", next).unwrap();
                            back.push(model.run(Step::Event { record, value: next, other: model.records[record].0 }));
                        } else {
                            let inner = place.field(open.document(), "triggerInterval").unwrap();
                            draft.set_field(&inner, "enterEventId", next).unwrap();
                            back.push(model.run(Step::Inner { record, value: next, other: model.records[record].1 }));
                        }
                    }
                }
                let edits = draft.finish().unwrap();
                if edits.is_empty() {
                    continue;
                }
                open.execute(view, edits).unwrap();
                back.reverse();
                done[view].push(back);
                undone[view].clear();
            }
            assert_eq!(values(&open), model.values(), "round {round}");
        }
    }
}

/// Lists in records of a list, and what another view does in one that is out.
#[test]
fn records_that_are_out() {
    let mut document = document("er", &profile::ER);
    let mut data = document.objects.new_record("hkbBehaviorGraphStringData").unwrap();
    data.set("eventNames", vec![Value::from("a"), Value::from("b")]).unwrap();
    let id = with(&mut document, data);
    let names = Place::from(id).field(&document, "eventNames").unwrap();
    let mut open = Open::new(&document);
    let read = |open: &Open| -> Vec<String> {
        let Some(Items::Values(names)) = names.items(open.document()) else { panic!("no names") };
        names
            .iter()
            .map(|name| if let Value::String(Some(name)) = name { name.to_string() } else { String::new() })
            .collect()
    };
    // The whole list is another one. The other view adds to it, which is undone while the first list is there
    open.edit(0, |draft| draft.set(&names, vec![Value::from("c")]));
    open.edit(1, |draft| draft.push(&names, "d").map(drop));
    assert_eq!(read(&open), ["c", "d"]);
    open.undo(0);
    assert_eq!(read(&open), ["a", "b"]);
    open.redo(0);
    assert_eq!(read(&open), ["c", "d"]);
    open.undo(1);
    assert_eq!(read(&open), ["c"]);
    open.undo(0);
    assert_eq!(open.bytes(), document.write().unwrap());
    // Two views replace the same list, and the first is undone first
    open.edit(0, |draft| draft.set(&names, vec![Value::from("c")]));
    open.edit(1, |draft| draft.set(&names, vec![Value::from("e")]));
    open.undo(0);
    assert_eq!(read(&open), ["a", "b"]);
    open.undo(1);
    assert_eq!(read(&open), ["c"]);
    open.redo(1);
    assert_eq!(read(&open), ["e"]);
    open.redo(0);
    assert_eq!(read(&open), ["c"]);
}

#[test]
fn edits_that_were_made_before() {
    let (document, list) = transitions(5);
    let mut open = Open::new(&document);
    // The new object has the first id behind those of the document
    let add = open.plan(|draft| {
        let condition = draft.add(draft.record("hkbStringCondition")?);
        let mut added = transition(draft, 7);
        added.set("condition", condition)?;
        draft.push(&list, added)?;
        draft.set_field(&condition.into(), "conditionString", "text")
    });
    let rename = open.plan(|draft| draft.set_field(&list.item(1), "eventId", 9));
    let bytes = open.bytes();
    // A trial leaves an object that nothing leads to, but the file is the same
    let action = open.action(add.clone());
    open.project.trial(|project| project.execute(VIEWS[0], action)).unwrap();
    assert_eq!(open.bytes(), bytes);
    let count = open.document().objects.len();
    let first = add.new_objects().next().unwrap().0;
    let action = open.action(add.clone()).reveal("behavior", 0, vec![(open.id, first)]);
    let changes = open.project.execute(VIEWS[0], Box::new(action)).unwrap();
    let new = open.doc().uid(ObjectId(count as u32));
    assert_eq!(changes.reveal.unwrap().objects, [new]);
    let ChangedIds::These(ids) = changes.ids else { panic!("no ids") };
    assert_eq!(ids, [open.doc().uid(list.object), new]);
    let added = list.item(5).target_in(open.document(), "condition").unwrap();
    assert_eq!(added.record(open.document()).unwrap().str("conditionString").unwrap(), Some("text"));
    // The other one was made for the file before that
    assert_eq!(open.execute(0, rename.clone()).unwrap_err().code, ErrorCode::Conflict);
    open.undo(0);
    open.execute(0, rename.clone()).unwrap();
    assert_eq!(events(open.document(), &list), [0, 9, 2, 3, 4]);
    // The same number of objects, but another list
    assert_eq!(open.execute(0, rename).unwrap_err().code, ErrorCode::Conflict);
    // An edit made for a copy can't be told from others, so the number of objects has to do
    let mut draft = Draft::new(&document);
    draft.remove(&list, 0).unwrap();
    assert_eq!(open.execute(0, draft.finish().unwrap()).unwrap_err().code, ErrorCode::Conflict);
}

#[test]
fn values_while_they_are_dragged() {
    let (document, list) = transitions(3);
    let mut open = Open::new(&document);
    for event in 100..103 {
        open.project.take_back().unwrap();
        let edits = open.plan(|draft| {
            let condition = draft.add(draft.record("hkbStringCondition")?);
            draft.set_field(&list.item(1), "condition", condition)?;
            draft.set_field(&list.item(1), "eventId", event)
        });
        let action = open.action(edits);
        open.project.live(VIEWS[0], action).unwrap();
        assert_eq!(events(open.document(), &list), [0, event, 2]);
        assert!(!open.project.documents().is_unsaved(open.id));
    }
    open.project.take_back().unwrap();
    assert_eq!(open.bytes(), document.write().unwrap());
    let edits = open.plan(|draft| draft.set_field(&list.item(1), "eventId", 5));
    let action = open.action(edits);
    open.project.live(VIEWS[0], action).unwrap();
    let closed = HavokDocs::close(&mut open.project, open.id).unwrap().unwrap();
    assert_eq!(events(closed.document(), &list), [0, 1, 2]);
}

#[test]
fn an_edit_that_fails_half_way() {
    let (document, list) = transitions(5);
    let mut open = Open::new(&document);
    // Has to be taken back from the last to the first
    let edits = open.plan(|draft| {
        draft.remove(&list, 0)?;
        draft.insert(&list, 1, transition(draft, 8))?;
        draft.set_field(&list.item(1), "eventId", 9)?;
        draft.remove(&list, 3)?;
        draft.set(
            &list.item(1).field(&document, "triggerInterval").unwrap(),
            draft.record("hkbStateMachine::TimeInterval")?,
        )?;
        draft.insert(&list, 1, 5)
    });
    assert!(open.execute(0, edits.clone()).is_err());
    assert_eq!(open.bytes(), document.write().unwrap());
    assert!(!open.project.documents().is_unsaved(open.id));
    let mut copy = document.clone();
    assert!(edits.apply_to(&mut copy).is_err());
    assert_eq!((copy.write().unwrap(), copy.objects.len()), (document.write().unwrap(), document.objects.len()));

    // In a group, what other steps did is taken back too
    let add = open.plan(|draft| draft.push(&list, transition(draft, 7)).map(drop));
    let action = open.action(add);
    let result = open.project.group(VIEWS[0], Description::new("Group"), |project| {
        project.execute(VIEWS[0], action)?;
        Err::<(), _>(sb_contract::AppError::internal("no"))
    });
    assert!(result.is_err());
    assert_eq!(open.bytes(), document.write().unwrap());
}

#[test]
fn what_a_step_reports() {
    let (document, list) = transitions(3);
    let mut open = Open::new(&document);
    let numbers = |open: &Open| (open.doc().changes(), open.doc().structure());
    let edits = open.plan(|draft| draft.set_field(&list.item(1), "eventId", 5));
    open.execute(0, edits).unwrap();
    assert_eq!(numbers(&open), (1, 0), "only a value changed");
    let edits = open.plan(|draft| draft.set_field(&list.item(1), "eventId", 6));
    let action = open.action(edits).structural();
    open.project.execute(VIEWS[0], Box::new(action)).unwrap();
    assert_eq!(numbers(&open), (2, 1), "as in a compound step of C#");
    open.edit(0, |draft| draft.set_field(&list.item(1), "condition", None::<ObjectId>));
    assert_eq!(numbers(&open), (3, 2), "a pointer can lead to other objects");
    open.edit(0, |draft| {
        draft.set_field(&list.item(1), "eventId", 7)?;
        draft.set_field(&list.item(2), "eventId", 7)
    });
    assert_eq!(numbers(&open), (4, 3), "several changes always count");
    open.undo(0);
    assert_eq!(numbers(&open), (5, 4));

    let edits = open.plan(|draft| {
        let condition = draft.add(draft.record("hkbStringCondition")?);
        draft.set_field(&list.item(0), "condition", condition)
    });
    let new = edits.new_objects().next().unwrap().0;
    let action = open.action(edits).reveal("behavior", 2, vec![(open.id, new)]);
    let (id, object) = (open.id, list.object);
    let reports = assert_undo(&mut open.project, VIEWS[0], Box::new(action), |project| {
        project.parts.get::<HavokDocs>().unwrap().get(id).unwrap().document().write().unwrap()
    });
    let ids = [object, new].map(|object| open.doc().uid(object));
    for (changes, selects) in [(reports.applied, true), (reports.undone, false), (reports.redone, true)] {
        assert_eq!(changes.docs, [id]);
        assert!(matches!(changes.ids, ChangedIds::These(changed) if changed == ids));
        let reveal = changes.reveal.map(|reveal| (reveal.editor, reveal.view, reveal.objects));
        assert_eq!(reveal, selects.then(|| ("behavior", 2, vec![ids[1]])));
    }
}

#[test]
fn places_in_a_draft() {
    let (document, list) = transitions(5);
    let mut draft = Draft::new(&document);
    // What a search found twice is removed once
    for (index, is_there) in [(1, true), (2, true), (2, false)] {
        assert_eq!(draft.remove_item(&list.item(index)).unwrap(), is_there);
    }
    assert_eq!(draft.now(&list.item(4)), Some(list.item(2)));
    // Behind the end is at the end
    draft.insert(&list, 99, transition(&draft, 7)).unwrap();
    assert_eq!(draft.len(&list).unwrap(), 4);
    draft.insert(&list, 0, transition(&draft, 8)).unwrap();
    let field = list.item(4).field(&document, "eventId").unwrap();
    assert_eq!(draft.now(&field), list.item(3).field(&document, "eventId"));
    let edits = draft.finish().unwrap();
    assert_eq!((edits.now(&list.item(4)), edits.now(&list.item(1))), (Some(list.item(3)), None));
    let mut after = document.clone();
    edits.apply_to(&mut after).unwrap();
    assert_eq!(events(&after, &list), [8, 0, 3, 4, 7]);

    // Another list in its place
    let mut draft = Draft::new(&document);
    draft.set(&list, vec![transition(&draft, 1), transition(&draft, 2)]).unwrap();
    assert_eq!(draft.len(&list).unwrap(), 2);
    assert_eq!(draft.now(&list.item(0)), None);
    assert_eq!(draft.push(&list, transition(&draft, 3)).unwrap(), 2);
    assert!(draft.set_item(&list, 3, transition(&draft, 4)).is_err());
    let mut after = document.clone();
    draft.finish().unwrap().apply_to(&mut after).unwrap();
    assert_eq!(events(&after, &list), [1, 2, 3]);
}

#[test]
fn edits_that_are_joined() {
    let (document, list) = transitions(2);
    let mut open = Open::new(&document);
    let mut machine = ObjectId(0);
    let mut edits = open.plan(|draft| {
        machine = draft.add(draft.record("hkbStateMachine")?);
        let variants = Place::from(document.root).field(&document, "namedVariants").unwrap();
        let mut variant = draft.record("hkRootLevelContainer::NamedVariant")?;
        variant.set("variant", machine)?;
        draft.push(&variants, variant).map(drop)
    });
    let mut after = document.clone();
    edits.apply_to(&mut after).unwrap();
    // The second one changes an object that the first one adds
    let mut draft = Draft::new(&after);
    let state = draft.add(draft.record("hkbStateMachine::StateInfo").unwrap());
    draft.push_field(&machine.into(), "states", state).unwrap();
    draft.set_field(&machine.into(), "name", "New").unwrap();
    draft.remove(&list, 0).unwrap();
    let second = draft.finish().unwrap();
    second.apply_to(&mut after).unwrap();
    edits.join(second).unwrap();
    let mut joined = document.clone();
    edits.apply_to(&mut joined).unwrap();
    assert_eq!(joined.write().unwrap(), after.write().unwrap());
    let action = open.action(edits.clone());
    let id = open.id;
    assert_undo(&mut open.project, VIEWS[0], action, |project| {
        project.parts.get::<HavokDocs>().unwrap().get(id).unwrap().document().write().unwrap()
    });
    assert_eq!(open.bytes(), after.write().unwrap());
    // One that was made for something else
    let mut draft = Draft::new(&document);
    draft.remove(&list, 0).unwrap();
    assert!(edits.join(draft.finish().unwrap()).is_err());
}

#[test]
fn lists_of_lists() {
    let mut document = document("er", &profile::ER);
    let mut graph = document.objects.new_record("hclStateDependencyGraph").unwrap();
    graph.set("children", vec![Value::from(vec![1i32, 2]), Value::from(vec![3i32])]).unwrap();
    let id = with(&mut document, graph);
    let list = Place::from(id).field(&document, "children").unwrap();
    let run = |document: &HavokDocument, edit: &dyn Fn(&mut Draft) -> Result<()>| -> Result<HavokDocument> {
        let mut draft = Draft::new(document);
        edit(&mut draft)?;
        let mut after = document.clone();
        draft.finish()?.apply_to(&mut after)?;
        after.write().unwrap();
        Ok(after)
    };
    let inner = |document: &HavokDocument, index: usize| match list.item(index).items(document) {
        Some(Items::I32(items)) => items.clone(),
        items => panic!("{items:?}"),
    };
    let after = run(&document, &|draft| {
        draft.insert(&list, 0, vec![7i32])?;
        draft.push(&list.item(0), 8)?;
        draft.set(&list.item(1).item(0), 9)
    });
    let after = after.unwrap();
    assert_eq!([0, 1, 2].map(|index| inner(&after, index)), [vec![7], vec![1, 2, 8], vec![9]]);
    assert!(run(&document, &|draft| draft.insert(&list, 0, vec![1.5f32])).is_err());
    assert!(run(&document, &|draft| draft.set(&list.item(0), vec![1.5f32])).is_err());
    assert!(run(&document, &|draft| draft.set(&list.item(0).item(1), 1i64 << 40)).is_err());
    // Nothing tells what an empty list was meant to hold
    let after = run(&document, &|draft| draft.insert(&list, 0, Vec::<Value>::new())).unwrap();
    let after = run(&after, &|draft| draft.push(&list.item(0), 5).map(drop)).unwrap();
    assert_eq!(inner(&after, 0), [5]);

    // They are compared, which C# doesn't
    let game = Arc::new(document.clone());
    let same = Comparison::new(&document, Some(game.clone()));
    assert_eq!(same.status(&document, &list), VanillaStatus::Unchanged);
    let changed = Comparison::new(&after, Some(game));
    assert_eq!(changed.status(&after, &list), VanillaStatus::Modified);
    assert_eq!(changed.status(&after, &list.item(2)), VanillaStatus::Added);
}

#[test]
fn lists_of_a_fixed_length() {
    let mut document = document("ds3", &profile::DS3);
    let mut selector = document.objects.new_record("hkbRadialSelectorGenerator").unwrap();
    let pair = document.objects.new_record("hkbRadialSelectorGenerator::GeneratorPair").unwrap();
    selector.set("generatorPairs", vec![pair]).unwrap();
    let id = with(&mut document, selector);
    let pairs = Place::from(id).field(&document, "generatorPairs").unwrap();
    let fixed = pairs.item(0).field(&document, "generators").unwrap();
    assert!(is_fixed(fixed.ty(&document).unwrap()));
    let info = document.objects.new_record("hkbRadialSelectorGenerator::GeneratorInfo").unwrap();
    type Edit<'a> = &'a dyn Fn(&mut Draft) -> Result<()>;
    let edits: [(bool, Edit); 5] = [
        (false, &|draft| draft.insert(&fixed, 0, info.clone())),
        (false, &|draft| draft.remove(&fixed, 0)),
        (false, &|draft| draft.set(&fixed, vec![info.clone(); 3])),
        (true, &|draft| draft.set(&fixed, vec![info.clone(); 2])),
        (true, &|draft| draft.set_field(&fixed.item(1), "angle", 1.5f32)),
    ];
    for (index, (works, edit)) in edits.into_iter().enumerate() {
        let mut draft = Draft::new(&document);
        edit(&mut draft).unwrap();
        let mut after = document.clone();
        assert_eq!(draft.finish().unwrap().apply_to(&mut after).is_ok(), works, "{index}");
        assert_eq!(after.write().unwrap() == document.write().unwrap(), index != 4, "{index}");
    }
}

#[test]
fn records_in_lists_of_lists_are_found() {
    let mut document = document("er", &profile::ER);
    let mut transition = document.objects.new_record("hclStateTransition").unwrap();
    let handle =
        Place::from(document.objects.add(transition.clone())).field(&document, "simClothTransitionConstraints");
    let handle = handle.unwrap().ty(&document).unwrap().inherited_sub_type().unwrap().inherited_sub_type().unwrap();
    let handles = vec![Record::new(handle).unwrap(), Record::new(handle).unwrap()];
    transition.set("simClothTransitionConstraints", vec![Value::from(handles)]).unwrap();
    let id = with(&mut document, transition);
    assert_eq!(Walk::new(&document, id, Order::Shown).count(), 3);
}

/// A list of a fixed length in another.
#[test]
fn blocks_of_a_fixed_length() {
    let mut document = document("er", &profile::ER);
    let collection = document.objects.new_record("hkcdPlanarGeometryPolygonCollection").unwrap();
    let blocks = Place::from(with(&mut document, collection)).field(&document, "freeBlocks").unwrap();
    for (count, works) in [(26, true), (25, false)] {
        let mut draft = Draft::new(&document);
        draft.set_item(&blocks, 0, vec![7u32; count]).unwrap();
        let mut after = document.clone();
        assert_eq!(draft.finish().unwrap().apply_to(&mut after).is_ok(), works, "{count}");
    }
}

#[test]
fn references_to_nothing() {
    let (document, list) = transitions(2);
    let nothing = ObjectId(99_999);
    let fails = |edit: &dyn Fn(&mut Draft) -> Result<()>| {
        let mut draft = Draft::new(&document);
        edit(&mut draft).unwrap();
        let mut copy = document.clone();
        assert!(draft.finish().unwrap().apply_to(&mut copy).is_err());
        assert_eq!(copy.write().unwrap(), document.write().unwrap());
    };
    let with_reference = |draft: &Draft| {
        let mut transition = transition(draft, 5);
        transition.set("condition", nothing).unwrap();
        transition
    };
    fails(&|draft| draft.set_field(&list.item(0), "condition", nothing));
    fails(&|draft| draft.insert(&list, 0, with_reference(draft)));
    fails(&|draft| draft.set_item(&list, 0, with_reference(draft)));
    fails(&|draft| draft.set(&list, vec![with_reference(draft)]));
}

/// A pointer to values that aren't objects, which only a file can have.
#[test]
fn pointers_to_plain_values() {
    let mut document = document("er", &profile::ER);
    let mut generator = document.objects.new_record("hkbModifierGenerator").unwrap();
    let values = Value::PointedValues(Box::new(Items::U8(vec![1, 2])));
    *generator.get_mut("generator").unwrap() = values.clone();
    let place = Place::from(with(&mut document, generator));
    let mut open = Open::new(&document);
    open.edit(0, |draft| draft.set_field(&place, "generator", None::<ObjectId>));
    open.undo(0);
    assert_eq!(place.field(&document, "generator").unwrap().value(open.document()), Some(values));
}

#[test]
fn numbers_that_are_none() {
    let mut document = document("er", &profile::ER);
    let mut clip = document.objects.new_record("hkbClipGenerator").unwrap();
    clip.set("playbackSpeed", f32::NAN).unwrap();
    let place = Place::from(with(&mut document, clip));
    let same = Comparison::new(&document, Some(Arc::new(document.clone())));
    let field = place.field(&document, "playbackSpeed").unwrap();
    assert_eq!(same.status(&document, &field), VanillaStatus::Unchanged);
    assert_eq!(same.status(&document, &place), VanillaStatus::Unchanged);
}

#[test]
fn names_in_an_outline() {
    let mut document = document("er", &profile::ER);
    let record = document.objects.new_record("hkbBehaviorGraphData").unwrap();
    let id = with(&mut document, record);
    let root = document.root;
    let variants = document.objects[root].list_mut::<Record>("namedVariants").unwrap();
    let mut other = variants[0].clone();
    other.set("name", "Last").unwrap();
    variants.push(other);
    // The walk of C# begins at the end, and the first name that it finds stays
    let outline = Outline::new(&document);
    assert_eq!(outline.label(&document, &id.into()), "Last");
}

/// Objects that records in records lead to. Those too far down aren't children of a node, as in C#.
#[test]
fn deep_records_in_an_outline() {
    let mut document = document("er", &profile::ER);
    for (class, path, is_child) in [
        ("hkaiStreamingCollection", "instances graphStreamingSets items 1", true),
        ("hkaiNavMeshCutter", "defaultDynUserEdgeSetInfo sections items 1 externalEdges items 1", false),
    ] {
        let record = document.objects.new_record(class).unwrap();
        let node = Place::from(with(&mut document, record));
        let edit = |document: &mut HavokDocument, edit: &dyn Fn(&mut Draft) -> Result<()>| {
            let mut draft = Draft::new(document);
            edit(&mut draft).unwrap();
            let edits = draft.finish().unwrap();
            edits.apply_to(document).unwrap();
        };
        let mut place = node.clone();
        for field in path.split(' ') {
            place = place.field(&document, field).unwrap();
            if place.items(&document).is_some() {
                let element = place.ty(&document).unwrap().inherited_sub_type().unwrap();
                edit(&mut document, &|draft| draft.push(&place, Record::new(element).unwrap()).map(drop));
                place = place.item(0);
            }
        }
        let class = place.ty(&document).unwrap().inherited_sub_type().unwrap();
        let object = document.objects.add(Record::new(class).unwrap());
        edit(&mut document, &|draft| draft.set(&place, object));
        let outline = Outline::new(&document);
        assert!(outline.contains(&object.into()), "{class}");
        assert_eq!(outline.children(&document, &node) == [object.into()], is_child, "{class}");
    }
}

#[test]
fn names_that_are_null() {
    let text = r#"{"Path":null,"Aliases":[{"ID":"1","Name":null},{"ID":"2","Name":"b"}]}"#;
    let aliases = FileAliases::read(text.as_bytes()).unwrap();
    assert_eq!((aliases.name("1"), aliases.name("2")), (Some(""), Some("b")));
    assert!(FileAliases::read(br#"{"Path":"a","Aliases":null}"#).unwrap().aliases.is_empty());
}

/// A mesh or a navigation mesh has lists this long.
#[test]
fn long_lists() {
    let (document, list) = transitions(0);
    let mut draft = Draft::new(&document);
    for event in 0..60_000 {
        draft.push(&list, transition(&draft, event)).unwrap();
    }
    let mut after = document.clone();
    draft.finish().unwrap().apply_to(&mut after).unwrap();
    assert_eq!(list.items(&after).unwrap().len(), 60_000);
    assert_eq!(Walk::new(&after, list.object, Order::Shown).count(), 180_001);
    let same = Comparison::new(&after, Some(Arc::new(after.clone())));
    assert_eq!(same.status(&after, &list), VanillaStatus::Unchanged);
    assert!(after.object(list.object).is_some());
}

// ---------------------------------------------------------------- checks of the second reader

fn named_list() -> (HavokDocument, Place) {
    let mut document = document("er", &profile::ER);
    let mut data = document.objects.new_record("hkbBehaviorGraphStringData").unwrap();
    data.set("eventNames", vec![Value::from("a"), Value::from("b")]).unwrap();
    let id = with(&mut document, data);
    let names = Place::from(id).field(&document, "eventNames").unwrap();
    (document, names)
}

fn strings(document: &HavokDocument, list: &Place) -> Vec<String> {
    let Some(Items::Values(names)) = list.items(document) else { panic!("no names") };
    names.iter().map(|name| if let Value::String(Some(name)) = name { name.to_string() } else { String::new() }).collect()
}

/// One view removes the first element, another one replaces the list, and the first is undone.
#[test]
fn y_first_element_and_another_list() {
    for index in [0usize, 1] {
        let (document, names) = named_list();
        let mut open = Open::new(&document);
        open.edit(0, |draft| draft.remove(&names, index));
        open.edit(1, |draft| draft.set(&names, vec![Value::from("c")]));
        open.undo(0);
        let first = strings(open.document(), &names);
        open.undo(1);
        let last = strings(open.document(), &names);
        println!("removed {index}: after undo of the removal {first:?}, after both undos {last:?}, same as at first: {}", open.bytes() == document.write().unwrap());
    }
}

/// One view sets a list and adds to it in one step.
#[test]
fn y_redo_of_a_new_list() {
    let (document, names) = named_list();
    let mut open = Open::new(&document);
    open.edit(0, |draft| {
        draft.set(&names, vec![Value::from("c")])?;
        draft.push(&names, "d").map(drop)
    });
    println!("{:?}", strings(open.document(), &names));
    open.edit(1, |draft| draft.set(&names, vec![Value::from("e")]));
    println!("{:?}", strings(open.document(), &names));
    open.undo(0);
    println!("undone {:?}", strings(open.document(), &names));
    for _ in 0..2 {
        println!("redo: {:?}", open.project.redo(VIEWS[0]).map(|changes| changes.is_some()));
    }
    println!("{:?}", strings(open.document(), &names));
}

/// A step that changes something in a record and takes the record out, and another view's change in it is undone meanwhile.
#[test]
fn y_change_in_a_record_that_is_out() {
    let mut document = document("er", &profile::ER);
    let mut node = document.objects.new_record("hkxNode").unwrap();
    let attribute = |name: &str| {
        let mut attribute = document.objects.new_record("hkxAttribute").unwrap();
        attribute.set("name", name).unwrap();
        attribute
    };
    let mut group = document.objects.new_record("hkxAttributeGroup").unwrap();
    group.set("attributes", ["x", "y", "z", "w"].map(attribute).to_vec()).unwrap();
    let new = attribute("new");
    node.set("attributeGroups", vec![group]).unwrap();
    let groups = Place::from(with(&mut document, node)).field(&document, "attributeGroups").unwrap();
    let attributes = groups.item(0).field(&document, "attributes").unwrap();
    let names = |open: &Open| -> Option<Vec<String>> {
        let Some(Items::Records(records)) = attributes.items(open.document()) else { return None };
        Some(records.iter().map(|record| record.str("name").unwrap().unwrap().to_owned()).collect())
    };
    let mut open = Open::new(&document);
    open.edit(0, |draft| draft.insert(&attributes, 0, new.clone()));
    println!("{:?}", names(&open));
    open.edit(1, |draft| {
        draft.set_field(&attributes.item(2), "name", "Y")?;
        draft.remove(&attributes, 3)?;
        draft.remove(&groups, 0)
    });
    println!("{:?}", names(&open));
    open.undo(0);
    println!("undo of the other view: {:?}", open.project.undo(VIEWS[1]).map(|changes| changes.is_some()));
    println!("{:?}, same as at first: {}", names(&open), open.bytes() == document.write().unwrap());
}

/// One step with a new record and what is put into its list afterwards.
#[test]
fn y_redo_of_a_new_record() {
    let mut document = document("er", &profile::ER);
    let node = document.objects.new_record("hkxNode").unwrap();
    let attribute = |name: &str| {
        let mut attribute = document.objects.new_record("hkxAttribute").unwrap();
        attribute.set("name", name).unwrap();
        attribute
    };
    let [x, y, other] = ["x", "y", "other"].map(attribute);
    let group = document.objects.new_record("hkxAttributeGroup").unwrap();
    let groups = Place::from(with(&mut document, node)).field(&document, "attributeGroups").unwrap();
    let names = |open: &Open| -> Option<Vec<String>> {
        let attributes = groups.item(0).field(open.document(), "attributes")?;
        let Some(Items::Records(records)) = attributes.items(open.document()) else { return None };
        Some(records.iter().map(|record| record.str("name").unwrap().unwrap().to_owned()).collect())
    };
    let mut open = Open::new(&document);
    // As joined edits do: the second one is made for the document after the first
    let mut edits = open.plan(|draft| draft.insert(&groups, 0, group.clone()));
    let mut after = document.clone();
    edits.apply_to(&mut after).unwrap();
    let mut draft = Draft::new(&after);
    let attributes = groups.item(0).field(&after, "attributes").unwrap();
    draft.push(&attributes, x).unwrap();
    draft.push(&attributes, y).unwrap();
    edits.join(draft.finish().unwrap()).unwrap();
    open.execute(0, edits).unwrap();
    println!("{:?}", names(&open));
    open.edit(1, |draft| draft.insert(&attributes, 0, other.clone()));
    println!("{:?}", names(&open));
    open.undo(0);
    open.undo(1);
    println!("both undone, same as at first: {}", open.bytes() == document.write().unwrap());
    println!("redo of the first: {:?}", open.project.redo(VIEWS[0]).map(|changes| changes.is_some()));
    println!("{:?}", names(&open));
}

/// Undo of many removals in a list that another view changed.
#[test]
fn y_time_of_many() {
    for count in [250, 500, 1000] {
        let (document, list) = transitions(2 * count);
        let mut open = Open::new(&document);
        let half = count as usize;
        open.edit(0, |draft| (0..half).try_for_each(|_| draft.remove(&list, half)));
        open.edit(1, |draft| (0..half).try_for_each(|_| draft.remove(&list, 0)));
        let time = std::time::Instant::now();
        open.undo(0);
        println!("{count} elements back after another view removed {count}: {:?}", time.elapsed());
        open.undo(1);
        assert_eq!(open.bytes(), document.write().unwrap());
    }
}

struct Fails(Arc<std::sync::atomic::AtomicBool>);
impl sb_contract::Action for Fails {
    fn apply(&mut self, _: &mut Project, _: bool) -> Result<sb_contract::Changes> {
        Ok(sb_contract::Changes::default())
    }
    fn undo(&mut self, _: &mut Project) -> Result<sb_contract::Changes> {
        match self.0.load(std::sync::atomic::Ordering::Relaxed) {
            true => Err(sb_contract::AppError::internal("fails")),
            false => Ok(sb_contract::Changes::default()),
        }
    }
    fn describe(&self) -> Description {
        Description::new("fails")
    }
}

/// A group whose undo fails after its part in a Havok file was undone.
#[test]
fn y_undo_that_fails() {
    let (document, list) = transitions(3);
    let mut open = Open::new(&document);
    let fails = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let edits = open.plan(|draft| draft.set_field(&list.item(0), "eventId", 10));
    let action = open.action(edits);
    let other = Box::new(Fails(fails.clone()));
    open.project
        .group(VIEWS[0], Description::new("Group"), |project| {
            project.execute(VIEWS[0], other)?;
            project.execute(VIEWS[0], action).map(drop)
        })
        .unwrap();
    open.edit(1, |draft| draft.set_field(&list.item(0), "eventId", 20));
    println!("before {:?}", events(open.document(), &list));
    println!("undo: {:?}", open.project.undo(VIEWS[0]).map(drop));
    println!("after the failed undo {:?}", events(open.document(), &list));
}
