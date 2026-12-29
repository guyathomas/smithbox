//! `tests/fixtures/generators` is made by `parity-app/Generators/MapGenerators.cs`: the objects that the C# makes of the
//! params of a map, `kind|ID|name|which rows|parent|model`, and the params that it saves after some edits.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use ed_map::actions::*;
use ed_map::entities::{Places, Transform};
use ed_map::generators::*;
use ed_map::session::*;
use ed_param::bank::{MapParam, ParamBanks, ParamEditor};
use ed_param::edit_core::DeleteRows;
use sb_contract::*;
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::{SoulsFile, Vector3};
use sb_maps::query_core::Random;
use sb_maps::read::MapFile;
use sb_params::Param;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::json;

const MAP: &str = "m10_02_00_00";
const OTHER: &str = "m10_04_00_00";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    files: BTreeMap<String, String>,
    log: Vec<String>,
    objects: Vec<String>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    command: String,
    state: Vec<String>,
}

fn case(name: &str) -> Case {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/generators/{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn has_logged(text: &str) -> bool {
    sb_core::app_host::log::lines(0).iter().any(|line| line.text == text)
}

/// A project with maps that are open in one view.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(case: &Case, maps: &[&str]) -> Self {
        Self::with(case, maps, true)
    }

    fn with(case: &Case, maps: &[&str], has_params: bool) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        sb_core::app_host::log::init();
        let name = format!("ed-map-generators-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let put = |path: String, data: &[u8]| {
            let file = folder.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, data).unwrap();
        };
        fs::create_dir_all(folder.join("project")).unwrap();
        for (path, data) in &case.files {
            let data = BASE64_STANDARD.decode(data).unwrap();
            // Every map has the same ones
            maps.iter().for_each(|map| put(path.replace(MAP, map), &data));
        }
        let msb = MapFile::new(ProjectType::DS2S).unwrap().to_bytes().unwrap();
        maps.iter().for_each(|map| put(format!("project/map/{map}/{map}.msb"), &msb));

        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::DS2S,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", sb_core::props::register);
        registry.module("ed-param/bank", ed_param::bank::register);
        ed_map::register(&mut registry);
        let host = Host::new(shared, registry);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder };
        if has_params {
            ParamEditor.load(&world.cx()).unwrap();
        } else {
            world.edit(|project| {
                project.parts.insert(ParamBanks::default());
                Ok(())
            });
        }
        world.host.shared.editor("map").unwrap().clone().load(&world.cx()).unwrap();
        maps.iter().for_each(|map| world.open(map));
        world
    }

    fn open(&self, map: &str) {
        let options = LoadOptions { select: false, at_once: true };
        self.edit(|project| load_map(project, 0, map, options));
        let tasks = self.host.shared.tasks();
        while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
            tasks.wait(task.id).unwrap();
        }
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    fn doc(&self, map: &str) -> DocId {
        self.read(|project| open_map(project, map).id())
    }

    fn step(&self, step: impl FnOnce(&Project) -> Result<Option<MapStep>>) -> Changes {
        self.edit(|project| step(project)?.unwrap().run(project))
    }

    fn call(&self, name: &str, args: serde_json::Value) -> serde_json::Value {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args }).unwrap();
        let Answer::Json(answer) = answer else { panic!() };
        serde_json::from_str(&answer).unwrap()
    }

    fn objects(&self, map: &str) -> Vec<String> {
        self.read(|project| describe(project, map))
    }

    /// `generator_10`: the first of the kind with the ID.
    fn find(&self, map: &str, name: &str) -> u32 {
        let (kind, id) = name.split_once('_').unwrap();
        let start = match kind {
            "generator" => "DS2Generator|",
            "regist" => "DS2GeneratorRegist|",
            "event" => "DS2Event|",
            "eventloc" => "DS2EventLocation|",
            _ => "DS2ObjectInstance|",
        };
        let start = format!("{start}{id}|");
        let index = self.objects(map).iter().position(|object| object.starts_with(&start));
        self.read(|project| open_map(project, map).objects()[index.unwrap()])
    }

    /// The rows of all params, to compare two states.
    fn rows(&self) -> Vec<String> {
        self.read(|project| {
            let docs = project.parts.get::<ParamBanks>().unwrap().primary.docs();
            let row = |doc: &ed_param::bank::ParamDoc, index: usize| {
                let row = doc.param().copy_row(index).unwrap();
                format!("{} {} {:?} {:?}", doc.name, doc.row_uid(index), row, doc.id)
            };
            docs.flat_map(|doc| (0..doc.rows().len()).map(move |index| row(doc, index))).collect()
        })
    }

    fn save(&self) -> SaveReport {
        save_maps(&self.cx(), None).unwrap()
    }

    fn undo(&self) -> bool {
        self.edit(|project| project.undo(history(0))).is_some()
    }

    fn redo(&self) -> bool {
        self.edit(|project| project.redo(history(0))).is_some()
    }

    fn param(&self, param: MapParam, map: &str) -> Option<Vec<u8>> {
        fs::read(self.folder.join(format!("project/Param/{}.param", param.name(map)))).ok()
    }

    /// The IDs in a file of the project.
    fn saved_ids(&self, param: MapParam, map: &str) -> Vec<i32> {
        Param::from_bytes(&self.param(param, map).unwrap()).unwrap().rows().iter().map(|row| row.id).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn open_map<'a>(project: &'a Project, name: &str) -> &'a OpenMap {
    project.parts.get::<MapSession>().unwrap().find(name).unwrap()
}

