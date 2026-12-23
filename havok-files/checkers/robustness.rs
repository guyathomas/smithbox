use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ed_havok::doc_model::*;
use sb_contract::{Action, Description, DocId, HistoryId, Project, ProjectId, Shared};
use sb_edit::{DocKey, Edit as _, UnsavedRule};
use sb_havok::reflection::{ArrayShape, TypeKind};
use sb_havok::{profile, HavokDocument, HavokProfile, Items, ObjectId, Record, Value};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/doc_model").join(name)).unwrap()
}
fn document(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    HavokDocument::read(&fixture(&format!("{name}.hkx")), profile, None).unwrap()
}
const H: [HistoryId; 2] = [HistoryId { editor: "behavior", view: 0 }, HistoryId { editor: "behavior", view: 1 }];
fn project() -> Project {
    Project::new(ProjectId(1), Shared::default())
}
fn open(project: &mut Project, name: &str, document: HavokDocument) -> DocId {
    HavokDocs::open(project, DocKey::new("behavior", name), UnsavedRule::Differs, document).unwrap()
}
fn doc(project: &Project, id: DocId) -> &HavokDoc {
    project.parts.get::<HavokDocs>().unwrap().get(id).unwrap()
}
fn action(id: DocId, edits: Edits) -> Box<dyn Action> {
    Box::new(HavokAction::new(Description::new("Edit"), id, edits))
}
fn edit(document: &HavokDocument, run: impl FnOnce(&mut Draft)) -> Edits {
    let mut draft = Draft::new(document);
    run(&mut draft);
    draft.finish().unwrap()
}
fn variants(document: &HavokDocument) -> Vec<String> {
    let variants = document.root().list::<Record>("namedVariants").unwrap();
    variants.iter().map(|v| v.str("name").unwrap().unwrap_or_default().to_owned()).collect()
}
/// A file with a transition array that the root leads to.
fn transitions(count: usize) -> (HavokDocument, ObjectId) {
    let mut d = document("er", &profile::ER);
    let mut records = Vec::new();
    for n in 0..count {
        let mut t = d.objects.new_record("hkbStateMachine::TransitionInfo").unwrap();
        t.set("eventId", n as i32).unwrap();
        records.push(t);
    }
    let mut array = d.objects.new_record("hkbStateMachine::TransitionInfoArray").unwrap();
    array.set("transitions", records).unwrap();
    let id = d.objects.add(array);
    let root = d.root;
    let mut variant = d.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("name", "T").unwrap();
    variant.set("variant", id).unwrap();
    d.objects[root].list_mut::<Record>("namedVariants").unwrap().insert(0, variant);
    (d, id)
}
fn events(d: &HavokDocument, id: ObjectId) -> Vec<i32> {
    d.objects[id].list::<Record>("transitions").unwrap().iter().map(|t| t.int("eventId").unwrap()).collect()
}

#[test]
fn t1_join_second_edit_changes_an_object_of_the_first() {
    let d = document("er", &profile::ER);
    let list = Place::from(d.root).field(&d, "namedVariants").unwrap();
    let mut machine = ObjectId(0);
    let mut edits = edit(&d, |draft| {
        machine = draft.add(draft.record("hkbStateMachine").unwrap());
        let mut v = draft.record("hkRootLevelContainer::NamedVariant").unwrap();
        v.set("variant", machine).unwrap();
        draft.push(&list, v).unwrap();
    });
    let mut after = d.clone();
    edits.apply_to(&mut after).unwrap();
    let second = edit(&after, |draft| {
        let state = draft.add(draft.record("hkbStateMachine::StateInfo").unwrap());
        draft.push_field(&machine.into(), "states", state).unwrap();
    });
    let mut one_by_one = after.clone();
    println!("one after another: {:?}", second.apply_to(&mut one_by_one));
    edits.join(second).unwrap();
    let mut joined = d.clone();
    println!("joined: {:?}", edits.apply_to(&mut joined));
    let mut p = project();
    let id = open(&mut p, "a", d);
    println!("joined as a step: {:?}", p.execute(H[0], action(id, edits)).map(|c| c.docs));
}

