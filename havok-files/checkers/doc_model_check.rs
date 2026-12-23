//! Compared with what the C# app does with the same files (tauri/parity-app, HavokDocModel).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use ed_havok::doc_model::{
    class_of, find_all, Comparison, Draft, FileAliases, HavokAction, HavokDoc, HavokDocs, HavokMeta, Objects, Order,
    Outline, Place, Step, Walk,
};
use sb_contract::{Description, DocId, ErrorCode, HistoryId, Project, ProjectId, ProjectType, Shared, VanillaStatus};
use sb_edit::testing::assert_undo;
use sb_edit::{DocKey, Edit as _, UnsavedRule};
use sb_havok::reflection::TypeKind;
use sb_havok::{profile, HavokDocument, HavokProfile, Value};
use sb_io::Vector4;
use sb_settings::Assets;

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(&std::env::var("CHECK_DIR").unwrap()).join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn json<T: serde::de::DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fixture(name)).expect("a fixture")
}

fn hash(text: &str) -> String {
    hash_of(text.as_bytes())
}

fn hash_of(data: &[u8]) -> String {
    let hash = data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619));
    format!("{hash:08x}")
}

const PROFILES: [(&str, &HavokProfile); 12] = [
    ("des", &profile::DES),
    ("des_51", &profile::DES_51),
    ("ds1", &profile::DS1),
    ("ds2", &profile::DS2),
    ("ds3", &profile::DS3),
    ("bb", &profile::BB),
    ("ds1r", &profile::DS1R),
    ("sdt", &profile::SDT),
    ("er", &profile::ER),
    ("nr", &profile::NR),
    ("db_nt", &profile::DB_NT),
    ("ac6", &profile::AC6),
];

/// Empty classes that C# leaves out for DS3 and BB, because a namespace has the same name.
const WITHOUT_CLASS: [&str; 3] = ["hkaiHierarchyUtils", "hkaiPathfindingUtil", "hkaiVolumePathfindingUtil"];

