use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ed_havok::doc_model::*;
use sb_contract::{Action, Description, DocId, HistoryId, Project, ProjectId, Shared};
use sb_edit::{DocKey, Edit as _, UnsavedRule};
use sb_havok::{profile, HavokDocument, HavokProfile, ObjectId, Record};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/doc_model").join(name)).unwrap()
}
fn document(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    HavokDocument::read(&fixture(&format!("{name}.hkx")), profile, None).unwrap()
}
const H: HistoryId = HistoryId { editor: "behavior", view: 0 };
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
fn rss() -> usize {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines().find(|l| l.starts_with("VmRSS")).unwrap().split_whitespace().nth(1).unwrap().parse::<usize>().unwrap() / 1024
}
macro_rules! time { ($name:expr, $e:expr) => {{ let t = Instant::now(); let r = $e; println!("{:<60} {:>9.2} ms   rss {} MB", $name, t.elapsed().as_secs_f64() * 1000.0, rss()); r }}; }

/// The root leads to a list of `width` clips and a chain of `deep` generators.
fn large(deep: usize, width: usize) -> (HavokDocument, ObjectId, ObjectId) {
    let mut d = document("er", &profile::ER);
    let mut last = d.objects.create("hkbClipGenerator").unwrap();
    for _ in 0..deep {
        let mut r = d.objects.new_record("hkbModifierGenerator").unwrap();
        r.set("generator", last).unwrap();
        r.set("name", "g").unwrap();
        last = d.objects.add(r);
    }
    let mut clips = vec![];
    for n in 0..width {
        let mut r = d.objects.new_record("hkbClipGenerator").unwrap();
        r.set("name", format!("a000_{n:06}")).unwrap();
        r.set("animationName", format!("a000_{n:06}")).unwrap();
        clips.push(sb_havok::Value::from(d.objects.add(r)));
    }
    clips.push(last.into());
    let mut sel = d.objects.new_record("CustomManualSelectorGenerator").unwrap();
    sel.set("generators", clips).unwrap();
    let sel = d.objects.add(sel);
    let root = d.root;
    let mut variant = d.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("name", "T").unwrap();
    variant.set("variant", sel).unwrap();
    d.objects[root].list_mut::<Record>("namedVariants").unwrap().insert(0, variant);
    (d, sel, last)
}

#[test]
fn p1_objects() {
    let (d, sel, last) = time!("make 100000 deep, 100000 wide", large(100_000, 100_000));
    println!("objects {}", d.objects.len());
    for order in [Order::Shown, Order::Declared, Order::Backwards] {
        let n = time!(format!("walk {order:?}"), Walk::new(&d, d.root, order).count());
        println!("  {n}");
    }
    time!("find_all hkbClipGenerator", find_all(&d, d.root, "hkbClipGenerator").len());
    let outline = time!("outline", Outline::new(&d));
    time!("outline children of the root", outline.children(&d, outline.root()).len());
    time!("outline children of the selector", outline.children(&d, &sel.into()).len());
    let (ours, vanilla) = (Arc::new(d.clone()), Arc::new(d.clone()));
    let c = time!("comparison", Comparison::new(ours.clone(), Some(vanilla)));
    time!("status of the root", c.status(&d.root.into()));
    let list = Place::from(sel).field(&d, "generators").unwrap();
    time!("status of the list", c.status(&list));
    drop(ours);
    time!("clone the document", drop(d.clone()));
    let bytes = time!("write", d.write().map(|b| b.len()));
    println!("  {bytes:?}");
    let mut p = Project::new(ProjectId(1), Shared::default());
    let id = time!("open", HavokDocs::open(&mut p, DocKey::new("behavior", "a"), UnsavedRule::Differs, d).unwrap());
    let rename = |p: &Project, name: &str| edit(doc(p, id).document(), |draft| draft.set_field(&last.into(), "name", name).unwrap());
    let e = rename(&p, "1");
    time!("edit alone", p.execute(H, action(id, e)).unwrap());
    let saving = doc(&p, id).shared();
    let e = rename(&p, "2");
    time!("edit while a save holds a copy", p.execute(H, action(id, e)).unwrap());
    let e = rename(&p, "3");
    time!("the edit after it", p.execute(H, action(id, e)).unwrap());
    time!("the save is done (drop)", drop(saving));
    for n in 0..3 {
        let c = time!("comparison made again", Comparison::new(doc(&p, id).shared(), None));
        let e = rename(&p, &format!("c{n}"));
        time!("edit while a comparison is shown", p.execute(H, action(id, e)).unwrap());
        drop(c);
    }
    time!("undo", p.undo(H).unwrap());
}

#[test]
fn p2_drafts() {
    let (d, sel, _) = large(10, 20_000);
    let list = Place::from(sel).field(&d, "generators").unwrap();
    for n in [1000, 4000, 16000, 64000] {
        time!(format!("draft: {n} pushes to one list"), edit(&d, |draft| for _ in 0..n { draft.push(&list, ObjectId(1)).unwrap(); }));
    }
    for n in [1000, 4000, 16000] {
        time!(format!("draft: {n} removes from one list, from the end"), edit(&d, |draft| for i in (0..n).rev() { draft.remove(&list, i).unwrap(); }));
    }
    for n in [1000, 4000, 16000] {
        time!(format!("draft: {n} elements replaced by set_item of records/ptr"), edit(&d, |draft| for i in (0..n).rev() { draft.set_item(&list, i, ObjectId(1)).unwrap(); }));
    }
}

#[test]
fn p3_records() {
    let mut d = document("er", &profile::ER);
    let count = 1_000_000;
    // The smallest record with fields that is in a list of this SDK
    let mut infos = Vec::with_capacity(count);
    let one = d.objects.new_record("hkbVariableInfo").unwrap();
    for _ in 0..count { infos.push(one.clone()); }
    println!("records made, rss {}", rss());
    let mut data = d.objects.new_record("hkbBehaviorGraphData").unwrap();
    data.set("variableInfos", infos).unwrap();
    let id = d.objects.add(data);
    let root = d.root;
    let mut variant = d.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("name", "T").unwrap();
    variant.set("variant", id).unwrap();
    d.objects[root].list_mut::<Record>("namedVariants").unwrap().insert(0, variant);
    let list = Place::from(id).field(&d, "variableInfos").unwrap();
    println!("rss {}", rss());
    let n = time!("walk all", Walk::new(&d, d.root, Order::Shown).count());
    println!("  {n}");
    time!("find_all hkbStateMachine", find_all(&d, d.root, "hkbStateMachine").len());
    time!("outline", Outline::new(&d).len());
    let ours = Arc::new(d);
    let c = time!("comparison", Comparison::new(ours.clone(), Some(ours.clone())));
    time!("status of the list", c.status(&list));
    time!("status of the object", c.status(&id.into()));
    time!("status of one element", c.status(&list.item(500_000)));
    drop(c);
    let d = Arc::try_unwrap(ours).unwrap();
    let mut p = Project::new(ProjectId(1), Shared::default());
    let doc_id = HavokDocs::open(&mut p, DocKey::new("behavior", "a"), UnsavedRule::Differs, d).unwrap();
    let e = edit(doc(&p, doc_id).document(), |draft| draft.remove(&list, 0).unwrap());
    time!("remove the first", p.execute(H, action(doc_id, e)).unwrap());
    time!("undo", p.undo(H).unwrap());
    let saving = doc(&p, doc_id).shared();
    let e = edit(&saving, |draft| draft.remove(&list, 0).unwrap());
    time!("remove the first while a save holds a copy", p.execute(H, action(doc_id, e)).unwrap());
}
