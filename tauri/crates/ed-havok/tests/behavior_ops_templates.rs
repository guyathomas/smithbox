//! Compared with what the C# app makes of the same templates and behavior files (tauri/parity-app, HavokBehaviorOpsTemplates).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_havok::behavior_core::{Behavior, Symbols};
use ed_havok::behavior_ops::{
    Added, AnimationName, BehaviorEdit, BehaviorTemplate, CategoryAnimations, CategoryInputs, CategoryRow,
    CategoryStatus, Context, RegisterRow, RegisterStatus, StateInputs, StateRow, TemplateNumber, TemplateState,
};
use ed_havok::doc_model::{Draft, HavokDoc, HavokDocs, HavokMeta, IndexRole, Order, Place, Walk};
use sb_contract::{Description, Descriptor, DocId, HistoryId, Project, ProjectId, ProjectType, Shared};
use sb_edit::testing::assert_undo;
use sb_edit::{DocKey, UnsavedRule};
use sb_havok::{profile, HavokDocument, HavokProfile, Record, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::Value as Json;

const GAMES: [(&str, &HavokProfile, ProjectType); 3] = [
    ("er", &profile::ER, ProjectType::ER),
    ("ds3", &profile::DS3, ProjectType::DS3),
    ("sdt", &profile::SDT, ProjectType::SDT),
];
const HISTORY: HistoryId = HistoryId { editor: "behavior", view: 0 };
const TEMPLATES: &str = "project/.smithbox/Project/HAVOK/Templates";

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn hash_of(data: &[u8]) -> String {
    let hash = data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619));
    format!("{hash:08x}")
}

/// A folder with a game, a project and the settings.
struct World {
    folder: PathBuf,
    shared: Shared,
}

impl World {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("smithbox-behavior-templates-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        Self { folder, shared }
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        fs::create_dir_all(self.folder.join(TEMPLATES)).unwrap();
        fs::write(self.folder.join(TEMPLATES).join(name), data).unwrap();
    }