fn describe(project: &Project, map: &str) -> Vec<String> {
    let map = open_map(project, map);
    let places = Places::of(project, map);
    let params = project.parts.get::<ParamBanks>().unwrap();
    let describe = |id: &u32| {
        let entity = map.entity(*id).unwrap();
        let EntityData::Rows { row, location } = entity.data() else { panic!() };
        let is_location = params.find(*row).unwrap().0.name.starts_with("generatorlocation");
        let rows = match location {
            Some(_) => "locationrow",
            None if is_location => "location",
            None => "row",
        };
        let Some(Value::I32(number)) = places.property(*id, "ID") else { panic!() };
        let parent = if entity.parent() == Some(map.offset()) { "offset" } else { "" };
        let model = generator_model(project, *id).unwrap_or_default();
        format!("{:?}|{number}|{}|{rows}|{parent}|{model}", entity.kind(), places.name(*id))
    };
    map.objects().iter().map(describe).collect()
}

const PARAMS: [MapParam; 6] = [
    MapParam::GeneratorRegist,
    MapParam::GeneratorLocation,
    MapParam::Generator,
    MapParam::Event,
    MapParam::EventLocation,
    MapParam::ObjectInstance,
];

#[test]
fn a_map_is_loaded_edited_and_saved_as_in_csharp() {
    let case = case("plain");
    let world = World::new(&case, &[MAP]);
    // The C# always writes all of them
    world.host.shared.update::<Settings, _>(|all| all.map_editor.MapEditor_Allow_Unmodified_Save = true);
    assert_eq!(world.objects(MAP), case.objects);
    let mut states = vec![(world.objects(MAP), world.rows())];
    for Step { command, state } in &case.steps {
        let Some((verb, name)) = command.split_once(' ') else {
            let report = world.save();
            assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
            for (param, saved) in PARAMS.into_iter().zip(state) {
                let expected = saved.split_once(' ').unwrap();
                assert_eq!(expected.0, format!("{}.param", param.name(MAP)));
                assert!(world.param(param, MAP).unwrap() == BASE64_STANDARD.decode(expected.1).unwrap(), "{param:?}");
            }
            continue;
        };
        let id = world.find(MAP, name);
        world.step(|project| match verb {
            "move" => {
                let to = Transform::new(Vector3::new(1.0, -2.5, 3.0), Vector3::new(0.25, 0.5, -0.75));
                set_transforms(project, &[(id, to)], false)
            }
            "copy" => {
                let copies = duplicate(project, &[id], &DuplicateOptions::default(), &mut Random::new())?;
                Ok(copies.map(|copies| copies.step))
            }
            _ => delete(project, &[id], false),
        });
        // The C# only looks for the model of the enemy when it loads the map
        let without_models = |objects: &[String]| -> Vec<String> {
            objects.iter().map(|object| object.rsplit_once('|').unwrap().0.to_owned()).collect()
        };
        assert_eq!(without_models(&world.objects(MAP)), without_models(state), "{command}");
        states.push((world.objects(MAP), world.rows()));
    }
    for state in states.iter().rev().skip(1) {
        assert!(world.undo());
        assert!((world.objects(MAP), world.rows()) == *state);
    }
    assert!(!world.undo());
    for state in &states[1..] {
        assert!(world.redo());
        assert!((world.objects(MAP), world.rows()) == *state);
    }
}

