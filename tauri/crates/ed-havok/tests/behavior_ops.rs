//! Compared with what the C# app makes of the same behavior files (tauri/parity-app, HavokBehaviorOps).

use std::path::Path;

use ed_havok::behavior_ops::{BehaviorEdit, Context, Duplicate, Event, NewAction, Operation};
use ed_havok::doc_model::{Draft, HavokDoc, HavokDocs, HavokMeta, Order, Place, Walk};
use sb_contract::{Description, DocId, HistoryId, Project, ProjectId, ProjectType, Result, Shared};
use sb_edit::testing::assert_undo;
use sb_edit::{DocKey, UnsavedRule};
use sb_havok::{profile, HavokDocument, HavokProfile, Record};
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::Value as Json;

const GAMES: [(&str, &HavokProfile, ProjectType); 3] = [
    ("er", &profile::ER, ProjectType::ER),
    ("ds3", &profile::DS3, ProjectType::DS3),
    ("sdt", &profile::SDT, ProjectType::SDT),
];
const HISTORY: HistoryId = HistoryId { editor: "behavior", view: 0 };

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn hash_of(data: &[u8]) -> String {
    let hash = data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619));
    format!("{hash:08x}")
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    steps: Vec<Vec<Json>>,
    answers: Vec<String>,
    hash: Option<String>,
    character: Vec<String>,
}

fn shared() -> Shared {
    let shared = Shared::default();
    let folder = std::env::temp_dir().join(format!("smithbox-behavior-ops-{}", std::process::id()));
    sb_settings::load_from(&shared, &folder);
    shared
}

/// A character file with the names of some animations.
fn character_file(like: &HavokDocument, names: &[&str]) -> HavokDocument {
    let mut draft = Draft::new(like);
    let mut data = draft.record("hkbCharacterStringData").unwrap();
    let bundles = data.ty().fields().iter().find(|field| &*field.name == "animationBundleNameData");
    if let Some(field) = bundles {
        let mut bundle = Record::new(data.ty().field_type(field).inherited_sub_type().unwrap()).unwrap();
        bundle.set("assetNames", names.iter().map(|name| (*name).into()).collect::<Vec<sb_havok::Value>>()).unwrap();
        data.set("animationBundleNameData", vec![bundle]).unwrap();
    }
    let data = draft.add(data);
    let list = Place::from(like.root).field(like, "namedVariants").unwrap();
    draft.set_field(&list.item(0), "variant", data).unwrap();
    let mut document = like.clone();
    draft.finish().unwrap().apply_to(&mut document).unwrap();
    document
}

fn doc(project: &Project, id: DocId) -> &HavokDoc {
    project.parts.get::<HavokDocs>().unwrap().get(id).unwrap()
}

/// The arguments of a step in the fixture.
struct Arguments<'a> {
    values: &'a [Json],
    objects: &'a [Place],
}

impl<'a> Arguments<'a> {
    /// `None` for a number below 0. The place is that in the file before the edit.
    fn object(&self, index: usize) -> Option<&'a Place> {
        self.objects.get(usize::try_from(self.values[index].as_i64().unwrap()).ok()?)
    }

    fn text(&self, index: usize) -> &'a str {
        self.values[index].as_str().unwrap()
    }

    fn number(&self, index: usize) -> i64 {
        self.values[index].as_i64().unwrap()
    }

    fn flag(&self, index: usize) -> bool {
        self.values[index].as_bool().unwrap()
    }
}