#[test]
fn names_and_orders_of_all_classes() {
    let expected: BTreeMap<String, String> = json("classes.json");
    for (name, profile) in PROFILES {
        let records = profile.registry().types().filter(|ty| ty.kind() == TypeKind::Record);
        let records = records.filter(|ty| !["ds3", "bb"].contains(&name) || !WITHOUT_CLASS.contains(&&*ty.identity));
        let mut wrong = Vec::new();
        let mut expected = expected[name].as_bytes().chunks(8);
        for ty in records {
            let class = class_of(ty);
            let names = |fields: &[usize]| fields.iter().map(|f| class.field_name(*f)).collect::<Vec<_>>().join(",");
            let text =
                format!("{}|{}|{}|{}", ty.identity, class.full_name, names(&class.fields), names(&class.declared));
            if expected.next() != Some(hash(&text).as_bytes()) {
                wrong.push(text);
            }
        }
        assert!(
            wrong.is_empty() && expected.next().is_none(),
            "{name}, {}: {:#?}",
            wrong.len(),
            &wrong[..wrong.len().min(5)]
        );
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Found {
    tree: Tree,
    outline: Vec<String>,
    compared: Vec<String>,
    edits: Vec<Edit>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Tree {
    objects: Vec<String>,
    declared: String,
    found: BTreeMap<String, String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edit {
    steps: Vec<Vec<serde_json::Value>>,
    hash: String,
}

/// The files with random objects.
fn files() -> Vec<(String, &'static HavokProfile)> {
    let mut names: Vec<String> = std::fs::read_dir(std::env::var("CHECK_DIR").unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names.into_iter().filter_map(|n| n.strip_suffix(".json").map(str::to_owned)).filter_map(|n| {
        let (game, _) = n.rsplit_once('_')?;
        PROFILES.iter().find(|(g, _)| *g == game).map(|(_, p)| (n.clone(), *p))
    }).collect()
}

fn each(check: impl Fn(&str, &'static HavokProfile)) {
    let mut failed = 0;
    let files = files();
    for (name, profile) in &files {
        let run = std::panic::AssertUnwindSafe(|| check(name, profile));
        if std::panic::catch_unwind(run).is_err() { failed += 1; println!("FAILED {name}"); }
    }
    println!("{failed} of {} failed", files.len());
    assert_eq!(failed, 0);
}

fn document(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    HavokDocument::read(&fixture(&format!("{name}.hkx")), profile, None).expect("a file that C# wrote")
}

/// All objects in the order that the app finds them, which is how the fixtures number them.
struct Numbered {
    places: Vec<Place>,
    numbers: HashMap<Place, usize>,
}

impl Numbered {
    fn new(document: &HavokDocument) -> Self {
        let places: Vec<_> = Walk::new(document, document.root, Order::Shown).map(|(place, _)| place).collect();
        let numbers = places.iter().cloned().enumerate().map(|(number, place)| (place, number)).collect();
        Self { places, numbers }
    }

    fn list(&self, places: impl IntoIterator<Item = Place>) -> String {
        places.into_iter().map(|place| self.numbers[&place].to_string()).collect::<Vec<_>>().join(",")
    }
}

#[test]
fn trees_and_searches() {
    each(|name, profile| {
        let expected: Found = json(&format!("{name}.json"));
        let document = document(name, profile);
        let numbered = Numbered::new(&document);
        let objects = numbered.places.iter().map(|place| {
            let class = class_of(place.record(&document).unwrap().ty());
            let fields = class.fields.iter().map(|field| place.then(Step::Field(*field as u16)));
            let below = fields.flat_map(|field| match field.items(&document) {
                Some(items) => (0..items.len()).filter_map(|n| field.item(n).target(&document)).collect(),
                None => Vec::from_iter(field.target(&document)),
            });
            format!("{}:{}", class.name, numbered.list(below))
        });
        assert_eq!(objects.collect::<Vec<_>>(), expected.tree.objects, "{name}");
        let declared = Walk::new(&document, document.root, Order::Declared).map(|(place, _)| place);
        assert_eq!(numbered.list(declared), expected.tree.declared, "{name}");
        for (class, expected) in &expected.tree.found {
            let identity = match &**class {
                "StateInfo" | "TransitionInfo" => format!("hkbStateMachine::{class}"),
                "NamedVariant" => format!("hkRootLevelContainer::{class}"),
                _ => class.clone(),
            };
            assert_eq!(&numbered.list(find_all(&document, document.root, &identity)), expected, "{name} {class}");
        }
    });
}

#[test]
fn outlines() {
    each(|name, profile| {
        let expected: Found = json(&format!("{name}.json"));
        let document = document(name, profile);
        let numbered = Numbered::new(&document);
        let outline = Outline::new(&document);
        let nodes = numbered.places.iter().filter(|place| outline.contains(place)).map(|place| {
            let children = numbered.list(outline.children(&document, place));
            format!("{} {}: {children}", numbered.numbers[place], outline.label(&document, place))
        });
        assert_eq!(nodes.collect::<Vec<_>>(), expected.outline, "{name}");
        assert_eq!(outline.len(), expected.outline.len(), "{name}");
    });
}

#[test]
fn comparisons_with_the_games_file() {
    each(|name, profile| {
        let expected: Found = json(&format!("{name}.json"));
        let (ours, vanilla) = (document(name, profile), document(&format!("{name}_vanilla"), profile));
        let numbered = Numbered::new(&ours);
        let comparison = Comparison::new(Arc::new(ours.clone()), Some(Arc::new(vanilla)));
        let status = |place: &Place| format!("{:?}", comparison.status(place)).remove(0);
        let statuses = numbered.places.iter().map(|place| {
            let mut text = format!("{} ", status(place));
            for field in &class_of(place.record(&ours).unwrap().ty()).fields {
                let field = place.then(Step::Field(*field as u16));
                text.push(status(&field));
                if let Some(items) = field.items(&ours) {
                    text += &format!("[{}]", (0..items.len()).map(|n| status(&field.item(n))).collect::<String>());
                }
            }
            text
        });
        let statuses: Vec<_> = statuses.collect();
        for (number, (ours, expected)) in statuses.iter().zip(&expected.compared).enumerate() {
            assert_eq!(ours, expected, "{name} {number} {}", expected.len());
        }
        assert_eq!(statuses.len(), expected.compared.len(), "{name}");
        let same = Comparison::new(Arc::new(ours.clone()), Some(Arc::new(ours.clone())));
        assert!(numbered.places.iter().all(|place| same.status(place) == VanillaStatus::Unchanged), "{name}");
        let alone = Comparison::new(Arc::new(ours), None);
        assert!(numbered.places.iter().all(|place| alone.status(place) == VanillaStatus::Added), "{name}");
    });
}

const HISTORY: HistoryId = HistoryId { editor: "behavior", view: 0 };

fn open(project: &mut Project, name: &str, document: HavokDocument) -> DocId {
    HavokDocs::open(project, DocKey::new("behavior", name), UnsavedRule::Differs, document).unwrap()
}

fn doc(project: &Project, id: DocId) -> &HavokDoc {
    project.parts.get::<HavokDocs>().unwrap().get(id).unwrap()
}

fn draft_value(draft: &mut Draft, numbered: &Numbered, json: &serde_json::Value) -> Value {
    if json == "null" {
        return Value::Pointer(None);
    }
    let (kind, value) = json.as_object().unwrap().iter().next().unwrap();
    match &**kind {
        "Ref" => match numbered.places[value.as_u64().unwrap() as usize].as_object() { Some(id) => id.into(), None => panic!("REF TO A STORED RECORD") },
        "New" => {
            let record = draft.record(value.as_str().unwrap()).unwrap();
            draft.add(record).into()
        }
        "Record" => draft.record(value.as_str().unwrap()).unwrap().into(),
        "Vector" => {
            let parts: Vec<f32> = value.as_str().unwrap().split(',').map(|part| part.parse().unwrap()).collect();
            Vector4 { x: parts[0], y: parts[1], z: parts[2], w: parts[3] }.into()
        }
        "Int" => value.as_i64().unwrap().into(),
        "Bool" => value.as_bool().unwrap().into(),
        "Float" => (value.as_f64().unwrap() as f32).into(),
        "String" => value.as_str().into(),
        _ => panic!("{json}"),
    }
}

fn edits_of(document: &HavokDocument, numbered: &Numbered, edit: &Edit) -> ed_havok::doc_model::Edits {
            let mut draft = Draft::new(document);
            for step in &edit.steps {
                let place = &numbered.places[step[1].as_u64().unwrap() as usize];
                let index = |n: usize| step[n].as_u64().unwrap() as usize;
                let field = place.field(document, step[2].as_str().unwrap()).unwrap();
                match step[0].as_str().unwrap() {
                    "set" => {
                        let value = draft_value(&mut draft, numbered, &step[3]);
                        draft.set(&field, value).unwrap();
                    }
                    "item" => {
                        let value = draft_value(&mut draft, numbered, &step[4]);
                        draft.set_item(&field, index(3), value).unwrap();
                    }
                    "insert" => {
                        let value = draft_value(&mut draft, numbered, &step[4]);
                        draft.insert(&field, index(3), value).unwrap();
                    }
                    "remove" => draft.remove(&field, index(3)).unwrap(),
                    kind => panic!("{kind}"),
                }
            }
             draft.finish().unwrap()
}

#[test]
fn edits_and_undo() {
    each(|name, profile| {
        let expected: Found = json(&format!("{name}.json"));
        let document = document(name, profile);
        let numbered = Numbered::new(&document);
        for (number, edit) in expected.edits.iter().enumerate() {
            let stored = |json: &serde_json::Value| json.get("Ref").and_then(|r| r.as_u64()).is_some_and(|r| numbered.places[r as usize].as_object().is_none());
            if edit.steps.iter().flatten().any(stored) { println!("skipped {name} {number}"); continue; }
            let edits = edits_of(&document, &numbered, edit);
            let mut copy = document.clone();
            edits.apply_to(&mut copy).unwrap();
            assert_eq!(hash_of(&copy.write().unwrap()), edit.hash, "{name} {number}");

            if edit.hash == hash_of(&fixture(&format!("{name}.hkx"))) {
                // The new value was the old one
                continue;
            }
            let mut project = Project::new(ProjectId(1), Shared::default());
            let id = open(&mut project, name, document.clone());
            let action = HavokAction::new(Description::new("Edit"), id, edits);
            assert_undo(&mut project, HISTORY, Box::new(action), |project| {
                let bytes = doc(project, id).document().write().unwrap();
                hash_of(&bytes)
            });
            assert_eq!(hash_of(&doc(&project, id).document().write().unwrap()), edit.hash, "{name} {number}");
        }
    });
}

#[test]
fn descriptions_of_classes() {
    let expected: BTreeMap<String, String> = json("descriptions.json");
    let (meta, problems) = HavokMeta::load(&Assets::path("HAVOK"));
    assert!(problems.is_empty(), "{problems:?}");
    for (name, profile) in PROFILES {
        let game = match name {
            "des_51" => ProjectType::DES,
            _ => name.to_uppercase().parse().unwrap(),
        };
        let mut hashes = String::new();
        for ty in profile.registry().types().filter(|ty| ty.kind() == TypeKind::Record) {
            if ["ds3", "bb"].contains(&name) && WITHOUT_CLASS.contains(&&*ty.identity) {
                continue;
            }
            let Some(meta) = meta.class(profile.sdk, class_of(ty)) else { continue };
            let flag = |flag: bool| if flag { "True" } else { "False" };
            let fields = meta.fields.iter().map(|field| {
                // As C# finds it, when a class describes one twice
                let first = meta.field(&field.field).unwrap();
                let role = first.index_role().map_or("None".to_owned(), |role| format!("{role:?}"));
                [
                    &*field.field,
                    &field.name,
                    &field.description,
                    &field.param_ref,
                    flag(field.clip_generator_flags),
                    flag(field.animation_internal_id),
                    flag(field.animation_name),
                    flag(field.animation_id),
                    flag(first.is_raw_data),
                    &role,
                    flag(first.is_in(game)),
                ]
                .join("|")
            });
            let fields = fields.collect::<Vec<_>>().join("\n");
            let bindings = flag(meta.support_variable_bindings);
            hashes += &hash(&format!("{}|{}|{}|{bindings}\n{fields}", ty.identity, meta.class, meta.name_field));
        }
        assert_eq!(hashes, expected[name], "{name}");
    }
}

#[test]
fn aliases_of_the_app() {
    let folder = Assets::path("HAVOK/Aliases");
    let mut count = 0;
    for game in ["DS3", "ER"] {
        for file in std::fs::read_dir(folder.join(game)).unwrap() {
            let data = std::fs::read(file.unwrap().path()).unwrap();
            let aliases = FileAliases::read(&data).unwrap();
            let first = &aliases.aliases[0];
            assert!(!aliases.path.is_empty() && aliases.name(&first.id).is_some());
            assert_eq!(FileAliases::read(aliases.write().unwrap().as_bytes()).unwrap(), aliases);
            count += 1;
        }
    }
    assert!(count > 1);
}

#[test]
fn places_as_text() {
    let document = document("ds3", &profile::DS3);
    let mut count = 0;
    for (place, record) in Walk::new(&document, document.root, Order::Shown) {
        for field in 0..record.ty().fields().len() {
            let field = place.then(Step::Field(field as u16));
            let items = field.items(&document).map_or(0, sb_havok::Items::len);
            for place in std::iter::once(field.clone()).chain((0..items).map(|index| field.item(index))) {
                if !place.exists(&document) {
                    continue;
                }
                let path = place.path(&document).unwrap();
                assert_eq!(Place::parse(&document, place.object, &path), Some(place.clone()), "{path}");
                assert_eq!(place.value(&document).is_some(), place.exists(&document));
                count += 1;
            }
        }
    }
    assert!(count > 1000);
    let root = document.root;
    let name = Place::parse(&document, root, "m_namedVariants[1].m_name").unwrap();
    assert_eq!(name.path(&document).unwrap(), "m_namedVariants[1].m_name");
    assert_eq!(Place::parse(&document, root, ""), Some(root.into()));
    for wrong in
        ["m_none", "m_namedVariants[99]", "m_namedVariants[1", "m_namedVariants.m_name", "m_namedVariants[1].m_x", "."]
    {
        assert_eq!(Place::parse(&document, root, wrong), None, "{wrong}");
    }
}

/// The names of the root's variants.
fn variants(document: &HavokDocument) -> Vec<String> {
    let variants = document.root().list::<sb_havok::Record>("namedVariants").unwrap();
    variants.iter().map(|variant| variant.str("name").unwrap().unwrap_or_default().to_owned()).collect()
}

#[test]
fn one_step_for_several_files() {
    let (er, ds3) = (document("er", &profile::ER), document("ds3", &profile::DS3));
    let mut project = Project::new(ProjectId(1), Shared::default());
    let ids = [("er", &er), ("ds3", &ds3)].map(|(name, document)| open(&mut project, name, document.clone()));
    let edit = |document: &HavokDocument| {
        let mut draft = Draft::new(document);
        let machine = draft.record("hkbStateMachine").unwrap();
        let machine = draft.add(machine);
        draft.set_field(&machine.into(), "m_name", "New").unwrap();
        let root = Place::from(document.root);
        let list = root.field(document, "namedVariants").unwrap();
        let mut variant = draft.record("hkRootLevelContainer::NamedVariant").unwrap();
        variant.set("name", "Added").unwrap();
        variant.set("variant", machine).unwrap();
        draft.insert(&list, 1, variant).unwrap();
        // The second one from before, which is the third now
        draft.set_field(&list.item(1), "name", "Renamed").unwrap();
        (draft.finish().unwrap(), machine)
    };
    let ((first, machine), (second, _)) = (edit(&er), edit(&ds3));
    let action = |second| {
        let action = HavokAction::new(Description::new("Add"), ids[0], first.clone()).and(ids[1], second);
        Box::new(action.reveal("behavior", 0, vec![(ids[0], machine)]))
    };
    let state = |project: &Project| ids.map(|id| variants(doc(project, id).document()));
    let before = state(&project);
    let structure = doc(&project, ids[0]).structure();
    let reports = assert_undo(&mut project, HISTORY, action(second.clone()), state);
    assert_eq!(reports.applied.docs, ids);
    let after = state(&project);
    assert_eq!((&*after[0][1], &*after[0][2], after[0].len()), ("Added", "Renamed", before[0].len() + 1));
    assert_eq!(after[0][3..], before[0][2..]);
    assert!(doc(&project, ids[0]).structure() > structure);

    let new = reports.applied.reveal.unwrap().objects[0];
    let docs = project.parts.get::<HavokDocs>().unwrap();
    let (found, object) = docs.find(new).unwrap();
    assert_eq!((found.id, object), (ids[0], machine));
    assert_eq!(found.document().objects[object].str("name").unwrap(), Some("New"));
    assert_eq!(found.uid(object), new);

    // The files have other objects now
    let error = project.execute(HISTORY, action(second)).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);

    // The second file can't be changed, so the first isn't either
    let mut draft = Draft::new(doc(&project, ids[0]).document());
    draft.set_field(&machine.into(), "name", "Other").unwrap();
    let first = draft.finish().unwrap();
    let mut draft = Draft::new(doc(&project, ids[1]).document());
    let field = Place::from(ds3.root).field(&ds3, "namedVariants").unwrap().item(0).field(&ds3, "name").unwrap();
    draft.set(&field, 5).unwrap();
    let second = draft.finish().unwrap();
    let action = HavokAction::new(Description::new("Edit"), ids[0], first).and(ids[1], second);
    assert!(project.execute(HISTORY, Box::new(action)).is_err());
    assert_eq!(state(&project), after);
    assert_eq!(doc(&project, ids[0]).document().objects[machine].str("name").unwrap(), Some("New"));

    HavokDocs::close(&mut project, ids[0]).unwrap().unwrap();
    assert!(HavokDocs::close(&mut project, ids[0]).unwrap().is_none());
    assert!(project.parts.get::<HavokDocs>().unwrap().find(new).is_none());
    assert!(project.undo(HISTORY).unwrap().is_none());
}

#[test]
fn wrong_edits_change_nothing() {
    let document = document("er", &profile::ER);
    let root = Place::from(document.root);
    let list = root.field(&document, "namedVariants").unwrap();
    let variant = list.item(0).field(&document, "variant").unwrap();
    let graph = variant.target(&document).unwrap();
    let generator = graph.field(&document, "rootGenerator").unwrap();
    let mut draft = Draft::new(&document);
    let data = draft.record("hkbBehaviorGraphData").unwrap();
    let data = draft.add(data);
    // A place of a new object is the place now
    draft.push_field(&data.into(), "variableInfos", draft.record("hkbVariableInfo").unwrap()).unwrap();
    assert_eq!(draft.object(data).unwrap().items("variableInfos").unwrap().len(), 1);
    draft.set(&generator, data).unwrap();
    let mut copy = document.clone();
    let error = draft.finish().unwrap().apply_to(&mut copy).unwrap_err();
    assert!(error.message.contains("hkbBehaviorGraphData") && error.message.contains("hkbGenerator"), "{error}");
    assert_eq!(copy.write().unwrap(), document.write().unwrap());

    let mut draft = Draft::new(&document);
    draft.set(&generator, sb_havok::ObjectId(99_999)).unwrap();
    assert!(draft.finish().unwrap().apply_to(&mut copy).is_err());
    let mut draft = Draft::new(&document);
    let mut wrong = draft.record("hkbBehaviorGraph").unwrap();
    wrong.set("data", sb_havok::ObjectId(99_999)).unwrap();
    draft.add(wrong);
    assert!(draft.finish().is_err());
    let mut draft = Draft::new(&document);
    assert!(draft.remove(&list, 50).is_err());
    assert!(draft.set_field(&root, "none", 1).is_err());
    assert!(draft.insert(&list, 0, 1).is_ok(), "only the document knows");
    assert!(draft.finish().unwrap().apply_to(&mut copy).is_err());

    // Two edits, the second made for what the first one leaves
    let mut draft = Draft::new(&document);
    draft.remove(&list, 0).unwrap();
    draft.set_field(&list.item(0), "name", "Gone already").unwrap();
    let mut edits = draft.finish().unwrap();
    edits.apply_to(&mut copy).unwrap();
    let mut draft = Draft::new(&copy);
    draft.set_field(&list.item(0), "name", "First").unwrap();
    edits.join(draft.finish().unwrap()).unwrap();
    let mut both = document.clone();
    edits.apply_to(&mut both).unwrap();
    assert_eq!(variants(&both)[0], "First");
    assert_eq!(variants(&both).len(), variants(&document).len() - 1);
}

#[test]
fn chains() {
    let expected: BTreeMap<String, BTreeMap<String, Option<String>>> = json("chains.json");
    let mut wrong = 0;
    for (name, profile) in PROFILES {
        for ty in profile.registry().types().filter(|ty| ty.kind() == TypeKind::Record) {
            let Some(Some(theirs)) = expected[name].get(&*ty.identity) else { continue };
            let ours = std::iter::successors(Some(ty), |ty| ty.parent()).map(|ty| class_of(ty).name.to_string());
            let ours = ours.collect::<Vec<_>>().join(",");
            if &ours != theirs {
                wrong += 1;
                println!("{name} {}: C# {theirs} Rust {ours}", ty.identity);
            }
        }
    }
    println!("{wrong} wrong");
}

fn lines(document: &HavokDocument) -> Vec<String> {
    let numbered = Numbered::new(document);
    numbered.places.iter().map(|place| {
        let record = place.record(document).unwrap();
        let fields = record.fields().map(|(name, value)| {
            let text = format!("{value:?}");
            let text = match value { Value::Record(_) | Value::Array(_) if text.len() > 200 => format!("#{}", hash(&text)), Value::Pointer(Some(id)) => format!("-> {:?}", numbered.numbers.get(&Place::from(*id))), _ => text };
            format!("{name}={text}")
        }).collect::<Vec<_>>().join(", ");
        format!("{} {}: {fields}", numbered.numbers[place], record.ty())
    }).collect()
}

#[test]
fn difference() {
    let Ok(which) = std::env::var("CHECK_ONE") else { return };
    let (name, number) = which.rsplit_once(':').unwrap();
    let game = name.rsplit_once('_').unwrap().0;
    let profile = PROFILES.iter().find(|(g, _)| *g == game).unwrap().1;
    let expected: Found = json(&format!("{name}.json"));
    let document = document(name, profile);
    let numbered = Numbered::new(&document);
    let edits = edits_of(&document, &numbered, &expected.edits[number.parse::<usize>().unwrap()]);
    let mut copy = document.clone();
    edits.apply_to(&mut copy).unwrap();
    let ours = copy.write().unwrap();
    let theirs = fixture(&format!("{name}_edit{number}.hkx"));
    std::fs::write(Path::new(&std::env::var("CHECK_DIR").unwrap()).join(format!("{name}_edit{number}_rust.hkx")), &ours).unwrap();
    println!("bytes {} {} first difference {:?}", ours.len(), theirs.len(), ours.iter().zip(&theirs).position(|(a, b)| a != b));
    let (a, b) = (lines(&copy), lines(&HavokDocument::read(&theirs, profile, None).unwrap()));
    println!("objects {} {}", a.len(), b.len());
    let before = lines(&document);
    for n in std::env::var("CHECK_SHOW").unwrap_or_default().split(',').filter_map(|n| n.parse::<usize>().ok()) {
        println!("BEFORE {}\nRUST {}\nC# {}", before[n], a[n], b[n]);
    }
    for (a, b) in a.iter().zip(&b).filter(|(a, b)| a != b).take(5) {
        println!("RUST {a}\nC#   {b}\n");
    }
}

fn fixture_file(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/doc_model").join(name);
    HavokDocument::read(&std::fs::read(path).unwrap(), profile, None).unwrap()
}

/// A: two views, one document.
#[test]
fn proof_two_views() {
    let other = HistoryId { editor: "behavior", view: 1 };
    let document = fixture_file("er.hkx", &profile::ER);
    let mut project = Project::new(ProjectId(1), Shared::default());
    let id = open(&mut project, "er", document.clone());
    let list = |d: &HavokDocument| Place::from(d.root).field(d, "namedVariants").unwrap();
    // make three entries
    let mut draft = Draft::new(&document);
    let at = list(&document);
    let count = draft.len(&at).unwrap();
    for n in count..3 {
        let record = draft.record("hkRootLevelContainer::NamedVariant").unwrap();
        draft.insert(&at, n, record).unwrap();
    }
    let edits = draft.finish().unwrap();
    if !edits.is_empty() { project.execute(HISTORY, Box::new(HavokAction::new(Description::new("Add"), id, edits))).unwrap(); }
    for n in 0..3 {
        let now = doc(&project, id).document().clone();
        let mut draft = Draft::new(&now);
        draft.set_field(&list(&now).item(n), "name", format!("N{n}")).unwrap();
        let edits = draft.finish().unwrap();
        project.execute(HISTORY, Box::new(HavokAction::new(Description::new("Name"), id, edits))).unwrap();
    }
    println!("A start        {:?}", variants(doc(&project, id).document()));
    let now = doc(&project, id).document().clone();
    let mut draft = Draft::new(&now);
    draft.set_field(&list(&now).item(1), "name", "X").unwrap();
    let edits = draft.finish().unwrap();
    project.execute(HISTORY, Box::new(HavokAction::new(Description::new("X"), id, edits))).unwrap();
    println!("A view 0 [1]=X {:?}", variants(doc(&project, id).document()));
    let now = doc(&project, id).document().clone();
    let mut draft = Draft::new(&now);
    draft.remove(&list(&now), 0).unwrap();
    let edits = draft.finish().unwrap();
    project.execute(other, Box::new(HavokAction::new(Description::new("Remove"), id, edits))).unwrap();
    println!("A view 1 rm[0] {:?}", variants(doc(&project, id).document()));
    let undone = project.undo(HISTORY);
    println!("A undo view 0  {:?} ok={}", variants(doc(&project, id).document()), undone.is_ok());
}

/// B: the shipped aliases, read and written.
#[test]
fn proof_aliases() {
    for game in ["DS3", "ER"] {
        let path = Assets::path("HAVOK/Aliases").join(game).join("Behavior-c0000-c0000.json");
        let data = std::fs::read(&path).unwrap();
        let text = String::from_utf8(data.clone()).unwrap();
        let text = text.trim_start_matches('\u{feff}').to_owned();
        let ours = FileAliases::read(&data).unwrap().write().unwrap();
        let a: Vec<_> = text.lines().collect();
        let b: Vec<_> = ours.lines().collect();
        let differ: Vec<_> = a.iter().zip(&b).filter(|(a, b)| a != b).collect();
        println!("B {game} same={} lines {}/{} differ {}", text == ours, a.len(), b.len(), differ.len());
        for (a, b) in differ.iter().take(3) { println!("B   {a}\nB   {b}"); }
    }
}

/// G: one value in a compound step; H: null in the JSON.
#[test]
fn proof_small() {
    let document = fixture_file("er.hkx", &profile::ER);
    let mut project = Project::new(ProjectId(1), Shared::default());
    let id = open(&mut project, "er", document.clone());
    let mut draft = Draft::new(&document);
    let at = Place::from(document.root).field(&document, "namedVariants").unwrap().item(0);
    draft.set_field(&at, "name", "One").unwrap();
    let before = (doc(&project, id).changes(), doc(&project, id).structure());
    let edits = draft.finish().unwrap();
    project.execute(HISTORY, Box::new(HavokAction::new(Description::new("One"), id, edits))).unwrap();
    println!("G {before:?} -> {:?}", (doc(&project, id).changes(), doc(&project, id).structure()));
    for text in [r#"{"Name":"c0000","List":[{"ID":"1","Name":null}]}"#, r#"{"Name":null,"List":[{"ID":"1","Name":"a"}]}"#, r#"{"List":[{"ID":"1"}]}"#, r#"{"Name":"c0000","List":null}"#] {
        println!("H {text}: {:?}", FileAliases::read(text.as_bytes()).map(|a| a.write().unwrap()).map_err(|e| e.to_string()));
    }
}

/// F: lists of lists of records against their own copy. H: null. C: one step that removes several elements.
#[test]
fn proof_more() {
    let document = fixture_file("er.hkx", &profile::ER);
    let mut draft = Draft::new(&document);
    let transition = draft.record("hclStateTransition").unwrap();
    let ty = transition.ty();
    println!("F fields {:?}", transition.fields().map(|(n, v)| format!("{n}={v:?}")).collect::<Vec<_>>());
    let field = ty.fields().iter().find(|f| f.name.contains("simClothTransitionConstraints")).expect("the field");
    let outer = ty.field_type(field);
    let inner = outer.inherited_sub_type().unwrap();
    let handle = inner.inherited_sub_type().unwrap();
    println!("F {outer} / {inner} / {handle}");
    let id = draft.add(transition);
    let list = Place::from(id).field(&draft, "simClothTransitionConstraints").unwrap();
    draft.push(&list, ed_havok_default(inner)).unwrap();
    let record = draft.record(&handle.identity).or_else(|_| draft.record("hkHandle")).map(Value::from);
    match record {
        Ok(record) => println!("F push {:?}", draft.push(&list.item(0), record)),
        Err(e) => println!("F no record: {e}"),
    }
    let at = Place::from(document.root).field(&document, "namedVariants").unwrap().item(0);
    draft.set_field(&at, "variant", Value::Pointer(Some(id))).unwrap();
    let edits = draft.finish().unwrap();
    let mut ours = document.clone();
    edits.apply_to(&mut ours).unwrap();
    let ours = Arc::new(ours);
    let compare = Comparison::new(ours.clone(), Some(ours.clone()));
    println!("F value {:?}", list.value(&*ours));
    println!("F root {:?} transition {:?} field {:?}", compare.status(&ours.root.into()), compare.status(&id.into()), compare.status(&list));

    for text in [r#"{"Path":"p","Aliases":[{"ID":"1","Name":null},{"ID":"2","Name":"b"}]}"#, r#"{"Path":null,"Aliases":[]}"#] {
        println!("H {:?}", FileAliases::read(text.as_bytes()).map(|a| a.aliases.len()).map_err(|e| e.to_string()));
    }

    // C: the same element found twice
    let list = Place::from(document.root).field(&document, "namedVariants").unwrap();
    println!("C before {:?}", variants(&document));
    let mut draft = Draft::new(&document);
    for found in [0, 1] { println!("C remove {found} {:?}", draft.remove(&list, found)); }
    let mut after = document.clone();
    draft.finish().unwrap().apply_to(&mut after).unwrap();
    println!("C removing what was at 0 and 1 by their indices {:?}", variants(&after));
}

fn ed_havok_default(ty: sb_havok::reflection::Type<'static>) -> Value {
    Value::default_of(ty)
}

/// I: the parents of an object as far as the public walk gives them, with a file that C# wrote (HavokDocCheck, Probe2).
#[test]
fn proof_parents() {
    let data = std::fs::read("/home/user/smithbox-checks-behaviour/probe/parents.hkx").unwrap();
    let document = HavokDocument::read(&data, &profile::ER, None).unwrap();
    let clip = find_all(&document, document.root, "hkbClipGenerator")[0].as_object().unwrap();
    for order in [Order::Backwards, Order::Shown, Order::Declared] {
        let mut parents = Vec::new();
        for (_, record) in Walk::new(&document, document.root, order) {
            for (_, value) in record.fields() {
                let leads = match value {
                    Value::Pointer(Some(id)) => *id == clip,
                    Value::Array(array) => match &array.items {
                        sb_havok::Items::Values(v) => v.iter().any(|v| *v == Value::Pointer(Some(clip))),
                        _ => false,
                    },
                    _ => false,
                };
                if leads {
                    parents.push(record.str("name").ok().flatten().unwrap_or_default().to_owned());
                }
            }
        }
        println!("I {order:?}: {parents:?}");
    }
}

#[test]
fn proof_relaxed() {
    for game in ["DS3", "ER"] {
        let data = std::fs::read(Assets::path("HAVOK/Aliases").join(game).join("Behavior-c0000-c0000.json")).unwrap();
        let text = String::from_utf8(data.clone()).unwrap().replace("\r\n", "\n");
        let aliases = FileAliases::read(&data).unwrap();
        let ours = sb_settings::json::to_string(&aliases, sb_settings::json::Encoder::Relaxed).unwrap();
        println!("B relaxed {game}: same {}", ours == text.trim_start_matches('\u{feff}'));
    }
}