#[test]
fn recovery_of_a_dirty_map_skips_all_unchanged_generator_params() {
    let world = World::new(&case("plain"), &[MAP]);
    world.host.shared.update::<Settings, _>(|all| all.map_editor.MapEditor_Allow_Unmodified_Save = true);
    let map = world.doc(MAP);
    let recovered = world.folder.join("recovery");
    world.edit(|project| {
        project.mark_unsaved(map);
        project.parts.get::<ProjectModel>()?.files.redirect_writes(&recovered)
    });
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(recovered.join(format!("map/{MAP}/{MAP}.msb")).is_file());
    for param in PARAMS {
        assert!(!recovered.join(format!("Param/{}.param", param.name(MAP))).exists(), "{param:?}");
    }
}

#[test]
fn rows_with_the_same_id_are_shown_but_not_saved() {
    let case = case("duplicates");
    let world = World::new(&case, &[MAP]);
    assert!(has_logged(&case.log[0]));
    assert_eq!(world.objects(MAP), case.objects);
    let msb = world.folder.join(format!("project/map/{MAP}/{MAP}.msb"));
    let before = fs::read(&msb).unwrap();
    world.step(|project| {
        let regist = open_map(project, MAP).objects()[1];
        let copies = duplicate(project, &[regist], &DuplicateOptions::default(), &mut Random::new())?;
        Ok(copies.map(|copies| copies.step))
    });
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    let error = &report.failed[0].error;
    assert!(error
        .message
        .starts_with(&format!("Couldn't write the generator, event or object instance params of {MAP}")));
    case.steps[0].state.iter().for_each(|line| assert!(has_logged(line), "{line}"));
    assert_eq!(fs::read(&msb).unwrap(), before);
    PARAMS.into_iter().for_each(|param| assert_eq!(world.param(param, MAP), None));

    // The user gives them others, or deletes them
    assert!(world.undo());
    let objects = world.read(|project| open_map(project, MAP).objects().to_vec());
    let set = |index: usize, id: i32| {
        world.step(|project| set_field(project, &[objects[index]], &"ID".parse().unwrap(), &id.into()));
    };
    set(2, 3);
    [5, 7, 9, 10].into_iter().zip(100..).for_each(|(index, id)| set(index, id));
    world.step(|project| delete(project, &[objects[11], objects[17]], false));
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(world.saved_ids(MapParam::GeneratorRegist, MAP), [1, 2, 3]);
    assert_eq!(world.saved_ids(MapParam::GeneratorLocation, MAP), [10, 20, 100, 30]);
    assert_eq!(world.saved_ids(MapParam::Generator, MAP), [20, 10, 101, 40, 102, 103]);
    assert_eq!(world.saved_ids(MapParam::Event, MAP), [5, 6]);
    assert_eq!(world.saved_ids(MapParam::ObjectInstance, MAP), [9]);
    // Nothing in it was changed
    assert_eq!(world.param(MapParam::EventLocation, MAP), None);
}

#[test]
fn a_map_without_all_params_has_no_rows() {
    let case = case("missing");
    let world = World::new(&case, &[MAP]);
    assert!(has_logged(&case.log[0]));
    assert_eq!(world.objects(MAP), case.objects);
    let map = world.doc(MAP);
    let create =
        |world: &World, map| world.read(|project| create_rows(project, map, EntityKind::DS2Event, None).err().unwrap());
    let error = create(&world, map);
    assert_eq!((error.code, &error.message), (ErrorCode::Refused, &case.log[0]));
    let classes = world.call("map/object/classes", json!({ "map": map }));
    assert_eq!(classes["rows"], json!([]));

    let world = World::with(&case, &[MAP], false);
    assert_eq!(world.objects(MAP), case.objects);
    let error = create(&world, world.doc(MAP));
    assert_eq!(error.code, ErrorCode::Refused);
}