#[test]
fn t2_draft_made_before_another_edit() {
    let (d, id) = transitions(5);
    let list = Place::from(id).field(&d, "transitions").unwrap();
    let remove = edit(&d, |draft| draft.remove(&list, 0).unwrap());
    let set = edit(&d, |draft| draft.set_field(&list.item(2), "eventId", 99).unwrap());
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    p.execute(H[0], action(doc_id, remove)).unwrap();
    println!("late draft: {:?} {:?}", p.execute(H[0], action(doc_id, set)).map(|_| ()), events(doc(&p, doc_id).document(), id));
}

#[test]
fn t3_two_histories() {
    let (d, id) = transitions(5);
    let list = Place::from(id).field(&d, "transitions").unwrap();
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    let set = edit(&d, |draft| draft.set_field(&list.item(3), "eventId", 99).unwrap());
    p.execute(H[0], action(doc_id, set)).unwrap();
    let now = doc(&p, doc_id).shared();
    let remove = edit(&now, |draft| draft.remove(&list, 0).unwrap());
    drop(now);
    p.execute(H[1], action(doc_id, remove)).unwrap();
    println!("set 3 to 99, view 1 removed 0: {:?}", events(doc(&p, doc_id).document(), id));
    println!("undo in view 0: {:?} {:?}", p.undo(H[0]).map(|_| ()), events(doc(&p, doc_id).document(), id));
    println!("undo in view 1: {:?} {:?}", p.undo(H[1]).map(|_| ()), events(doc(&p, doc_id).document(), id));
}

#[test]
fn t4_prepared_edits_after_a_trial_or_an_undo() {
    let (d, _) = transitions(5);
    let root = Place::from(d.root);
    let list = root.field(&d, "namedVariants").unwrap();
    let adds = edit(&d, |draft| {
        let m = draft.add(draft.record("hkbStateMachine").unwrap());
        let mut v = draft.record("hkRootLevelContainer::NamedVariant").unwrap();
        v.set("variant", m).unwrap();
        draft.push(&list, v).unwrap();
    });
    let rename = edit(&d, |draft| draft.set_field(&list.item(0), "name", "X").unwrap());
    let mut p = project();
    let id = open(&mut p, "a", d.clone());
    let version = p.documents().version(id).unwrap();
    let bytes = doc(&p, id).document().write().unwrap();
    p.trial(|p| p.execute(H[0], action(id, adds.clone()))).unwrap();
    assert_eq!(doc(&p, id).document().write().unwrap(), bytes);
    println!("check_version after a trial: {:?}", p.check_version(id, version));
    println!("the same edits after the trial: {:?}", p.execute(H[0], action(id, adds.clone())).map(|_| ()));
    println!("a rename prepared before the trial: {:?}", p.execute(H[0], action(id, rename.clone())).map(|_| ()));
}

#[test]
fn t5_live() {
    let (d, id) = transitions(5);
    let list = Place::from(id).field(&d, "transitions").unwrap();
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    for n in 0..3 {
        p.take_back().unwrap();
        let now = doc(&p, doc_id).shared();
        let e = edit(&now, |draft| draft.set_field(&list.item(1), "eventId", 100 + n).unwrap());
        drop(now);
        p.live(H[0], action(doc_id, e)).unwrap();
        assert_eq!(events(doc(&p, doc_id).document(), id)[1], 100 + n);
        assert!(!p.documents().is_unsaved(doc_id));
    }
    // execute without take_back before: the draft holds only the new value
    let now = doc(&p, doc_id).shared();
    let e = edit(&now, |draft| draft.set_field(&list.item(1), "eventId", 500).unwrap());
    drop(now);
    p.execute(H[0], action(doc_id, e)).unwrap();
    assert_eq!(events(doc(&p, doc_id).document(), id)[1], 500);
    p.undo(H[0]).unwrap();
    assert_eq!(events(doc(&p, doc_id).document(), id)[1], 1);
    assert_eq!(doc(&p, doc_id).document().write().unwrap(), d.write().unwrap());
    // live with new objects
    let before = doc(&p, doc_id).document().objects.len();
    for _ in 0..10 {
        p.take_back().unwrap();
        let now = doc(&p, doc_id).shared();
        let e = edit(&now, |draft| {
            let c = draft.add(draft.record("hkbStringCondition").unwrap());
            draft.set_field(&list.item(1), "condition", c).unwrap();
        });
        drop(now);
        p.live(H[0], action(doc_id, e)).unwrap();
    }
    p.take_back().unwrap();
    println!("objects after 10 live values: {} more", doc(&p, doc_id).document().objects.len() - before);
    assert_eq!(doc(&p, doc_id).document().write().unwrap(), d.write().unwrap());
    // Closing with a live value
    let now = doc(&p, doc_id).shared();
    let e = edit(&now, |draft| draft.set_field(&list.item(1), "eventId", 5).unwrap());
    p.live(H[0], action(doc_id, e)).unwrap();
    let closed = HavokDocs::close(&mut p, doc_id).unwrap().unwrap();
    assert_eq!(events(closed.document(), id)[1], 1);
    assert!(p.take_back().is_ok());
}

