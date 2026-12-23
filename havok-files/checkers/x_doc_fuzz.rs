use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

use ed_havok::doc_model::{is_fixed, item, Draft, Edits, HavokAction, HavokDoc, HavokDocs, Place, Step as At};
use sb_contract::*;
use sb_edit::{DocKey, Edit as _, UnsavedRule};
use sb_havok::reflection::{ArrayShape, Type, TypeKind};
use sb_havok::{profile, Array, HavokDocument, HavokProfile, Items, ObjectId, Record, Value};

const VIEWS: [HistoryId; 3] = [view(0), view(1), view(2)];
const fn view(view: u32) -> HistoryId {
    HistoryId { editor: "behavior", view }
}

struct Random(u64);
impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % end as u64) as usize
    }
}

fn supported(ty: Type<'static>) -> bool {
    match ty.kind() {
        TypeKind::String | TypeKind::Int | TypeKind::Float | TypeKind::Record => !ty.is_double(),
        TypeKind::Array => match ty.array_shape() {
            ArrayShape::Array => ty.inherited_sub_type().is_some_and(supported),
            ArrayShape::Fixed(count) => count <= 40 && ty.inherited_sub_type().is_some_and(supported),
            _ => false,
        },
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tree {
    Leaf(i64),
    Rec(Vec<(&'static str, Tree)>),
    List(Vec<Tree>),
}

fn token(value: &Value) -> i64 {
    match value {
        Value::Int(v) => *v,
        Value::UInt(v) => *v as i64,
        Value::Float(v) => *v as i64,
        Value::String(None) => -1,
        Value::String(Some(text)) => text.parse().unwrap_or(-2),
        other => panic!("{other:?}"),
    }
}

fn fields(record: &Record) -> Vec<(&'static str, Type<'static>, &Value)> {
    let ty = record.ty();
    record
        .fields()
        .filter_map(|(name, value)| {
            let ft = ty.field_type(&ty.fields()[ty.field_index(name)?]);
            supported(ft).then_some((name, ft, value))
        })
        .collect()
}

fn tree(value: &Value) -> Tree {
    match value {
        Value::Record(record) => rec_tree(record),
        Value::Array(array) => {
            Tree::List((0..array.items.len()).map(|n| tree(&item(&array.items, n).unwrap())).collect())
        }
        leaf => Tree::Leaf(token(leaf)),
    }
}

fn rec_tree(record: &Record) -> Tree {
    Tree::Rec(fields(record).into_iter().map(|(name, _, value)| (name, tree(value))).collect())
}

fn list_of(ty: Type<'static>, values: Vec<Value>) -> Value {
    let element = ty.inherited_sub_type().unwrap();
    let mut items = Items::empty(element);
    for value in values {
        match (&mut items, value) {
            (Items::I8(v), x) => v.push(token(&x) as i8),
            (Items::U8(v), x) => v.push(token(&x) as u8),
            (Items::I16(v), x) => v.push(token(&x) as i16),
            (Items::U16(v), x) => v.push(token(&x) as u16),
            (Items::I32(v), x) => v.push(token(&x) as i32),
            (Items::U32(v), x) => v.push(token(&x) as u32),
            (Items::I64(v), x) => v.push(token(&x)),
            (Items::U64(v), x) => v.push(token(&x) as u64),
            (Items::F32(v), Value::Float(x)) => v.push(x),
            (Items::Records(v), Value::Record(x)) => v.push(*x),
            (Items::Values(v), x) => v.push(x),
            other => panic!("{other:?}"),
        }
    }
    Value::Array(Box::new(Array { items, flags: None }))
}

fn generate(ty: Type<'static>, random: &mut Random, depth: usize) -> Value {
    match ty.kind() {
        TypeKind::String => Value::from(&*format!("{}", random.below(1000))),
        TypeKind::Float => Value::Float(random.below(100) as f32),
        TypeKind::Int => match Value::default_of(ty) {
            Value::UInt(_) => Value::UInt(random.below(100) as u64),
            _ => Value::Int(random.below(100) as i64),
        },
        TypeKind::Record => {
            let mut record = Record::new(ty).unwrap();
            let all: Vec<_> = fields(&record).into_iter().map(|(name, ft, _)| (name, ft)).collect();
            for (name, ft) in all {
                if random.below(2) == 0 && depth < 4 {
                    record.set(name, generate(ft, random, depth + 1)).unwrap();
                }
            }
            record.into()
        }
        TypeKind::Array => {
            let count = match ty.array_shape() {
                ArrayShape::Fixed(count) => count,
                _ if depth >= 4 => 0,
                _ => random.below(4),
            };
            let element = ty.inherited_sub_type().unwrap();
            list_of(ty, (0..count).map(|_| generate(element, random, depth + 1)).collect())
        }
        other => panic!("{other:?}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Held {
    Leaf(i64),
    Node(usize),
}

#[derive(Debug, Clone)]
enum Node {
    Rec(Vec<(&'static str, usize)>),
    List { elements: Vec<usize>, ty: Type<'static> },
}

#[derive(Debug, Clone)]
enum Step {
    Set { slot: usize, value: Held, other: Held },
    Add { list: usize, slot: usize, before: Vec<usize> },
    Remove { list: usize, slot: usize },
    Skipped { list: usize, slot: usize },
}

#[derive(Default, Clone)]
struct Model {
    slots: Vec<Held>,
    types: Vec<Option<Type<'static>>>,
    nodes: Vec<Node>,
    roots: Vec<(ObjectId, usize)>,
}

impl Model {
    fn slot(&mut self, ty: Type<'static>, held: Held) -> usize {
        self.slots.push(held);
        self.types.push(Some(ty));
        self.slots.len() - 1
    }

    fn add(&mut self, ty: Type<'static>, value: &Value) -> Held {
        let node = match value {
            Value::Record(record) => return self.add_record(record),
            Value::Array(array) => {
                let element = ty.inherited_sub_type().unwrap();
                let elements = (0..array.items.len())
                    .map(|n| {
                        let held = self.add(element, &item(&array.items, n).unwrap());
                        self.slot(element, held)
                    })
                    .collect();
                Node::List { elements, ty }
            }
            leaf => return Held::Leaf(token(leaf)),
        };
        self.nodes.push(node);
        Held::Node(self.nodes.len() - 1)
    }

    fn add_record(&mut self, record: &Record) -> Held {
        let slots = fields(record)
            .into_iter()
            .map(|(name, ft, value)| {
                let held = self.add(ft, value);
                (name, self.slot(ft, held))
            })
            .collect();
        self.nodes.push(Node::Rec(slots));
        Held::Node(self.nodes.len() - 1)
    }

    fn tree(&self, held: Held) -> Tree {
        match held {
            Held::Leaf(value) => Tree::Leaf(value),
            Held::Node(node) => match &self.nodes[node] {
                Node::Rec(slots) => {
                    Tree::Rec(slots.iter().map(|(name, slot)| (*name, self.tree(self.slots[*slot]))).collect())
                }
                Node::List { elements, .. } => {
                    Tree::List(elements.iter().map(|slot| self.tree(self.slots[*slot])).collect())
                }
            },
        }
    }

    fn trees(&self) -> Vec<Tree> {
        self.roots.iter().map(|(_, node)| self.tree(Held::Node(*node))).collect()
    }

    /// Every slot that the roots lead to, and every list.
    fn reachable(&self) -> (Vec<(Place, usize)>, Vec<(Place, usize)>) {
        let (mut slots, mut lists) = (Vec::new(), Vec::new());
        let mut open: Vec<(Place, Held, Option<Type<'static>>)> =
            self.roots.iter().map(|(id, node)| (Place::from(*id), Held::Node(*node), None)).collect();
        while let Some((place, held, _)) = open.pop() {
            let Held::Node(node) = held else { continue };
            match &self.nodes[node] {
                Node::Rec(fields) => {
                    for (_, slot) in fields {
                        // The index is worked out by whoever has the type
                        slots.push((place.clone(), *slot));
                    }
                }
                Node::List { elements, .. } => {
                    lists.push((place.clone(), node));
                    for (n, slot) in elements.iter().enumerate() {
                        let at = place.item(n);
                        slots.push((at.clone(), *slot));
                        open.push((at, self.slots[*slot], self.types[*slot]));
                    }
                }
            }
        }
        (slots, lists)
    }

    fn run(&mut self, step: Step) -> Step {
        match step {
            Step::Set { slot, value, other } => {
                self.slots[slot] = value;
                Step::Set { slot, value: other, other: value }
            }
            Step::Add { list, slot, before } => {
                let Node::List { elements, .. } = &mut self.nodes[list] else { panic!() };
                let last = before.iter().rev().find_map(|before| elements.iter().position(|e| e == before));
                elements.insert(last.map_or(0, |last| last + 1), slot);
                Step::Remove { list, slot }
            }
            Step::Remove { list, slot } => {
                let Node::List { elements, .. } = &mut self.nodes[list] else { panic!() };
                match elements.iter().position(|e| *e == slot) {
                    Some(index) => {
                        let before = elements[..index].to_vec();
                        elements.remove(index);
                        Step::Add { list, slot, before }
                    }
                    None => Step::Skipped { list, slot },
                }
            }
            Step::Skipped { list, slot } => Step::Remove { list, slot },
        }
    }
}

fn run_all(models: &mut [Model], steps: Vec<(usize, Step)>) -> Vec<(usize, Step)> {
    let mut back: Vec<_> = steps.into_iter().map(|(doc, step)| (doc, models[doc].run(step))).collect();
    back.reverse();
    back
}

/// Every slot with its place in the document, and every list.
fn places(model: &Model, document: &HavokDocument) -> (Vec<(Place, usize)>, Vec<(Place, usize)>) {
    let _ = Model::reachable;
    let (mut slots, mut lists) = (Vec::new(), Vec::new());
    let mut open: Vec<(Place, Type<'static>, usize)> =
        model.roots.iter().map(|(id, node)| (Place::from(*id), document.objects[*id].ty(), *node)).collect();
    while let Some((place, ty, node)) = open.pop() {
        match &model.nodes[node] {
            Node::Rec(fields) => {
                for (name, slot) in fields {
                    let at = place.then(At::Field(ty.field_index(name).unwrap() as u16));
                    if let Held::Node(node) = model.slots[*slot] {
                        open.push((at.clone(), model.types[*slot].unwrap(), node));
                    }
                    slots.push((at, *slot));
                }
            }
            Node::List { elements, .. } => {
                lists.push((place.clone(), node));
                for (n, slot) in elements.iter().enumerate() {
                    let at = place.item(n);
                    if let Held::Node(node) = model.slots[*slot] {
                        open.push((at.clone(), model.types[*slot].unwrap(), node));
                    }
                    slots.push((at, *slot));
                }
            }
        }
    }
    (slots, lists)
}

/// One change of a document, which the model does too.
fn change(draft: &mut Draft, model: &mut Model, random: &mut Random, deep: bool) -> Option<Step> {
    let (slots, lists) = places(model, draft.document());
    let growing: Vec<_> = lists
        .iter()
        .filter(|(_, node)| matches!(&model.nodes[*node], Node::List { ty, .. } if !is_fixed(*ty)))
        .collect();
    let pick = |random: &mut Random, all: Vec<(Place, usize)>| -> Option<(Place, usize)> {
        if all.is_empty() {
            return None;
        }
        // Mostly what is near the root, or mostly what is deep
        let limit = random.below(8) + 1;
        let some: Vec<_> = all.iter().filter(|(place, _)| (place.steps().len() <= limit) != deep).cloned().collect();
        let from = if some.is_empty() { all } else { some };
        Some(from[random.below(from.len())].clone())
    };
    match random.below(8) {
        0 | 1 => {
            let leaves = slots.into_iter().filter(|(_, slot)| matches!(model.slots[*slot], Held::Leaf(_))).collect();
            let (place, slot) = pick(random, leaves)?;
            let value = generate(model.types[slot]?, random, 0);
            let new = Held::Leaf(token(&value));
            draft.set(&place, value).unwrap();
            Some(model.run(Step::Set { slot, value: new, other: model.slots[slot] }))
        }
        2 | 3 => {
            let nodes = slots.into_iter().filter(|(_, slot)| matches!(model.slots[*slot], Held::Node(_))).collect();
            let (place, slot) = pick(random, nodes)?;
            let ty = model.types[slot]?;
            let value = generate(ty, random, 1);
            let new = model.add(ty, &value);
            draft.set(&place, value).unwrap();
            Some(model.run(Step::Set { slot, value: new, other: model.slots[slot] }))
        }
        4 | 5 => {
            let (place, list) = pick(random, growing.into_iter().cloned().collect())?;
            let Node::List { elements, ty } = model.nodes[list].clone() else { panic!() };
            let index = random.below(elements.len() + 1);
            let element = ty.inherited_sub_type()?;
            let value = generate(element, random, 1);
            draft.insert(&place, index, value.clone()).unwrap();
            let held = model.add(element, &value);
            let slot = model.slot(element, held);
            Some(model.run(Step::Add { list, slot, before: elements[..index].to_vec() }))
        }
        _ => {
            let full = growing
                .into_iter()
                .filter(|(_, node)| matches!(&model.nodes[*node], Node::List { elements, .. } if !elements.is_empty()));
            let (place, list) = pick(random, full.cloned().collect())?;
            let Node::List { elements, .. } = &model.nodes[list] else { panic!() };
            let index = random.below(elements.len());
            let slot = elements[index];
            draft.remove(&place, index).unwrap();
            Some(model.run(Step::Remove { list, slot }))
        }
    }
}

fn document(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    static CACHE: std::sync::OnceLock<HavokDocument> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| load(name, profile)).clone()
}

fn load(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/doc_model").join(format!("{name}.hkx"));
    HavokDocument::read(&std::fs::read(path).unwrap(), profile, None).unwrap()
}

struct World {
    project: Project,
    ids: Vec<DocId>,
    models: Vec<Model>,
}

impl World {
    fn new(random: &mut Random, name: &str, profile: &'static HavokProfile, classes: &[&str]) -> Self {
        let mut project = Project::new(ProjectId(1), Shared::default());
        let (mut ids, mut models) = (Vec::new(), Vec::new());
        for n in 0..2 {
            let mut document = document(name, profile);
            let mut model = Model::default();
            for class in classes {
                let ty = document.objects.new_record(class).unwrap().ty();
                let Value::Record(record) = generate(ty, random, 0) else { panic!() };
                let id = document.objects.add(*record);
                let mut variant = document.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
                variant.set("name", "1").unwrap();
                variant.set("variant", id).unwrap();
                let root = document.root;
                document.objects[root].list_mut::<Record>("namedVariants").unwrap().insert(0, variant);
                let Held::Node(node) = model.add_record(&document.objects[id].clone()) else { panic!() };
                model.roots.push((id, node));
            }
            let key = DocKey::new("behavior", format!("file {n}"));
            ids.push(HavokDocs::open(&mut project, key, UnsavedRule::Differs, document).unwrap());
            models.push(model);
        }
        Self { project, ids, models }
    }

    fn doc(&self, n: usize) -> &HavokDoc {
        self.project.parts.get::<HavokDocs>().unwrap().get(self.ids[n]).unwrap()
    }

    fn check(&self, text: &str) {
        for (n, model) in self.models.iter().enumerate() {
            let document = self.doc(n).document();
            let trees: Vec<_> = model.roots.iter().map(|(id, _)| rec_tree(&document.objects[*id])).collect();
            if trees != model.trees() {
                for (a, b) in trees.iter().zip(model.trees()) {
                    if *a != b {
                        println!("rust  {a:?}\nmodel {b:?}");
                    }
                }
                panic!("{text}, document {n}");
            }
        }
    }

    /// An edit of one document, with the way back.
    fn plan(&mut self, n: usize, random: &mut Random) -> Option<(Edits, Vec<(usize, Step)>)> {
        let mut after = self.doc(n).document().clone();
        let mut all: Option<Edits> = None;
        let mut back = Vec::new();
        for index in 0..=random.below(if off(22) { 1 } else { 4 }) {
            let edits = {
                let base = after.clone();
                let doc = self.project.parts.get::<HavokDocs>().unwrap().get(self.ids[n]).unwrap();
                let mut draft = if index == 0 { doc.draft() } else { Draft::new(&base) };
                let deep = random.below(2) == 0;
                match change(&mut draft, &mut self.models[n], random, deep) {
                    Some(step) => back.push((n, step)),
                    None if index == 0 => return None,
                    None => continue,
                }
                draft.finish().unwrap()
            };
            edits.apply_to(&mut after).unwrap();
            match &mut all {
                Some(all) => all.join(edits).unwrap(),
                None => all = Some(edits),
            }
        }
        back.reverse();
        Some((all?, back))
    }
}

struct Flaky(Arc<AtomicBool>);
impl Action for Flaky {
    fn apply(&mut self, _: &mut Project, _: bool) -> Result<Changes> {
        self.undo_it()
    }
    fn undo(&mut self, _: &mut Project) -> Result<Changes> {
        self.undo_it()
    }
    fn describe(&self) -> Description {
        Description::new("flaky")
    }
}
impl Flaky {
    fn undo_it(&self) -> Result<Changes> {
        match self.0.load(Relaxed) {
            true => Err(AppError::internal("flaky")),
            false => Ok(Changes::default()),
        }
    }
}

fn fuzz(rounds: std::ops::Range<u64>, name: &str, profile: &'static HavokProfile, classes: &[&str]) {
    for round in rounds {
        let mut random = Random(88_172_645_463_325_252 ^ (round + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut world = World::new(&mut random, name, profile, classes);
        world.check("start");
        let (mut done, mut undone): ([Vec<_>; 3], [Vec<_>; 3]) = Default::default();
        let fails = Arc::new(AtomicBool::new(false));
        let mut log: Vec<String> = Vec::new();
        for turn in 0..turns() {
            let v = random.below(3);
            let what = [random.below(12)].into_iter().map(|w| if off(w) { 9 } else { w }).next().unwrap();
            let text = match what {
                0..=2 => {
                    if random.below(4) == 0 && !off(20) {
                        fails.store(true, Relaxed);
                        let result = world.project.undo(VIEWS[v]);
                        fails.store(false, Relaxed);
                        if result.is_err() {
                            world.check(&format!("round {round} turn {turn}: failed undo\n{log:#?}"));
                            continue;
                        }
                        if result.unwrap().is_some() {
                            let steps = done[v].pop().unwrap();
                            undone[v].push(run_all(&mut world.models, steps));
                        }
                    } else {
                        let result = world.project.undo(VIEWS[v]);
                        match result {
                            Ok(moved) => assert_eq!(moved.is_some(), !done[v].is_empty()),
                            Err(error) => panic!("round {round} turn {turn} undo {v}: {error:?}\n{log:#?}"),
                        }
                        if let Some(steps) = done[v].pop() {
                            undone[v].push(run_all(&mut world.models, steps));
                        }
                    }
                    format!("undo {v}")
                }
                3..=4 => {
                    fails.store(random.below(4) == 0 && !off(20), Relaxed);
                    let result = world.project.redo(VIEWS[v]);
                    let failed = fails.swap(false, Relaxed);
                    match result {
                        Ok(moved) => {
                            assert_eq!(moved.is_some(), !undone[v].is_empty());
                            if let Some(steps) = undone[v].pop() {
                                done[v].push(run_all(&mut world.models, steps));
                            }
                        }
                        Err(error) if !failed => panic!("round {round} turn {turn} redo {v}: {error:?}\n{log:#?}"),
                        Err(_) => {}
                    }
                    format!("redo {v}")
                }
                5 => {
                    // A live value, taken back by what comes next
                    let models = world.models.clone();
                    if let Some((edits, _)) = world.plan(0, &mut random) {
                        let action = HavokAction::new(Description::new("live"), world.ids[0], edits);
                        world.project.live(VIEWS[v], Box::new(action)).unwrap();
                        world.check(&format!("round {round} turn {turn}: live\n{log:#?}"));
                        world.models = models;
                        world.project.take_back().unwrap();
                    }
                    format!("live {v}")
                }
                6 => {
                    // Something in the group fails
                    let models = world.models.clone();
                    let group = world.group(&mut random, v, &fails, true);
                    assert!(group.is_none());
                    world.models = models;
                    "failed group".to_owned()
                }
                7 | 8 => {
                    if let Some(back) = world.group(&mut random, v, &fails, false) {
                        if back.is_empty() || !back.is_empty() {
                            done[v].push(back);
                            undone[v].clear();
                        }
                    }
                    format!("group {v}")
                }
                _ => {
                    let n = if off(21) { 0 } else { random.below(2) };
                    let Some((edits, mut back)) = world.plan(n, &mut random) else { continue };
                    let text = format!("edit {v} doc {n} {:?}", edits.changes());
                    let mut action = HavokAction::new(Description::new("edit"), world.ids[n], edits);
                    if random.below(3) == 0 && !off(21) {
                        if let Some((edits, other)) = world.plan(1 - n, &mut random) {
                            action = action.and(world.ids[1 - n], edits);
                            back = other.into_iter().chain(back).collect();
                        }
                    }
                    if let Err(error) = world.project.execute(VIEWS[v], Box::new(action)) {
                        panic!("round {round} turn {turn}: {error:?} {text}\n{log:#?}");
                    }
                    done[v].push(back);
                    undone[v].clear();
                    text
                }
            };
            log.push(text);
            world.check(&format!("round {round} turn {turn}\n{log:#?}"));
        }
        // All of it can be written
        for n in 0..2 {
            let _ = world.doc(n).document().write();
        }
    }
}

impl World {
    fn group(&mut self, random: &mut Random, v: usize, fails: &Arc<AtomicBool>, fail: bool) -> Option<Vec<(usize, Step)>> {
        let count = 1 + random.below(3);
        let at = random.below(count + 1);
        let mut back: Vec<(usize, Step)> = Vec::new();
        // The project is lent to the closure, so the plans are made in it
        let mut models = std::mem::take(&mut self.models);
        let ids = self.ids.clone();
        let result = self.project.group(VIEWS[v], Description::new("group"), |project| {
            for index in 0..=count {
                if index == at {
                    project.execute(VIEWS[v], Box::new(Flaky(fails.clone())))?;
                    continue;
                }
                let n = if off(21) { 0 } else { random.below(2) };
                let doc = project.parts.get::<HavokDocs>()?.get(ids[n])?;
                let mut draft = doc.draft();
                let step = change(&mut draft, &mut models[n], random, index % 2 == 0);
                let edits = draft.finish()?;
                let Some(step) = step else { continue };
                back.insert(0, (n, step));
                project.execute(VIEWS[v], Box::new(HavokAction::new(Description::new("part"), ids[n], edits)))?;
            }
            match fail {
                true => Err(AppError::internal("group")),
                false => Ok(()),
            }
        });
        self.models = models;
        result.is_ok().then_some(back)
    }
}

const ER_CLASSES: &[&str] = &[
    "hkxNode",
    "hclStateDependencyGraph",
    "hclStateTransition",
    "hkbStateMachine::TransitionInfoArray",
    "hkbBehaviorGraphStringData",
    "hkpVehicleFrictionDescription",
];

fn threads(count: u64, name: &'static str, profile: &'static HavokProfile, classes: &'static [&'static str]) {
    std::thread::scope(|scope| {
        for part in 0..3 {
            scope.spawn(move || fuzz(part * count..(part + 1) * count, name, profile, classes));
        }
    });
}

fn rounds() -> u64 {
    std::env::var("ROUNDS").ok().and_then(|text| text.parse().ok()).unwrap_or(100)
}

#[test]
fn x_nested_er() {
    threads(rounds(), "er", &profile::ER, ER_CLASSES);
}

#[test]
fn x_nested_ds3() {
    threads(rounds(), "ds3", &profile::DS3, &["hkbRadialSelectorGenerator", "hkbStateMachine::TransitionInfoArray"]);
}

fn off(feature: usize) -> bool {
    static OFF: std::sync::LazyLock<Vec<usize>> = std::sync::LazyLock::new(|| {
        std::env::var("OFF").unwrap_or_default().split(',').filter_map(|n| n.parse().ok()).collect()
    });
    OFF.contains(&feature)
}

fn turns() -> usize {
    std::env::var("TURNS").ok().and_then(|text| text.parse().ok()).unwrap_or(50)
}

const SDT_CLASSES: &[&str] = &["hkxNode", "hclStateDependencyGraph"];

/// Goes on after a failure and shows the one with the fewest changes.
#[test]
fn x_shortest() {
    std::panic::set_hook(Box::new(|_| ()));
    let best: std::sync::Mutex<Option<(usize, String)>> = std::sync::Mutex::new(None);
    let count = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for part in 0..2u64 {
            let (best, count) = (&best, &count);
            scope.spawn(move || {
                for round in part * rounds()..(part + 1) * rounds() {
                    let run = std::panic::catch_unwind(|| match std::env::var("GAME").as_deref() { Ok("ds3") => fuzz(round..round + 1, "ds3", &profile::DS3, &["hkbRadialSelectorGenerator"]), _ => fuzz(round..round + 1, "er", &profile::ER, SDT_CLASSES) });
                    let Err(error) = run else { continue };
                    count.fetch_add(1, Relaxed);
                    let text = error.downcast_ref::<String>().cloned().unwrap_or_else(|| "?".to_owned());
                    let mut best = best.lock().unwrap();
                    let size = text.matches("object: ObjectId").count() * 1000 + text.len() / 10;
                    if best.as_ref().is_none_or(|(least, _)| size < *least) {
                        *best = Some((size, text));
                    }
                }
            });
        }
    });
    let best = best.into_inner().unwrap();
    println!("{} of {} failed", count.load(Relaxed), rounds() * 2);
    if let Some((_, text)) = best {
        println!("{text}");
        std::process::exit(1);
    }
}

#[test]
fn x_classes() {
    let registry = profile::SDT.registry();
    for ty in registry.types().filter(|t| t.kind() == TypeKind::Record && t.is_a("hkReferencedObject")) {
        for field in ty.fields() {
            let ft = ty.field_type(field);
            let Some(a) = ft.inherited_sub_type().filter(|_| supported(ft)) else { continue };
            let nested: Vec<_> = match a.kind() {
                TypeKind::Record => a.fields().iter().filter(|f| { let t = a.field_type(f); supported(t) && matches!(t.kind(), TypeKind::Array | TypeKind::Record) }).map(|f| f.name.to_string()).collect(),
                TypeKind::Array => vec!["[]".into()],
                _ => continue,
            };
            if !nested.is_empty() { println!("{} .{} [{}] {:?} {:?}", ty.identity, field.name, a.identity, ft.array_shape(), nested); }
        }
    }
}