#[test]
fn new_rows_are_created() {
    let world = World::new(&case("plain"), &[MAP]);
    let map = world.doc(MAP);
    assert_eq!(world.call("map/object/classes", json!({ "map": map }))["rows"].as_array().unwrap().len(), 5);
    for kind in ["DS2Generator", "DS2EventLocation", "DS2ObjectInstance"] {
        let args = json!({ "map": map, "kind": kind, "class": "", "fields": [], "at": [1.0, 2.0, 3.0] });
        assert!(!world.call("map/object/create", args).is_null());
    }
    let objects = world.objects(MAP);
    let expected = [
        "DS2Generator|51|generator_51|locationrow|offset|",
        "DS2EventLocation|9|eventloc_9|row|offset|",
        "DS2ObjectInstance|10|objinstance_10|row||",
    ];
    assert_eq!(objects[objects.len() - 3..], expected);
    let (generator, place) = (world.find(MAP, "generator_51"), world.find(MAP, "eventloc_9"));
    world.read(|project| {
        let places = Places::of(project, open_map(project, MAP));
        for id in [generator, place] {
            let transform = places.local_transform(id).unwrap();
            assert_eq!((transform.position, transform.scale), (Vector3::new(1.0, 2.0, 3.0), Vector3::ONE));
        }
        assert_eq!(places.property(generator, "GeneratorRegistParam"), Some(Value::I32(0)));
    });
    assert!(world.save().failed.is_empty());
    assert_eq!(world.saved_ids(MapParam::Generator, MAP), [10, 20, 40, 50, 51]);
    assert_eq!(world.param(MapParam::Event, MAP), None);
    (0..3).for_each(|_| assert!(world.undo()));
    assert_eq!(world.objects(MAP).len(), objects.len() - 3);
}

#[test]
fn rows_go_to_other_maps() {
    let world = World::new(&case("plain"), &[MAP, OTHER]);
    let (from, to) = (world.doc(MAP), world.doc(OTHER));
    let generator = world.find(MAP, "generator_20");
    let before = (world.objects(MAP), world.objects(OTHER), world.rows());

    // There is one with the ID already
    let options = MoveOptions { map: Some(to), ..MoveOptions::default() };
    let refused = world.read(|project| move_objects(project, &[generator], &options).err().unwrap());
    assert_eq!(
        refused.message,
        "20:generatorlocation 名 1 has an ID that's already in use. Change it to a unique value."
    );
    world.step(|project| set_field(project, &[generator], &"ID".parse().unwrap(), &77.into()));
    let changes = world.step(|project| move_objects(project, &[generator], &options));
    assert!([from, to].iter().all(|map| changes.docs.contains(map)));
    assert_eq!(world.objects(MAP).len(), before.0.len() - 1);
    // Its enemy is one of the other map, which has the same
    assert_eq!(world.objects(OTHER).last().unwrap(), "DS2Generator|77|generatorlocation 名 1|locationrow|offset|c5010");
    assert!(world.save().failed.is_empty());
    assert_eq!(world.saved_ids(MapParam::Generator, MAP), [10, 40, 50]);
    assert_eq!(world.saved_ids(MapParam::GeneratorLocation, OTHER), [10, 20, 30, 40, 77]);
    assert!(world.undo() && world.undo());
    assert!((world.objects(MAP), world.objects(OTHER), world.rows()) == before);

    // A copy gets a free ID. The clipboard has it, whatever happens to the original
    let copied = world.read(|project| copy_objects(project, &[generator]).unwrap());
    world.step(|project| delete(project, &[generator], false));
    for map in [from, to] {
        world.step(|project| {
            let added = paste(project, &copied, map, &PasteOptions::default(), &mut Random::new())?;
            Ok(added.map(|added| added.step))
        });
    }
    assert!(world.objects(MAP).iter().any(|object| object.starts_with("DS2Generator|20|generatorlocation 名 1|")));
    assert!(world.objects(OTHER).iter().any(|object| object.starts_with("DS2Generator|51|generatorlocation 名 1|")));
    (0..3).for_each(|_| assert!(world.undo()));
    assert!((world.objects(MAP), world.objects(OTHER), world.rows()) == before);

    // To the end of its own map
    world.step(|project| move_objects(project, &[generator], &MoveOptions::default()));
    assert!(world.objects(MAP).last().unwrap().starts_with("DS2Generator|20|"));
    assert!(world.save().failed.is_empty());
    assert_eq!(world.saved_ids(MapParam::Generator, MAP), [10, 40, 50, 20]);
    assert!(world.undo());
    assert!((world.objects(MAP), world.objects(OTHER), world.rows()) == before);
}