#[test]
fn t6_types() {
    use std::collections::BTreeMap;
    for (name, prof) in [("des", &profile::DES), ("ds1", &profile::DS1), ("ds2", &profile::DS2), ("ds3", &profile::DS3), ("bb", &profile::BB), ("ds1r", &profile::DS1R), ("sdt", &profile::SDT), ("er", &profile::ER), ("nr", &profile::NR), ("ac6", &profile::AC6)] {
        let mut nested = BTreeMap::new();
        let (mut most, mut twice) = (0, Vec::new());
        for ty in prof.registry().types().filter(|t| t.kind() == TypeKind::Record) {
            most = most.max(ty.fields().len());
            for (i, f) in ty.fields().iter().enumerate() {
                if !f.is_serialized() { continue }
                if ty.field_index(&f.name) != Some(i) { twice.push(format!("{}.{}", ty.identity, f.name)); }
                let t = ty.field_type(f);
                let is_list = |t: sb_havok::reflection::Type| t.kind() == TypeKind::Array && matches!(t.array_shape(), ArrayShape::Array | ArrayShape::SimpleArray | ArrayShape::RelArray | ArrayShape::RelArray32 | ArrayShape::Fixed(_));
                if is_list(t) {
                    if let Some(e) = t.inherited_sub_type() {
                        if is_list(e) || (e.kind() == TypeKind::Float && e.is_double()) || (e.kind()==TypeKind::Record && matches!(t.array_shape(), ArrayShape::Fixed(_))) { nested.insert(format!("{}.{}", ty.identity, f.name), t.identity.to_string()); }
                    }
                }
            }
        }
        println!("{name}: most fields {most}, hidden {twice:?}, nested/double/fixed records {}: {:?}", nested.len(), nested.iter().take(25).collect::<Vec<_>>());
    }
}

fn root_with(d: &mut HavokDocument, record: Record) -> ObjectId {
    let id = d.objects.add(record);
    let root = d.root;
    let mut variant = d.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("name", "T").unwrap();
    variant.set("variant", id).unwrap();
    d.objects[root].list_mut::<Record>("namedVariants").unwrap().insert(0, variant);
    id
}

#[test]
fn u1_nested_lists() {
    let mut d = document("er", &profile::ER);
    let mut r = d.objects.new_record("hclStateDependencyGraph").unwrap();
    r.set("children", vec![Value::from(vec![1i32, 2]), Value::from(vec![3i32])]).unwrap();
    let id = root_with(&mut d, r);
    println!("write before: {:?}", d.write().map(|b| b.len()));
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    let list = Place::from(id).field(&d, "children").unwrap();
    // right type
    let steps: Vec<(&str, Box<dyn Fn(&mut Draft) -> sb_contract::Result<()>>)> = vec![
        ("insert vec<i32>", Box::new(|dr| dr.insert(&list, 0, vec![7i32]))),
        ("push into inner", Box::new(|dr| dr.push(&list.item(0), 8).map(drop))),
        ("insert into inner of moved", Box::new(|dr| { dr.insert(&list, 0, vec![1i32])?; dr.set(&list.item(0).item(1), 77) })),
        ("set inner element", Box::new(|dr| dr.set(&list.item(0).item(1), 55))),
        ("set inner too large", Box::new(|dr| dr.set(&list.item(0).item(1), 1i64 << 40))),
        ("insert empty vec<u8> (default of a page)", Box::new(|dr| dr.insert(&list, 0, Vec::<u8>::new()))),
        ("insert vec<f32>", Box::new(|dr| dr.insert(&list, 0, vec![1.5f32]))),
        ("set item vec<f32>", Box::new(|dr| dr.set(&list.item(0), vec![1.5f32]))),
        ("set whole field to vec<vec<f32>>", Box::new(|dr| dr.set(&list, vec![Value::from(vec![1.5f32])]))),
    ];
    for (name, step) in steps {
        let now = doc(&p, doc_id).shared();
        let mut draft = Draft::new(&now);
        let result = step(&mut draft);
        let e = draft.finish().unwrap();
        drop(now);
        let before = doc(&p, doc_id).document().write().unwrap();
        let run = p.execute(H[0], action(doc_id, e)).map(|_| ());
        let written = doc(&p, doc_id).document().write().map(|b| b.len());
        println!("{name}: draft {result:?}, execute {run:?}, write {written:?}, {:?}", doc(&p, doc_id).document().objects[id].items("children").unwrap());
        if run.is_ok() { p.undo(H[0]).unwrap(); }
        assert_eq!(doc(&p, doc_id).document().write().unwrap(), before);
    }
}