    /// The templates of the fixture. One with utf16 in its name is written in that.
    fn write_fixture(&self, templates: &Templates) {
        for file in &templates.files {
            let wide = || [0xFEFF].into_iter().chain(file.text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
            self.write(&file.name, if file.name.contains("utf16") { wide() } else { file.text.clone().into_bytes() });
        }
    }

    fn load(&self, game: ProjectType) -> (Vec<BehaviorTemplate>, Vec<String>) {
        let descriptor = Descriptor {
            project_type: game,
            project_path: self.folder.join("project").display().to_string(),
            data_path: self.folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let (model, _) =
            ProjectModel::open(&descriptor, &self.shared.get::<Settings>(), &english(), |_| Ok(())).unwrap();
        BehaviorTemplate::load_all(&model, &self.words())
    }

    fn words(&self) -> Arc<Localization> {
        self.shared.get::<Localization>()
    }

    fn context(&self, game: ProjectType) -> Context {
        Context { game, words: self.words(), meta: HavokMeta::of(&self.shared) }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Templates {
    files: Vec<File>,
    templates: Vec<Json>,
    errors: Vec<String>,
    names: Vec<Name>,
    categories: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct File {
    name: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Name {
    name: String,
    template: String,
    id: i64,
    result: Option<String>,
}

fn templates() -> Templates {
    serde_json::from_slice(&fixture("behavior_ops_templates/templates.json")).unwrap()
}

/// `true` as C# writes it.
fn flag(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

fn describe(template: &BehaviorTemplate) -> Json {
    let number =
        |number: &TemplateNumber| format!("{} {} {} {}", number.default, number.min, number.max, flag(number.required));
    let groups = template.groups.iter().map(|group| {
        format!("{}|{}|{}|{}", group.name, group.description, flag(group.default), joined(&group.ids, ","))
    });
    serde_json::json!({
        "Name": template.name,
        "Description": template.description,
        "Kind": template.kind,
        "IsState": template.is_state(),
        "File": template.file,
        "OffsetTypes": template.offset_types,
        "Category": number(&template.category),
        "Reference": number(&template.reference),
        "Groups": groups.collect::<Vec<_>>(),
        "Notes": template.notes,
        "StateMachine": template.state_machine,
        "TemplateMatch": template.template_match,
        "Id": number(&template.id),
        "Count": number(&template.count),
        "Step": number(&template.step),
        "Snippet": template.snippet,
        "FromProject": template.is_from_project,
    })
}

fn joined(items: impl IntoIterator<Item = impl ToString>, separator: &str) -> String {
    items.into_iter().map(|item| item.to_string()).collect::<Vec<_>>().join(separator)
}

#[test]
fn templates_are_read_as_in_the_app() {
    let expected = templates();
    let world = World::new();
    world.write_fixture(&expected);
    let (templates, errors) = world.load(ProjectType::ER);
    let described: Vec<_> = templates.iter().map(describe).collect();
    for (template, expected) in described.iter().zip(&expected.templates) {
        assert_eq!(template, expected);
    }
    assert_eq!(described.len(), expected.templates.len());
    let folder = format!("{}/", world.folder.join(TEMPLATES).display());
    let short = |error: &String| error.replace(&folder, "").split("couldn't be read:").next().unwrap().to_owned();
    let mut errors: Vec<_> = errors.iter().map(short).collect();
    errors.sort();
    assert_eq!(errors, expected.errors);
}

#[test]
fn a_new_name_has_the_new_id_wherever_the_old_one_was() {
    let document = document("er", &profile::ER);
    for name in templates().names {
        let template = TemplateState {
            state: Place::from(document.root),
            name: String::new(),
            id: name.template.clone(),
            events: Vec::new(),
            categories: Vec::new(),
        };
        assert_eq!(template.rename(&name.name, name.id), name.result, "{} {}", name.name, name.template);
    }
}

#[test]
fn categories_are_named_as_in_the_app() {
    let games = [ProjectType::DES, ProjectType::DS1, ProjectType::DS1R, ProjectType::BB, ProjectType::ER];
    let categories = games.map(|game| {
        let names = [0, 5, 20, 650, -1].map(|category| AnimationName::of(game, category).folder());
        format!("{game:?} {} {}", AnimationName::last_category(game), names.join(" "))
    });
    assert_eq!(categories[..], templates().categories);
}

fn document(name: &str, profile: &'static HavokProfile) -> HavokDocument {
    HavokDocument::read(&fixture(&format!("behavior/{name}.hkx")), profile, None).unwrap()
}

/// A character file with the names of some animations.
fn character_file(like: &HavokDocument, names: &[&str]) -> HavokDocument {
    let mut draft = Draft::new(like);
    let mut data = draft.record("hkbCharacterStringData").unwrap();
    let bundles = data.ty().fields().iter().find(|field| &*field.name == "animationBundleNameData");
    if let Some(field) = bundles {
        let mut bundle = Record::new(data.ty().field_type(field).inherited_sub_type().unwrap()).unwrap();
        bundle.set("assetNames", names.iter().map(|name| (*name).into()).collect::<Vec<Value>>()).unwrap();
        data.set("animationBundleNameData", vec![bundle]).unwrap();
    }
    let data = draft.add(data);
    let list = Place::from(like.root).field(like, "namedVariants").unwrap();
    draft.set_field(&list.item(0), "variant", data).unwrap();
    let mut document = like.clone();
    draft.finish().unwrap().apply_to(&mut document).unwrap();
    document
}

fn character_names(document: &HavokDocument) -> Vec<String> {
    let data = document.objects.objects_of("hkbCharacterStringData").next().unwrap().1;
    let bundles = data.list::<Record>("animationBundleNameData").ok().and_then(|bundles| bundles.first());
    let names = bundles.and_then(|bundle| bundle.items("assetNames").ok());
    let names = names.map(|names| (0..names.len()).filter_map(|index| ed_havok::doc_model::item(names, index)));
    let text = |name| match name {
        Value::String(Some(name)) => name.to_string(),
        other => panic!("{other:?}"),
    };
    names.into_iter().flatten().map(text).collect()
}

fn doc(project: &Project, id: DocId) -> &HavokDoc {
    project.parts.get::<HavokDocs>().unwrap().get(id).unwrap()
}

fn open(project: &mut Project, key: &str, document: HavokDocument) -> DocId {
    HavokDocs::open(project, DocKey::new("behavior", key), UnsavedRule::Differs, document).unwrap()
}

/// Sets fields of a file. Each line has the number of an object, the C# name of the field and the value.
fn changed(document: &HavokDocument, objects: &[Place], lines: &str) -> HavokDocument {
    let mut draft = Draft::new(document);
    for line in lines.lines() {
        let mut parts = line.splitn(3, ' ');
        let mut next = || parts.next().unwrap();
        let (object, field, value) = (&objects[next().parse::<usize>().unwrap()], next(), next());
        let field = field.strip_prefix("m_").unwrap();
        let value = if field.ends_with("ame") { Value::from(value) } else { Value::Int(value.parse().unwrap()) };
        draft.set_field(object, field, value).unwrap();
    }
    let mut document = document.clone();
    draft.finish().unwrap().apply_to(&mut document).unwrap();
    document
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    set: String,
    has_character: bool,
    plan: Plan,
    rows: String,
    row_hash: String,
    flip: String,
    added: usize,
    errors: Vec<String>,
    hash: Option<String>,
    character: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Plan {
    #[serde(rename_all = "PascalCase")]
    Register { ids: String, all: bool, adds: usize },
    #[serde(rename_all = "PascalCase")]
    States {
        template: String,
        machine: i64,
        candidates: Vec<String>,
        usual: i64,
        picked: i64,
        first: i32,
        count: i32,
        step: i32,
        category: i64,
    },
    #[serde(rename_all = "PascalCase")]
    Category {
        template: String,
        category: i64,
        reference: i64,
        from_reference: bool,
        groups: String,
        adds: usize,
        in_use: String,
    },
}

/// The rows of a plan, which can be edited and used.
enum Rows {
    Register(Vec<RegisterRow>, bool),
    Category(Vec<CategoryRow>, i64),
    States(Vec<StateRow>, Option<TemplateState>, i64),
}

impl Rows {
    fn include(&mut self, index: usize) -> &mut bool {
        match self {
            Self::Register(rows, _) => &mut rows[index].include,
            Self::Category(rows, _) => &mut rows[index].include,
            Self::States(rows, ..) => &mut rows[index].include,
        }
    }

    /// The rows as the fixture has them.
    fn texts(&self, number: impl Fn(&Place) -> i64) -> Vec<String> {
        match self {
            Self::Register(rows, _) => {
                let status = |status| match status {
                    RegisterStatus::Registered => "Registered",
                    RegisterStatus::Add => "AddClip",
                    RegisterStatus::NotAdmitted => "NotAdmitted",
                    RegisterStatus::NoSelector => "NoSelector",
                };
                let row = |row: &RegisterRow| {
                    let targets = row.targets.iter().map(|target| {
                        let (admitted, clip) = (flag(target.is_admitted), flag(target.has_clip));
                        format!(" {}:{}:{admitted}:{clip}", number(&target.selector), target.offset_type)
                    });
                    let RegisterRow { full_id, category, animation, name, .. } = row;
                    format!("{full_id} {category} {animation} {name} {}{}", status(row.status), joined(targets, ""))
                };
                rows.iter().map(row).collect()
            }
            Self::Category(rows, _) => {
                let status = |status| match status {
                    CategoryStatus::Add => "Add",
                    CategoryStatus::Registered => "Registered",
                    CategoryStatus::NoSelector => "NoSelector",
                };
                let row = |row: &CategoryRow| {
                    let targets = row.targets.iter().map(|target| {
                        let template = target.template.as_ref().map_or(-1, &number);
                        let clip = flag(target.has_clip);
                        format!(" {}:{}:{clip}:{template}", number(&target.selector), target.offset_type)
                    });
                    let targets = joined(targets, "");
                    format!("{} {} {} {}{targets}", row.animation, row.name, row.group, status(row.status))
                };
                rows.iter().map(row).collect()
            }
            Self::States(rows, ..) => {
                let row = |row: &StateRow| {
                    let status = if row.exists { "Exists" } else { "Add" };
                    let events = row.events.iter().map(|event| {
                        let sign = if event.exists { '=' } else { '+' };
                        format!(" {sign}{}", event.name)
                    });
                    let events = joined(events, "");
                    let StateRow { animation, name, animation_name, users, .. } = row;
                    format!("{animation} {name} {animation_name} {status} {users}{events}")
                };
                rows.iter().map(row).collect()
            }
        }
    }

    fn apply(&self, edit: &mut BehaviorEdit) -> Added {
        match self {
            Self::Register(rows, all) => edit.register(rows, *all),
            Self::Category(rows, category) => edit.add_category(rows, *category),
            Self::States(rows, Some(template), category) => edit.add_states(template, rows, *category),
            Self::States(_, None, _) => Added::default(),
        }
    }
}

/// Makes the plan of a case, and compares what C# says about it.
fn plan(
    behavior: &Behavior,
    game: ProjectType,
    templates: &[BehaviorTemplate],
    objects: &[Place],
    plan: &Plan,
) -> Result<Rows, String> {
    let find = |name: &str| templates.iter().find(|template| template.name == name).unwrap();
    let number = |place: &Place| objects.iter().position(|object| object == place).map_or(-1, |number| number as i64);
    fn check<T: PartialEq + std::fmt::Debug>(what: &str, actual: T, expected: T) -> Result<(), String> {
        (actual == expected).then_some(()).ok_or_else(|| format!("{what}\n  {actual:?}\n  {expected:?}"))
    }
    match plan {
        Plan::Register { ids, all, .. } => {
            let ids: Vec<_> = ids.split(' ').map(|id| id.parse().unwrap()).collect();
            Ok(Rows::Register(behavior.plan_registration(game, &ids), *all))
        }
        Plan::Category { template, category, reference, from_reference, groups, in_use, .. } => {
            let template = find(template);
            let groups = groups.split_whitespace().map(|group| group.parse().unwrap()).collect();
            let inputs = CategoryInputs {
                category: *category,
                reference: Some(*reference).filter(|reference| *reference >= 0),
                animations: if *from_reference {
                    CategoryAnimations::Reference
                } else {
                    CategoryAnimations::Groups(groups)
                },
            };
            let counts = [*category, *reference].map(|category| behavior.count_category_clips(template, category));
            check("in use", joined(counts, " "), in_use.clone())?;
            Ok(Rows::Category(behavior.plan_category(game, template, &inputs), *category))
        }
        Plan::States { template, machine, candidates, usual, picked, first, count, step, category } => {
            let template = find(template);
            let found = behavior.find_machine(&template.state_machine);
            check("machine", found.map_or(-1, number), *machine)?;
            let states = found.map_or_else(Vec::new, |machine| behavior.template_states(template, machine));
            let text = |state: &TemplateState| {
                let TemplateState { state, name, id, events, categories } = state;
                format!("{} {name} {id} {} {}", number(state), joined(events, ","), joined(categories, ","))
            };
            check("candidates", states.iter().map(text).collect(), candidates.clone())?;
            let expected = usize::try_from(*usual).ok().map(|usual| &states[usual]);
            check("usual", TemplateState::usual(&states, *category), expected)?;
            let picked = usize::try_from(*picked).ok().map(|picked| states[picked].clone());
            let inputs = StateInputs { first: *first, count: *count, step: *step, category: *category };
            let rows = found
                .zip(picked.as_ref())
                .map(|(machine, picked)| behavior.plan_states(game, machine, picked, &inputs));
            Ok(Rows::States(rows.unwrap_or_default(), picked, *category))
        }
    }
}

fn counted(rows: &Rows, plan: &Plan) -> (usize, usize) {
    match (rows, plan) {
        (Rows::Register(rows, all), Plan::Register { adds, .. }) => {
            (rows.iter().map(|row| row.adds(*all).count()).sum(), *adds)
        }
        (Rows::Category(rows, _), Plan::Category { adds, .. }) => {
            (rows.iter().map(|row| row.adds().count()).sum(), *adds)
        }
        _ => (0, 0),
    }
}

#[test]
fn plans_and_what_comes_of_them_are_those_of_the_app() {
    let world = World::new();
    world.write_fixture(&templates());
    let (own, _) = world.load(ProjectType::ER);
    // Those of the app without the project's, which replace one
    let mut all = World::new().load(ProjectType::ER).0;
    assert_eq!(all.len(), 6);
    all.extend(own.into_iter().filter(|template| template.is_from_project));

    let mut wrong = Vec::new();
    for (game, profile, project_type) in GAMES {
        for variant in ["", "_mod", "_odd"] {
            let name = format!("{game}{variant}");
            let original = document(&name, profile);
            let objects: Vec<_> = Walk::new(&original, original.root, Order::Shown).map(|found| found.0).collect();
            let character = character_file(&original, &["a000_000000", "A020_003000", "a650_040000"]);
            let cases: Vec<Case> =
                serde_json::from_slice(&fixture(&format!("behavior_ops_templates/{name}.json"))).unwrap();
            for (number, case) in cases.iter().enumerate() {
                let result = check_case(&world, project_type, &all, &original, &objects, &character, case);
                if let Err(message) = result {
                    wrong.push(format!("{name} {number} {:?}\n  {message}", case.plan));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong[..wrong.len().min(8)].join("\n"));
}

fn check_case(
    world: &World,
    game: ProjectType,
    templates: &[BehaviorTemplate],
    original: &HavokDocument,
    objects: &[Place],
    character: &HavokDocument,
    case: &Case,
) -> Result<(), String> {
    let mut project = Project::new(ProjectId(1), Shared::default());
    let id = open(&mut project, "file", changed(original, objects, &case.set));
    let character = case.has_character.then(|| open(&mut project, "character", character.clone()));
    let file = doc(&project, id);
    let symbols = Symbols::of(file).unwrap();
    let mut rows = plan(&Behavior::new(file.document(), &symbols), game, templates, objects, &case.plan)?;
    let texts = rows.texts(|place| objects.iter().position(|object| object == place).unwrap() as i64);
    let shown: Vec<_> = texts.iter().filter(|row| !row.ends_with("NoSelector")).cloned().collect();
    if shown.join("\n") != case.rows || hash_of(texts.join("\n").as_bytes()) != case.row_hash {
        return Err(format!("rows\n{}\n{}", shown.join("\n"), case.rows));
    }
    for index in case.flip.split_whitespace() {
        *rows.include(index.parse().unwrap()) ^= true;
    }
    let (adds, expected) = counted(&rows, &case.plan);
    if adds != expected {
        return Err(format!("adds {adds}, {expected}"));
    }
    let mut edit =
        BehaviorEdit::with(world.context(game), file, character.map(|character| doc(&project, character))).unwrap();
    let added = rows.apply(&mut edit);
    let errors: Vec<_> = added.errors.into_iter().map(|error| error.message).collect();
    if (added.count, &errors) != (case.added, &case.errors) {
        return Err(format!("added {} {errors:?}\n  {} {:?}", added.count, case.added, case.errors));
    }
    let action = edit.finish(Description::new("Edit")).unwrap();
    if action.is_some() != case.hash.is_some() {
        return Err(format!("an action: {}", action.is_some()));
    }
    let Some(action) = action else { return Ok(()) };
    let docs: Vec<_> = [Some(id), character].into_iter().flatten().collect();
    assert_undo(&mut project, HISTORY, Box::new(action), |project| {
        docs.iter().map(|id| hash_of(&doc(project, *id).document().write().unwrap())).collect::<Vec<_>>()
    });
    let hash = hash_of(&doc(&project, id).document().write().unwrap());
    if Some(&hash) != case.hash.as_ref() {
        return Err("the file".to_owned());
    }
    let names = character.map_or_else(Vec::new, |character| character_names(doc(&project, character).document()));
    let names = names[names.len().min(3)..].join(" ");
    (names == case.character).then_some(()).ok_or_else(|| format!("character {names}, {}", case.character))
}

#[test]
fn a_project_needs_no_templates_and_can_replace_those_of_the_app() {
    let world = World::new();
    let (app, problems) = world.load(ProjectType::ER);
    assert_eq!((app.len(), problems), (6, Vec::new()));
    assert!(app.iter().all(|template| !template.is_from_project && template.file.ends_with(".hkx")));
    assert_eq!(world.load(ProjectType::DS3), (Vec::new(), Vec::new()));

    // Windows has no case in names, and a damaged text is still a text
    world.write("NEWIDLE.JSON", b"{ \"Name\": \"Own \xFF\" }");
    world.write("ashofwar.json", "{");
    fs::create_dir(world.folder.join(TEMPLATES).join("folder.json")).unwrap();
    let (templates, problems) = world.load(ProjectType::ER);
    assert_eq!(problems.len(), 1, "{problems:?}");
    let names: Vec<_> = templates.iter().map(|template| &*template.name).collect();
    let app_names = ["Game Event (NPC)", "Game Event (Player)", "NPC Attack Slot", "Own \u{fffd}", "Weapon Moveset"];
    assert_eq!(names, app_names);
}

/// The template for events of the player, and `Event60000` of the behavior file for Elden Ring, which it copies.
fn event_template(world: &World, behavior: &Behavior) -> (BehaviorTemplate, Place, TemplateState) {
    let templates = world.load(ProjectType::ER).0;
    let template = templates.into_iter().find(|template| template.name == "Game Event (Player)").unwrap();
    let machine = behavior.find_machine(&template.state_machine).unwrap().clone();
    let state = behavior.template_states(&template, &machine).swap_remove(0);
    assert_eq!((&*state.name, &*state.events), ("Event60000", &["W_Event60000".to_owned()][..]));
    (template, machine, state)
}

#[test]
fn several_plans_become_one_step() {
    let world = World::new();
    let mut project = Project::new(ProjectId(1), Shared::default());
    let id = open(&mut project, "file", document("er", &profile::ER));
    let file = doc(&project, id);
    let symbols = Symbols::of(file).unwrap();
    let behavior = Behavior::new(file.document(), &symbols);
    let (_, machine, state) = event_template(&world, &behavior);
    let game = ProjectType::ER;
    let inputs = StateInputs { first: 70000, count: 3, step: 2, category: 30 };
    let rows = behavior.plan_states(game, &machine, &state, &inputs);
    let mut clips = behavior.plan_registration(game, &[30_060_000, 31_060_000, 32_060_000]);
    clips.iter_mut().for_each(|row| row.include = true);
    assert!(clips.iter().map(|row| row.adds(false).count()).sum::<usize>() > 0);

    let mut edit = BehaviorEdit::with(world.context(game), file, None).unwrap();
    // One of the plan, which is used then
    edit.run(|op| op.add_event("W_Event70002")).unwrap();
    let added = edit.add_states(&state, &rows, 30);
    assert_eq!((added.count, added.errors.len()), (3, 0));
    let again = edit.add_states(&state, &rows[1..], 30);
    assert_eq!((again.count, again.errors.len()), (0, 2));
    let added = edit.register(&clips, false);
    assert_eq!(added.count, clips.iter().map(|row| row.adds(false).count()).sum::<usize>());
    let action = edit.finish(Description::new("Edit")).unwrap().unwrap();
    let states = behavior.states(&machine).count();
    let events = behavior.names(IndexRole::Event).unwrap().len();
    assert_undo(&mut project, HISTORY, Box::new(action), |project| {
        hash_of(&doc(project, id).document().write().unwrap())
    });

    let file = doc(&project, id);
    let symbols = Symbols::of(file).unwrap();
    let behavior = Behavior::new(file.document(), &symbols);
    let names: Vec<_> = behavior.state_names(&machine).skip(states).collect();
    let (ids, names): (Vec<_>, Vec<_>) = names.into_iter().unzip();
    assert_eq!(names, ["Event70000", "Event70002", "Event70004"]);
    for (id, event) in ids.iter().zip(["W_Event70000", "W_Event70002", "W_Event70004"]) {
        let wildcards: Vec<_> = behavior.wildcards_to(&machine, *id).collect();
        let names = wildcards.iter().map(|wildcard| behavior.event_name(behavior.int(wildcard, "eventId")));
        assert_eq!(names.collect::<Vec<_>>(), [Some(event)]);
    }
    assert_eq!(behavior.names(IndexRole::Event).unwrap().len(), events + 3);
}

#[test]
fn numbers_that_no_file_has_are_refused() {
    let world = World::new();
    let game = ProjectType::ER;
    let mut project = Project::new(ProjectId(1), Shared::default());
    let id = open(&mut project, "file", document("er", &profile::ER));
    let file = doc(&project, id);
    let symbols = Symbols::of(file).unwrap();
    let behavior = Behavior::new(file.document(), &symbols);
    let (template, machine, state) = event_template(&world, &behavior);

    let none = StateInputs { first: 0, count: -3, step: 1, category: 0 };
    assert_eq!(behavior.plan_states(game, &machine, &state, &none), []);
    let large = StateInputs { first: i32::MAX, count: 3, step: i32::MAX, category: i64::MAX };
    let rows = behavior.plan_states(game, &machine, &state, &large);
    assert_eq!(rows[2].animation, 3 * i64::from(i32::MAX));
    let mut edit = BehaviorEdit::with(world.context(game), file, None).unwrap();
    let added = edit.add_states(&state, &rows[1..], 0);
    assert_eq!((added.count, added.errors.len()), (0, 2));
    assert!(edit.finish(Description::new("Edit")).unwrap().is_none());

    let rows = behavior.plan_registration(game, &[i64::MAX, -1, i64::MIN, i64::MAX]);
    assert_eq!(
        rows.iter().map(|row| (row.full_id, row.status)).collect::<Vec<_>>(),
        [(i64::MAX, RegisterStatus::NoSelector)]
    );
    for (category, reference) in [(-1, Some(0)), (0, None)] {
        let inputs = CategoryInputs { category, reference, animations: CategoryAnimations::Reference };
        assert_eq!(behavior.plan_category(game, &template, &inputs), []);
    }
}

/// C# makes the state without its wildcards then, and doesn't say so.
#[test]
fn a_state_with_a_negative_id_has_its_wildcards() {
    let world = World::new();
    let original = document("er", &profile::ER);
    let symbols = Symbols::new(&original).unwrap();
    let behavior = Behavior::new(&original, &symbols);
    let (_, machine, state) = event_template(&world, &behavior);
    let mut draft = Draft::new(&original);
    for (number, other) in behavior.states(&machine).enumerate() {
        draft.set_field(&other, "stateId", if other == state.state { -5 } else { -6 - number as i32 }).unwrap();
    }
    for wildcard in behavior.wildcards_to(&machine, behavior.int(&state.state, "stateId")) {
        draft.set_field(&wildcard, "toStateId", -5).unwrap();
    }
    let mut changed = original.clone();
    draft.finish().unwrap().apply_to(&mut changed).unwrap();

    let mut project = Project::new(ProjectId(1), Shared::default());
    let id = open(&mut project, "file", changed);
    let file = doc(&project, id);
    let symbols = Symbols::of(file).unwrap();
    let behavior = Behavior::new(file.document(), &symbols);
    let inputs = StateInputs { first: 70000, count: 1, step: 1, category: 30 };
    let rows = behavior.plan_states(ProjectType::ER, &machine, &state, &inputs);
    let mut edit = BehaviorEdit::with(world.context(ProjectType::ER), file, None).unwrap();
    let added = edit.add_states(&state, &rows, 30);
    assert_eq!((added.count, added.errors.len()), (1, 0));
    let found = edit.run(|op| Ok(op.behavior.wildcards_to(&machine, -4).count())).unwrap();
    assert_eq!(found, 1);
}