#[test]
fn generator_properties_follow_both_source_params_and_the_map() {
    let world = World::new(&case("plain"), &[MAP]);
    let generator = world.find(MAP, "generator_10");
    world.call("map/select", json!({"view":0,"objects":[generator],"mode":"Replace"}));
    let info = world.call("map/properties/info", json!({"view":0}));
    let target = json!({"source":"map/entity","objects":[generator],"view":0});
    let grid = world.call("props/rows", json!({"target":target,"open":[]}));
    assert!(!grid["rows"].as_array().unwrap().is_empty());
    let docs = info["docs"].as_array().unwrap();
    assert_eq!(docs.len(), 3);
    assert!(docs.contains(&json!(world.doc(MAP))));
    world.read(|project| {
        let bank = &project.parts.get::<ParamBanks>().unwrap().primary;
        for kind in [MapParam::Generator, MapParam::GeneratorLocation] {
            assert!(docs.contains(&json!(bank.map_param(kind, MAP).unwrap().id)));
        }
    });
}

#[test]
fn copies_go_into_a_pattern_and_are_turned() {
    let world = World::new(&case("plain"), &[MAP]);
    let generator = world.find(MAP, "generator_10");
    let transform =
        |id: u32| world.read(|project| Places::of(project, open_map(project, MAP)).local_transform(id).unwrap());
    let from = transform(generator);
    let turn = Spread { from: 90.0, to: 90.0 };
    let options = ReplicateOptions {
        map: None,
        node: None,
        pattern: Pattern::Line { count: 2, distance: 5, axes: [true, false, false] },
        ids: IdOptions::default(),
        scramble: Some(Scramble { rotation: [None, Some(turn), None], ..Scramble::default() }),
    };
    let copies = world.edit(|project| {
        let copies = replicate(project, &[generator], &options, &mut Random::new())?.unwrap();
        copies.step.run(project)?;
        Ok(copies.pairs)
    });
    for ((_, copy), distance) in copies.iter().zip([5.0, 10.0]) {
        let to = transform(*copy);
        assert_eq!(to.position, from.position + Vector3::new(distance, 0.0, 0.0));
        let turned = (to.euler().y - from.euler().y).to_degrees().rem_euclid(360.0);
        assert!((turned - 90.0).abs() < 0.01, "{turned}");
    }
    let ids: Vec<_> = world.objects(MAP).iter().filter(|line| line.starts_with("DS2Generator|")).cloned().collect();
    assert_eq!(ids.len(), 7);
}

#[test]
fn both_editors_change_the_same_rows() {
    let world = World::new(&case("plain"), &[MAP]);
    let (event, generator) = (world.find(MAP, "event_5"), world.find(MAP, "generator_10"));
    let changes = world.step(|project| {
        let edit = PropertyEdit::Set { path: "GeneratorRegistParam".to_owned(), text: vec![Some("2".to_owned())] };
        edit_property(project, &[generator, event], &edit)
    });
    assert_eq!(changes.docs.len(), 2);
    let fields = world.read(|project| {
        assert_eq!(generator_model(project, generator).unwrap(), "c5010");
        project.documents().unsaved("param").map(|(_, key)| key.name().to_owned()).collect::<Vec<_>>()
    });
    assert_eq!(fields, [MapParam::Generator.name(MAP)]);
    world.save();
    world.read(|project| {
        assert_eq!(project.documents().unsaved("param").count() + project.documents().unsaved("map").count(), 0);
    });

    // The Param Editor takes out a row that an object shows, and the map is still saved
    world.edit(|project| {
        let doc = project.parts.get::<ParamBanks>()?.primary.map_param(MapParam::Event, MAP).unwrap();
        let (doc, row) = (doc.id, doc.rows()[0]);
        let step = DeleteRows::new(project, doc, vec![row], None);
        project.execute(HistoryId { editor: "param", view: 0 }, Box::new(step))
    });
    let place = world.find_place();
    world.step(|project| delete(project, &[place], false));
    world.step(|project| delete(project, &[event], false));
    assert!(world.save().failed.is_empty());
    assert_eq!(world.saved_ids(MapParam::Event, MAP), [6]);
    assert!(world.undo() && world.undo());
}

impl World {
    /// The first place of an event, also when other rows are gone.
    fn find_place(&self) -> u32 {
        self.read(|project| {
            let map = open_map(project, MAP);
            let is_place = |id: &&u32| map.entity(**id).unwrap().kind() == EntityKind::DS2EventLocation;
            *map.objects().iter().find(is_place).unwrap()
        })
    }
}

#[test]
fn the_last_row_of_a_param_stays() {
    let world = World::new(&case("plain"), &[MAP]);
    let instance = world.find(MAP, "objinstance_9");
    world.step(|project| delete(project, &[instance], false));
    let report = world.save();
    // A param without rows can't be read again
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(world.undo());
    assert!(world.save().failed.is_empty());
}