#[test]
fn u2_pointed_values() {
    let mut d = document("er", &profile::ER);
    let mut r = d.objects.new_record("hkbModifierGenerator").unwrap();
    *r.get_mut("generator").unwrap() = Value::PointedValues(Box::new(Items::U8(vec![1, 2])));
    let id = root_with(&mut d, r);
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    let e = edit(&d, |dr| dr.set_field(&id.into(), "generator", None::<ObjectId>).unwrap());
    println!("pointed values to null: {:?}", p.execute(H[0], action(doc_id, e)).map(|_| ()));
    println!("undo: {:?}", p.undo(H[0]).map(|_| ()));
}

#[test]
fn u3_limits_of_every_type() {
    use sb_havok::reflection::IntStorage as S;
    for prof in [&profile::DES, &profile::DS3, &profile::SDT, &profile::ER, &profile::AC6] {
        let mut d = document("er", &profile::ER);
        d.objects = sb_havok::ObjectGraph::new(prof.registry());
        let mut count = 0;
        let mut wrong = vec![];
        let types: Vec<_> = prof.registry().types().filter(|t| t.kind() == TypeKind::Record).collect();
        for ty in types {
            let Ok(record) = Record::new(ty) else { continue };
            let id = d.objects.add(record);
            for (i, f) in ty.fields().iter().enumerate().filter(|(_, f)| f.is_serialized()) {
                let place = Place::from(id).then(Step::Field(i as u16));
                let t = ty.field_type(f);
                let is_list = t.kind() == TypeKind::Array && matches!(t.array_shape(), ArrayShape::Array | ArrayShape::RelArray | ArrayShape::SimpleArray | ArrayShape::RelArray32 | ArrayShape::Fixed(_));
                let fixed = is_fixed(t);
                let element = if is_list { t.inherited_sub_type() } else { Some(t) };
                let Some(e) = element else { continue };
                if fixed && place.items(&d).unwrap().len() == 0 { continue }
                let mut set = |d: &mut HavokDocument, v: Value| -> Result<Option<Value>, String> {
                    let mut draft = Draft::new(d);
                    if is_list && !fixed { draft.insert(&place, 0, v) } else if fixed { draft.set_item(&place, 0, v) } else { draft.set(&place, v) }.map_err(|e| e.message)?;
                    draft.finish().unwrap().apply_to(d).map_err(|e| e.message)?;
                    Ok(if is_list { place.item(0) } else { place.clone() }.value(d))
                };
                count += 1;
                match e.kind() {
                    TypeKind::Int => {
                        let (min, max): (i128, i128) = match e.int_storage() {
                            S::I8 => (i8::MIN.into(), i8::MAX.into()), S::U8 => (0, u8::MAX.into()),
                            S::I16 => (i16::MIN.into(), i16::MAX.into()), S::U16 => (0, u16::MAX.into()),
                            S::I32 => (i32::MIN.into(), i32::MAX.into()), S::U32 => (0, u32::MAX.into()),
                            S::I64 => (i64::MIN.into(), i64::MAX.into()), S::U64 => (0, u64::MAX.into()),
                        };
                        let value = |v: i128| i64::try_from(v).ok().map(Value::Int).or_else(|| u64::try_from(v).ok().map(Value::UInt));
                        for (v, ok) in [(min, true), (max, true), (min - 1, false), (max + 1, false)] {
                            let Some(value) = value(v) else { continue };
                            let got = set(&mut d, value);
                            let same = matches!(&got, Ok(Some(Value::Int(x))) if i128::from(*x) == v) || matches!(&got, Ok(Some(Value::UInt(x))) if i128::from(*x) == v);
                            if same != ok || got.is_ok() != ok { wrong.push(format!("{}.{} {v}: {got:?}", ty.identity, f.name)); }
                        }
                    }
                    TypeKind::Float => for v in [Value::Float(1.5), Value::Double(1.5), Value::Float(f32::NAN), Value::Double(1e300), Value::Double(f64::MIN_POSITIVE)] {
                        let got = set(&mut d, v.clone());
                        if !matches!(got, Ok(Some(Value::Float(_) | Value::Double(_)))) { wrong.push(format!("{}.{} {} {v:?}: {got:?}", ty.identity, f.name, t.identity)); }
                    },
                    TypeKind::Bool => if set(&mut d, true.into()) != Ok(Some(Value::Bool(true))) { wrong.push(format!("{}.{} bool", ty.identity, f.name)); },
                    TypeKind::String => for v in [Value::from("a"), Value::String(None), Value::from("")] {
                        if set(&mut d, v.clone()) != Ok(Some(v)) { wrong.push(format!("{}.{} string", ty.identity, f.name)); }
                    },
                    _ => {
                        let v = Value::default_of(e);
                        let got = set(&mut d, v.clone());
                        if got.as_ref().ok() != Some(&Some(v)) && got.is_err() { wrong.push(format!("{}.{} {}: {got:?}", ty.identity, f.name, t.identity)); }
                    }
                }
            }
        }
        println!("{:?}: {count} fields, wrong {}: {:#?}", prof.sdk, wrong.len(), &wrong[..wrong.len().min(20)]);
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Random drafts on a list of records in two objects against a model that has a reference to each record, as C# does;
/// then undo, redo, live and trial.
#[test]
fn u4_random_edits() {
    let mut rng = Rng(88172645463325252);
    for round in 0..300 {
        let (d, id) = transitions(6);
        let list = Place::from(id).field(&d, "transitions").unwrap();
        let mut p = project();
        let doc_id = open(&mut p, "a", d.clone());
        // (event, enter event of the inner record)
        let read = |p: &Project| -> Vec<(i32, i32)> {
            doc(p, doc_id).document().objects[id].list::<Record>("transitions").unwrap().iter()
                .map(|t| (t.int("eventId").unwrap(), t.record("triggerInterval").unwrap().int("enterEventId").unwrap())).collect()
        };
        let mut model = read(&p);
        let mut states = vec![(model.clone(), doc(&p, doc_id).document().write().unwrap())];
        let mut next = 1000;
        for _ in 0..12 {
            let now = doc(&p, doc_id).shared();
            let mut draft = Draft::new(&now);
            // the model: a list of indices into `records`
            let mut records: Vec<(i32, i32)> = model.clone();
            let mut order: Vec<usize> = (0..records.len()).collect();
            let old = records.len();
            for _ in 0..1 + rng.next(8) {
                next += 1;
                assert_eq!(draft.len(&list).unwrap(), order.len());
                match rng.next(6) {
                    0 | 1 => {
                        let at = rng.next(order.len() + 2);
                        let mut t = draft.record("hkbStateMachine::TransitionInfo").unwrap();
                        t.set("eventId", next).unwrap();
                        let inner: i32 = t.record("triggerInterval").unwrap().int("enterEventId").unwrap();
                        draft.insert(&list, at, t).unwrap();
                        records.push((next, inner));
                        order.insert(at.min(order.len()), records.len() - 1);
                    }
                    2 if !order.is_empty() => {
                        let at = rng.next(order.len());
                        draft.remove(&list, at).unwrap();
                        order.remove(at);
                    }
                    3 if old > 0 => {
                        let n = rng.next(old);
                        draft.set_field(&list.item(n), "eventId", next).unwrap();
                        records[n].0 = next;
                    }
                    4 if old > 0 => {
                        let n = rng.next(old);
                        let inner = list.item(n).field(&*now, "triggerInterval").unwrap();
                        draft.set_field(&inner, "enterEventId", next).unwrap();
                        records[n].1 = next;
                    }
                    5 if !order.is_empty() => {
                        let at = rng.next(order.len());
                        let mut t = draft.record("hkbStateMachine::TransitionInfo").unwrap();
                        t.set("eventId", next).unwrap();
                        let inner: i32 = t.record("triggerInterval").unwrap().int("enterEventId").unwrap();
                        draft.set_item(&list, at, t).unwrap();
                        records.push((next, inner));
                        order[at] = records.len() - 1;
                    }
                    _ => {}
                }
            }
            let e = draft.finish().unwrap();
            drop(now);
            if e.is_empty() { continue }
            let expected: Vec<_> = order.iter().map(|i| records[*i]).collect();
            // First as a trial and as a live value
            p.trial(|p| p.execute(H[0], action(doc_id, e.clone()))).unwrap();
            assert_eq!(read(&p), model);
            p.live(H[0], action(doc_id, e.clone())).unwrap();
            assert_eq!(read(&p), expected, "round {round}");
            p.take_back().unwrap();
            assert_eq!(read(&p), model);
            p.execute(H[0], action(doc_id, e)).unwrap();
            assert_eq!(read(&p), expected, "round {round}");
            model = expected;
            states.push((model.clone(), doc(&p, doc_id).document().write().unwrap()));
        }
        for _ in 0..2 {
            for state in states.iter().rev().skip(1) {
                p.undo(H[0]).unwrap().unwrap();
                assert_eq!((read(&p), doc(&p, doc_id).document().write().unwrap()), *state);
            }
            assert!(p.undo(H[0]).unwrap().is_none());
            assert!(!p.documents().is_unsaved(doc_id));
            for state in &states[1..] {
                p.redo(H[0]).unwrap().unwrap();
                assert_eq!((read(&p), doc(&p, doc_id).document().write().unwrap()), *state);
            }
        }
    }
}

#[test]
fn u5_groups_and_failures() {
    let (d, id) = transitions(5);
    let list = Place::from(id).field(&d, "transitions").unwrap();
    let mut p = project();
    let a = open(&mut p, "a", d.clone());
    let b = open(&mut p, "b", d.clone());
    let bytes = d.write().unwrap();
    // A group that fails: all is put back
    let r = p.group(H[0], Description::new("G"), |p| {
        for doc_id in [a, b] {
            let now = doc(p, doc_id).shared();
            let e = edit(&now, |dr| { dr.remove(&list, 0).unwrap(); dr.push(&list, dr.record("hkbStateMachine::TransitionInfo").unwrap()).unwrap(); });
            p.execute(H[0], action(doc_id, e))?;
        }
        Err::<(), _>(sb_contract::AppError::internal("no"))
    });
    assert!(r.is_err());
    for x in [a, b] { assert_eq!(doc(&p, x).document().write().unwrap(), bytes); assert!(!p.documents().is_unsaved(x)); }
    // An edit whose last change fails
    let e = edit(&d, |dr| {
        dr.remove(&list, 0).unwrap();
        dr.set_field(&list.item(2), "eventId", 7).unwrap();
        dr.insert(&list, 1, 5).unwrap();
    });
    println!("{:?}", p.execute(H[0], action(a, e)).map(|_| ()));
    assert_eq!(doc(&p, a).document().write().unwrap(), bytes);
    assert!(!p.documents().is_unsaved(a));
    // changes(), structure() after a failing edit and after an undo
    println!("changes {} structure {}", doc(&p, a).changes(), doc(&p, a).structure());
    // ids
    let docs = p.parts.get::<HavokDocs>().unwrap();
    for x in [a, b] {
        let h = docs.get(x).unwrap();
        for (o, _) in h.document().objects.iter() { let u = h.uid(o); assert_eq!(h.object(u), Some(o)); assert_eq!(docs.find(u).map(|(h, o)| (h.id, o)), Some((x, o))); }
        assert_eq!(docs.get(a).unwrap().object(docs.get(b).unwrap().uid(ObjectId(0))), None);
    }
}

#[test]
fn v1_copies_of_a_type() {
    for (name, prof, file) in [("ds3", &profile::DS3, "ds3"), ("sdt", &profile::SDT, "sdt"), ("er", &profile::ER, "er"), ("ac6", &profile::AC6, "ac6")] {
        let (mut same, mut other, mut differ) = (0, vec![], vec![]);
        for ty in prof.registry().types().filter(|t| t.kind() == TypeKind::Record && t.is_a("hkReferencedObject")) {
            for f in ty.fields().iter().filter(|f| f.is_serialized()) {
                let t = ty.field_type(f);
                if t.kind() != TypeKind::Array || is_fixed(t) { continue }
                let Some(e) = t.inherited_sub_type().filter(|e| e.kind() == TypeKind::Record) else { continue };
                let first = prof.registry().get(&e.identity).unwrap();
                if std::ptr::eq(first.data(), e.data()) { same += 1; continue }
                if first.fields().len() != e.fields().len() { other.push(format!("{}.{} {}", ty.identity, f.name, e.identity)); continue }
                let bytes = [first, e].map(|which| {
                    let mut d = document(file, prof);
                    let id = root_with(&mut d, Record::new(ty).unwrap());
                    let e = edit(&d, |dr| dr.push_field(&id.into(), &f.name, Record::new(which).unwrap()).map(drop).unwrap());
                    let r = e.apply_to(&mut d).map_err(|e| e.message);
                    (r, d.write().map_err(|e| e.to_string()))
                });
                let first_fields: Vec<_> = first.fields().iter().map(|f| f.name.to_string()).collect();
                let e_fields: Vec<_> = e.fields().iter().map(|f| f.name.to_string()).collect();
                if bytes[0] != bytes[1] || first_fields != e_fields { differ.push(format!("{}.{} {}: {:?} {:?}", ty.identity, f.name, e.identity, bytes[0].1.as_ref().map(|b| b.len()), bytes[1].1.as_ref().map(|b| b.len()))); }
                else { same += 1 }
            }
        }
        println!("{name}: same {same}, other number of fields {other:?}, differ {differ:?}");
    }
}

#[test]
fn v2_two_histories_and_redo() {
    let (d, id) = transitions(2);
    let list = Place::from(id).field(&d, "transitions").unwrap();
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    let e = edit(&d, |dr| { let mut t = dr.record("hkbStateMachine::TransitionInfo").unwrap(); t.set("eventId", 7).unwrap(); dr.push(&list, t).unwrap(); });
    p.execute(H[0], action(doc_id, e)).unwrap();
    let now = doc(&p, doc_id).shared();
    let e = edit(&now, |dr| dr.set_field(&list.item(2), "eventId", 50).unwrap());
    drop(now);
    p.execute(H[1], action(doc_id, e)).unwrap();
    p.undo(H[0]).unwrap();
    p.redo(H[0]).unwrap();
    println!("view 0 adds 7, view 1 makes it 50, view 0 undoes and redoes: {:?}", events(doc(&p, doc_id).document(), id));
    p.undo(H[0]).unwrap();
    println!("view 0 undoes, then view 1: {:?}", p.undo(H[1]).map(|_| ()));
    println!("again {:?}", p.undo(H[1]).map(|_| ()));
    println!("steps of view 1: {}", p.steps(H[1]).undo.len());
}

#[test]
fn v3_inner_list_left_in_a_wrong_form() {
    let mut d = document("er", &profile::ER);
    let id = root_with(&mut d, Record::new(profile::ER.registry().get("hclStateDependencyGraph").unwrap()).unwrap());
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    let list = Place::from(id).field(&d, "children").unwrap();
    let e = edit(&d, |dr| dr.insert(&list, 0, Vec::<Value>::new()).unwrap());
    println!("{:?}", p.execute(H[0], action(doc_id, e)).map(|_| ()));
    let now = doc(&p, doc_id).shared();
    let e = edit(&now, |dr| dr.push(&list.item(0), 5).map(drop).unwrap());
    drop(now);
    println!("then an element: {:?}", p.execute(H[0], action(doc_id, e)).map(|_| ()));
}

#[test]
fn w1_whole_records_and_fixed_arrays() {
    let (d, id) = transitions(4);
    let list = Place::from(id).field(&d, "transitions").unwrap();
    let mut p = project();
    let doc_id = open(&mut p, "a", d.clone());
    let e = edit(&d, |dr| {
        let mut t = dr.record("hkbStateMachine::TransitionInfo").unwrap();
        let c = dr.add(dr.record("hkbStringCondition").unwrap());
        t.set("eventId", 70).unwrap();
        t.set("condition", c).unwrap();
        dr.set(&list.item(1), t).unwrap();
        let inner = list.item(2).field(&d, "triggerInterval").unwrap();
        let mut i = dr.record("hkbStateMachine::TimeInterval").unwrap();
        i.set("enterEventId", i32::MIN).unwrap();
        dr.set(&inner, i).unwrap();
        dr.remove(&list, 0).unwrap();
        dr.set_field(&list.item(3), "eventId", i32::MAX).unwrap();
        // the replaced one: dropped
        dr.set_field(&list.item(1), "eventId", 1234).unwrap();
        // the whole list, then one of it
    });
    p.execute(H[0], action(doc_id, e)).unwrap();
    println!("{:?}", events(doc(&p, doc_id).document(), id));
    let after = doc(&p, doc_id).document().write().unwrap();
    p.undo(H[0]).unwrap();
    assert_eq!(doc(&p, doc_id).document().write().unwrap(), d.write().unwrap());
    p.redo(H[0]).unwrap();
    assert_eq!(doc(&p, doc_id).document().write().unwrap(), after);
    p.undo(H[0]).unwrap();

    // whole list
    let now = doc(&p, doc_id).shared();
    let e = edit(&now, |dr| {
        let t = dr.record("hkbStateMachine::TransitionInfo").unwrap();
        dr.set(&list, vec![t.clone(), t.clone()]).unwrap();
        assert_eq!(dr.len(&list).unwrap(), 2);
        dr.push(&list, t).unwrap();
        println!("set_item behind the new end: {:?}", dr.set_item(&list, 3, 1));
    });
    drop(now);
    p.execute(H[0], action(doc_id, e)).unwrap();
    println!("{:?}", events(doc(&p, doc_id).document(), id));
    p.undo(H[0]).unwrap();
    assert_eq!(doc(&p, doc_id).document().write().unwrap(), d.write().unwrap());

    // a fixed array
    let mut d = document("ds3", &profile::DS3);
    let r = d.objects.new_record("hkbRadialSelectorGenerator").unwrap();
    let id = root_with(&mut d, r);
    let pairs = Place::from(id).field(&d, "generatorPairs").unwrap();
    let e = edit(&d, |dr| dr.push(&pairs, dr.record("hkbRadialSelectorGenerator::GeneratorPair").unwrap()).map(drop).unwrap());
    e.apply_to(&mut d).unwrap();
    let fixed = pairs.item(0).field(&d, "generators").unwrap();
    println!("fixed: {} of {:?}", is_fixed(fixed.ty(&d).unwrap()), fixed.items(&d).map(|i| i.len()));
    for (name, run) in [("insert", 0), ("remove", 1), ("set 5", 2), ("set list of 3", 3), ("set angle", 4)] {
        let mut copy = d.clone();
        let mut dr = Draft::new(&d);
        let info = dr.record("hkbRadialSelectorGenerator::GeneratorInfo").unwrap();
        let r = match run { 0 => dr.insert(&fixed, 0, info), 1 => dr.remove(&fixed, 0), 2 => dr.set_item(&fixed, 5, info), 3 => dr.set(&fixed, vec![info.clone(), info.clone(), info]), _ => dr.set_field(&fixed.item(1), "angle", f32::MIN_POSITIVE) };
        println!("{name}: {:?} {:?}", r.map_err(|e| e.message), dr.finish().unwrap().apply_to(&mut copy).map_err(|e| e.message));
    }
    // Removing what a place names after another was removed
    let (mut d, id) = transitions(3);
    let list = Place::from(id).field(&d, "transitions").unwrap();
    let e = edit(&d, |dr| for n in 0..2 { dr.remove(&list, n).unwrap(); });
    e.apply_to(&mut d).unwrap();
    println!("removed 0 and 1: {:?}", events(&d, id));
}