fn run(edit: &mut BehaviorEdit, name: &str, of: &Arguments) -> Result<()> {
    let places: Vec<_> =
        (0..of.values.len()).map(|index| of.values[index].as_i64().and_then(|_| edit.now(of.object(index)?))).collect();
    let at = |index: usize| places[index].as_ref();
    let event = |name: usize| match of.values[name].as_str() {
        Some(name) => Event::New(name),
        None => Event::Known(of.number(name + 1) as i32),
    };
    edit.run(|op: &mut Operation| match name {
        "add_event" => op.add_event(of.text(0)).map(drop),
        "add_animation" => op.add_animation(at(0).unwrap(), of.number(1), at(2)).map(drop),
        "clone_state" => op.clone_state(at(0).unwrap(), at(1).unwrap(), of.text(2), of.flag(3)).map(drop),
        "add_transition" => op.add_transition(at(0).unwrap(), at(1), event(2), of.number(4) as i32),
        "unlink" => op.unlink(at(0).unwrap(), at(1).unwrap()),
        "duplicate" => {
            let placement = op.behavior.placements(at(0).unwrap()).swap_remove(of.number(1) as usize);
            let new = Duplicate {
                name: of.text(2),
                state_name: of.text(3),
                copy_shared: of.flag(4),
                animation: of.values[5].as_i64(),
                category: of.values[6].as_i64(),
            };
            op.duplicate(at(0).unwrap(), &placement, &new).map(drop)
        }
        "new_action" => {
            let new = NewAction {
                state_name: of.text(1),
                selector_name: of.text(2),
                animation: of.number(3),
                event: of.flag(4).then(|| event(5)),
            };
            op.new_action(at(0).unwrap(), &new).map(drop)
        }
        other => panic!("{other}"),
    })
}

#[test]
fn operations_give_the_files_of_the_app() {
    let shared = shared();
    let mut wrong = Vec::new();
    for (game, profile, project_type) in GAMES {
        for variant in ["", "_odd"] {
            let name = format!("{game}{variant}");
            let document = HavokDocument::read(&fixture(&format!("behavior/{name}.hkx")), profile, None).unwrap();
            let objects: Vec<_> = Walk::new(&document, document.root, Order::Shown).map(|found| found.0).collect();
            let character = character_file(&document, &["a000_000000", "A000_003000", "a020_000000"]);
            let cases: Vec<Case> = serde_json::from_slice(&fixture(&format!("behavior_ops/{name}.json"))).unwrap();
            for (number, case) in cases.iter().enumerate() {
                let mut project = Project::new(ProjectId(1), Shared::default());
                let mut open = |key: &str, document: &HavokDocument| {
                    let key = DocKey::new("behavior", key);
                    HavokDocs::open(&mut project, key, UnsavedRule::Differs, document.clone()).unwrap()
                };
                let (id, character) = (open("file", &document), open("character", &character));
                let context =
                    Context { game: project_type, words: shared.get::<Localization>(), meta: HavokMeta::of(&shared) };
                let mut edit = BehaviorEdit::with(context, doc(&project, id), Some(doc(&project, character))).unwrap();
                let mut answers = Vec::new();
                for step in &case.steps {
                    let arguments = Arguments { values: &step[1..], objects: &objects };
                    let result = run(&mut edit, step[0].as_str().unwrap(), &arguments);
                    answers.push(result.map_or_else(|error| error.message, |()| String::new()));
                }
                if answers != case.answers {
                    wrong.push(format!("{name} {number} {:?}\n  {answers:?}\n  {:?}", case.steps, case.answers));
                    continue;
                }
                let action = edit.finish(Description::new("Edit")).unwrap();
                assert_eq!(action.is_some(), case.hash.is_some(), "{name} {number}");
                let Some(action) = action else { continue };
                assert_undo(&mut project, HISTORY, Box::new(action), |project| {
                    [id, character].map(|id| hash_of(&doc(project, id).document().write().unwrap()))
                });
                let hash = hash_of(&doc(&project, id).document().write().unwrap());
                if Some(&hash) != case.hash.as_ref() {
                    wrong.push(format!("{name} {number} {:?}", case.steps));
                }
                let names = character_names(doc(&project, character).document());
                assert_eq!(names[names.len().min(3)..], case.character, "{name} {number}");
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n"));
}

fn character_names(document: &HavokDocument) -> Vec<String> {
    let data = document.objects.objects_of("hkbCharacterStringData").next().unwrap().1;
    let bundles = data.list::<Record>("animationBundleNameData").ok().and_then(|bundles| bundles.first());
    let names = bundles.and_then(|bundle| bundle.items("assetNames").ok());
    let names = names.map(|names| (0..names.len()).filter_map(|index| ed_havok::doc_model::item(names, index)));
    let text = |name| match name {
        sb_havok::Value::String(Some(name)) => name.to_string(),
        other => panic!("{other:?}"),
    };
    names.into_iter().flatten().map(text).collect()
}
