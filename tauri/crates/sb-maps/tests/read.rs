//! `tests/fixtures/read` is made by `parity-app/Generators/MapRead.cs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use sb_containers::{dcx, oodle, DcxType, ReadOptions};
use sb_contract::services::open_maps::MapSnapshot;
use sb_contract::services::OpenMaps;
use sb_contract::{Descriptor, ErrorCode, Project, ProjectId, ProjectType, Shared};
use sb_fields::{snapshot, ObjectValue, Value};
use sb_maps::read::*;
use sb_msb::{ds2, Msb, MsbParam};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{Text, WriteOptions};
use sb_settings::{Localization, Settings};
use serde::de::Error;
use serde::{Deserialize, Deserializer};

const MAP: &str = "m24_01_00_00";
/// One for each type of map.
const FORMATS: [ProjectType; 10] = [
    ProjectType::DES,
    ProjectType::DS1,
    ProjectType::DS2S,
    ProjectType::BB,
    ProjectType::DS3,
    ProjectType::SDT,
    ProjectType::ER,
    ProjectType::NR,
    ProjectType::AC6,
    ProjectType::DB_NT,
];

fn fixture(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/read");
    fs::read(folder.join(name)).unwrap()
}

fn json<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    serde_json::from_slice(&fixture(&format!("{name}.json"))).unwrap()
}

/// They are compressed only to be small.
fn map_bytes(name: &str) -> Vec<u8> {
    dcx::decompress(&fixture(&format!("{name}.msb.dcx"))).unwrap().0
}

fn read(game: ProjectType, data: &[u8]) -> MapFile {
    MapFile::read(game, data, &ReadOptions::default()).unwrap()
}

fn game<'de, D: Deserializer<'de>>(from: D) -> Result<ProjectType, D::Error> {
    let name = String::deserialize(from)?;
    let mut games = ProjectType::GAMES.into_iter();
    games.find(|game| format!("{game:?}") == name).ok_or_else(|| D::Error::custom(name))
}

fn snapshots(param: &dyn MsbParam) -> Vec<ObjectValue> {
    entries(param).map(|entry| snapshot(entry)).collect()
}

fn index_of(param: &dyn MsbParam, name: &str) -> usize {
    entries(param).position(|entry| entry.name() == name).unwrap()
}

// ---- Entity ids ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct IdGroup {
    path: Option<String>,
    r#type: Option<String>,
    values: Vec<String>,
    types: Vec<String>,
}

#[test]
fn entity_ids_are_where_the_reference_finds_them() {
    let groups: Vec<IdGroup> = json("entity_ids");
    let by_type: BTreeMap<_, _> =
        groups.iter().flat_map(|group| group.types.iter().map(move |name| (name.as_str(), group))).collect();
    let mut found = BTreeSet::new();
    for game in FORMATS {
        let mut map = MapFile::new(game).unwrap();
        for (_, param) in map.params_mut() {
            for kind in 0..param.kinds().len() {
                let ty = param.describe_kind(kind).unwrap();
                // Trees and the like aren't entries in the C#
                let Some(group) = by_type.get(ty.name.as_ref()) else {
                    assert_eq!(EntityIdField::of(&ty), None, "{}", ty.name);
                    continue;
                };
                found.insert(ty.name.to_string());
                let field = EntityIdField::of(&ty);
                assert_eq!(field.map(|field| field.path().to_string()), group.path, "{}", ty.name);
                let stored = field.map(|field| if field.is_unsigned() { "UInt32" } else { "Int32" });
                assert_eq!(stored, group.r#type.as_deref(), "{}", ty.name);

                let mut value = ObjectValue::new(ty.clone());
                param.insert(0, &value).unwrap();
                let entry = param.entry_mut(0).unwrap();
                if field.is_none() {
                    assert_eq!((entity_id(entry), entity_id_u32(entry)), (None, 0));
                    assert!(!set_entity_id(entry, 1));
                }
                for expected in group.values.iter().filter(|_| field.is_some()) {
                    let id = expected.split(':').next().unwrap().parse().unwrap();
                    assert!(set_entity_id(entry, id) && set_entity_id(&mut value, id));
                    let line = |entry| format!("{id}: {} {}", entity_id(entry).unwrap(), entity_id_u32(entry));
                    assert_eq!((&line(entry), &line(&value)), (expected, expected), "{}", ty.name);
                }
            }
        }
    }
    let missing: Vec<_> = by_type.keys().filter(|name| !found.contains(**name)).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

// ---- Models ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ModelsOfGame {
    #[serde(deserialize_with = "game")]
    game: ProjectType,
    cases: Vec<ModelCase>,
}

/// Models are `kind|name|path`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ModelCase {
    map: String,
    names: String,
    throws: Vec<String>,
    made: Vec<String>,
    loaded: Vec<String>,
    added: Vec<String>,
}

fn source(model: &ObjectValue) -> &str {
    model.get("SibPath").or_else(|| model.get("SourcePath")).and_then(Value::as_str).unwrap_or_default()
}

/// In the order they are written.
fn models(map: &MapFile) -> Vec<String> {
    let mut models: Vec<_> = entries(map.models()).collect();
    models.sort_by_key(|model| map.models().kinds().iter().position(|kind| kind == model.kind()));
    models.iter().map(|m| format!("{}|{}|{}", m.kind().name, m.name(), source(&snapshot(*m)))).collect()
}

/// A model with the values of `kind|name|path`.
fn model(map: &MapFile, text: &str) -> ObjectValue {
    let [kind, name, path] = text.split('|').collect::<Vec<_>>().try_into().unwrap();
    let kind = map.models().kinds().iter().position(|known| known.name == kind).unwrap();
    let mut model = ObjectValue::new(map.models().describe_kind(kind).unwrap());
    sb_fields::set(&mut model, "Name", Value::String(name.to_owned())).unwrap();
    let ty = model.ty.clone();
    for field in ["SibPath", "SourcePath"].into_iter().filter(|field| ty.position(field).is_some()) {
        sb_fields::set(&mut model, field, Value::String(path.to_owned())).unwrap();
    }
    model
}

#[test]
fn models_are_made_as_the_reference_makes_them() {
    let games: Vec<ModelsOfGame> = json("models");
    assert_eq!(games.len(), 12);
    for ModelsOfGame { game, cases } in games {
        for case in cases {
            let names = || case.names.split('|').map(str::to_owned);
            let mut made = MapFile::new(game).unwrap();
            let skipped = made.add_models(&case.map, names().map(|name| (name, None))).unwrap();
            assert_eq!(models(&made), case.made, "{game:?} {}", case.map);
            let known: BTreeSet<_> = case.made.iter().map(|model| model.split('|').nth(1).unwrap()).collect();
            let expected: BTreeSet<_> =
                names().filter(|name| !name.is_empty() && !known.contains(name.as_str())).collect();
            assert_eq!(skipped.into_iter().collect::<BTreeSet<_>>(), expected, "{game:?}");

            let loaded: BTreeMap<_, _> =
                case.loaded.iter().map(|text| (text.split('|').nth(1).unwrap(), model(&made, text))).collect();
            let mut added = MapFile::new(game).unwrap();
            // A name that is used more than once has one model
            let given = names().chain(names()).map(|name| (name, None));
            let given = given.chain(loaded.iter().map(|(name, model)| ((*name).to_owned(), Some(model.clone()))));
            added.add_models(&case.map, given).unwrap();
            assert_eq!(models(&added), case.added, "{game:?} {}", case.map);

            // Too short for the C#: the path has what there is
            for name in case.throws {
                let mut map = MapFile::new(game).unwrap();
                assert_eq!(map.add_models(&case.map, [(name.clone(), None)]).unwrap(), [""; 0]);
                assert!(models(&map)[0].contains(&format!(r"\{name}")), "{:?}", models(&map));
            }
        }
    }
}

#[test]
fn no_name_makes_the_models_panic() {
    let ends = ["", "é", "火", "\u{1F600}", "e", "ég", "eg", "ep", "eg\u{1F600}\u{1F600}\u{1F600}\u{1F600}", "0"];
    for game in FORMATS {
        for map in ["", "m", "m2", "é", "m\u{1F600}"] {
            let mut file = MapFile::new(game).unwrap();
            let names = ["m", "h", "o", "c", "n", "a", "A", "火", ""].iter();
            let names: Vec<_> = names.flat_map(|start| ends.map(|end| (format!("{start}{end}"), None))).collect();
            let count =
                names.iter().map(|(name, _)| name).filter(|name| !name.is_empty()).collect::<BTreeSet<_>>().len();
            let skipped = file.add_models(map, names).unwrap();
            assert_eq!(skipped.len() + file.models().len(), count);
        }
    }
    let mut bb = MapFile::new(ProjectType::BB).unwrap();
    bb.add_models("m2", ["m1", "o1"].map(|name| (name.to_owned(), None))).unwrap();
    assert_eq!(
        models(&bb),
        [r"MapPiece|m1|N:\SPRJ\data\Model\map\m2\sib\m1A2.sib", r"Object|o1|N:\SPRJ\data\Model\obj\o1\o1\sib\o1.sib"]
    );
}

#[test]
fn a_model_of_another_type_is_refused() {
    let part = MapFile::new(ProjectType::ER).unwrap().parts().describe_kind(0).unwrap();
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let error = map.add_models(MAP, [("m1".to_owned(), None), ("m2".to_owned(), Some(ObjectValue::new(part)))]);
    assert_eq!(error.unwrap_err().code, ErrorCode::Invalid);
    assert!(map.models().is_empty());
}

// ---- Saving ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SaveCase {
    #[serde(deserialize_with = "game")]
    game: ProjectType,
    name: String,
    compression: String,
    renamed: BTreeMap<String, String>,
}

/// The edits of the generator.
fn edit(map: &mut MapFile, renamed: &BTreeMap<String, String>) {
    for (part, model) in renamed {
        let index = index_of(map.parts(), part);
        let entry = map.parts_mut().entry_mut(index).unwrap();
        sb_fields::set(entry, "ModelName", Value::String(model.clone())).unwrap();
    }
    let index = index_of(map.parts(), "removed");
    map.parts_mut().remove(index).unwrap();
}

/// The C# writes every map of Dark Souls II for Scholar of the First Sin, every one of Dark Souls for the PC, and the
/// events of Nightreign in the layout of an older version.
fn as_the_reference(mut map: MapFile) -> MapFile {
    match &mut map {
        MapFile::DS1(msb) => msb.big_endian = false,
        MapFile::NR(msb) => msb.events.version = 78,
        MapFile::DS2(msb) => msb.format = ds2::MapFormat::DarkSouls2Scholar,
        _ => {}
    }
    map
}

fn poses(map: &mut MapFile) -> Option<&mut dyn MsbParam> {
    let name = if matches!(map, MapFile::DS2(_)) { "PartPoses" } else { "PartsPoses" };
    map.param_mut(name).filter(|param| !param.kinds().is_empty())
}

fn add_all(param: &mut dyn MsbParam, values: &[ObjectValue]) {
    values.iter().for_each(|value| param.insert(param.len(), value).unwrap());
}

#[test]
fn maps_are_saved_as_the_reference_saves_them() {
    let cases: Vec<SaveCase> = json("saves");
    assert_eq!(cases.len(), 13);
    for SaveCase { game, name, compression, renamed } in cases {
        let original = read(game, &map_bytes(&format!("{name}_original")));
        assert_eq!(original.to_bytes().unwrap(), map_bytes(&format!("{name}_original")), "{name}");
        assert_eq!(format!("{:?}", original.compression()).replace('_', ""), {
            let written = compression.replace("DCX_DFLT", "DcxDflt").replace("DCX_KRAK_MAX", "DcxKrakMax");
            written.replace('_', "")
        });

        let mut empty = as_the_reference(MapFile::for_saving(&original));
        // The C# loses them, but they are there again with the poses
        match &mut empty {
            MapFile::DS2(msb) => assert!(!std::mem::take(&mut msb.bone_names.names).is_empty()),
            MapFile::DS3(msb) => assert!(!std::mem::take(&mut msb.bone_names.names).is_empty()),
            _ => {}
        }
        assert!(empty.to_bytes().unwrap() == map_bytes(&format!("{name}_empty")), "{name}");

        // In place, as a map that isn't open is saved
        let saved = map_bytes(&format!("{name}_saved"));
        let mut edited = original.clone();
        edit(&mut edited, &renamed);
        assert_eq!(edited.rebuild_models(MAP), [""; 0], "{name}");
        assert!(as_the_reference(edited.clone()).to_bytes().unwrap() == saved, "{name}");

        // Without a change it stays as it is
        let mut unchanged = read(game, &edited.to_bytes().unwrap());
        assert_eq!(unchanged.rebuild_models(MAP), [""; 0], "{name}");
        assert!(unchanged.to_bytes().unwrap() == edited.to_bytes().unwrap(), "{name}");

        // From the objects of the map, as the Map Editor saves it
        let mut map = MapFile::for_saving(&original);
        add_all(map.regions_mut(), &snapshots(edited.regions()));
        add_all(map.events_mut(), &snapshots(edited.events()));
        add_all(map.parts_mut(), &snapshots(edited.parts()));
        if let Some(poses) = poses(&mut map) {
            add_all(poses, &snapshots(self::poses(&mut edited.clone()).unwrap()));
        }
        let loaded = entries(original.models()).map(|model| (model.name().to_owned(), Some(snapshot(model))));
        let used = renamed.iter().filter(|(part, _)| *part != "removed").map(|(_, model)| (model.clone(), None));
        assert_eq!(map.add_models(MAP, loaded.chain(used)).unwrap(), [""; 0], "{name}");
        assert!(as_the_reference(map.clone()).to_bytes().unwrap() == saved, "{name}");
        assert_eq!(map, edited, "{name}");
    }
}

#[test]
fn a_save_keeps_what_the_reference_forgets() {
    // The byte order of a console and the format of the first Dark Souls II
    let written = |game, name| {
        let bytes = MapFile::for_saving(&read(game, &map_bytes(name))).to_bytes().unwrap();
        read(game, &bytes)
    };
    assert!(matches!(written(ProjectType::DS1R, "ds1r_original"), MapFile::DS1(msb) if msb.big_endian));
    assert!(matches!(written(ProjectType::DS1, "ds1_original"), MapFile::DS1(msb) if !msb.big_endian));
    let format = |game, name| match written(game, name) {
        MapFile::DS2(msb) => msb.format,
        _ => unreachable!(),
    };
    assert_ne!(format(ProjectType::DS2, "ds2_original"), ds2::MapFormat::DarkSouls2Scholar);
    assert_eq!(format(ProjectType::DS2S, "ds2s_original"), ds2::MapFormat::DarkSouls2Scholar);

    // The versions of params. That of the events of Nightreign decides what is in the file
    assert!(matches!(written(ProjectType::NR, "nr_original"), MapFile::NR(msb) if msb.events.version == 80));
    for game in FORMATS {
        let mut map = MapFile::new(game).unwrap();
        let versions = |map: &MapFile| map.params().iter().map(|(_, param)| param.version()).collect::<Vec<_>>();
        let usual = versions(&map);
        match &mut map {
            MapFile::ER(msb) => (msb.parts.version, msb.layers.version) = (72, 34),
            MapFile::NR(msb) => (msb.models.version, msb.routes.version) = (77, 77),
            MapFile::AC6(msb) => (msb.events.version, msb.regions.version) = (51, 45),
            MapFile::DB_NT(msb) => (msb.events.version, msb.regions.version) = (65, 1),
            MapFile::SDT(msb) => (msb.models.version, msb.bone_names.version) = (34, 1),
            // Only read when asserts are ignored
            MapFile::DS3(msb) => (msb.regions.version, msb.parts_poses.version) = (4, 1),
            MapFile::DS2(msb) => (msb.parts.version, msb.part_poses.version) = (6, 1),
            MapFile::BB(msb) => (msb.models.version, msb.parts.version) = (4, 4),
            MapFile::DS1(msb) => (msb.events.version, msb.regions.version) = (1, 1),
            MapFile::DES(msb) => (msb.trees.version, msb.regions.version) = (1, 1),
        }
        let expected = versions(&map);
        assert_ne!(expected, usual);
        let bytes = MapFile::for_saving(&map).to_bytes().unwrap();
        let options = ReadOptions { ignore_asserts: true, dcx_fallback: None };
        assert_eq!(versions(&MapFile::read(game, &bytes, &options).unwrap()), expected, "{game:?}");
    }
}

#[test]
fn a_loaded_model_without_a_rule_stays() {
    let mut map = MapFile::new(ProjectType::BB).unwrap();
    let other = model(&map, "Other|l000001|somewhere");
    map.models_mut().insert(0, &other).unwrap();
    for (index, (name, model)) in
        [("a", "l000001"), ("b", "x1"), ("c", "x1"), ("d", ""), ("e", "m1")].iter().enumerate()
    {
        let mut part = ObjectValue::new(map.parts().describe_kind(0).unwrap());
        sb_fields::set(&mut part, "Name", Value::String((*name).to_owned())).unwrap();
        sb_fields::set(&mut part, "ModelName", Value::String((*model).to_owned())).unwrap();
        map.parts_mut().insert(index, &part).unwrap();
    }
    let expected = ["MapPiece|m1|N:\\SPRJ\\data\\Model\\map\\m24_01_00_00\\sib\\m1A24.sib", "Other|l000001|somewhere"];
    assert_eq!(map.rebuild_models(MAP), ["x1"]);
    assert_eq!(models(&map), expected);
    // The second time nothing changes
    assert_eq!(map.rebuild_models(MAP), ["x1"]);
    assert_eq!(models(&map), expected);

    let missing = map.missing_references().unwrap();
    assert_eq!(
        missing.iter().map(|missing| (missing.index, missing.name.as_str())).collect::<Vec<_>>(),
        [(1, "x1"), (2, "x1")]
    );
    assert!(map.to_bytes().unwrap_err().message.contains("x1"));
    for index in [2, 1] {
        map.parts_mut().remove(index);
    }
    let written = map.to_bytes().unwrap();
    assert_eq!(models(&read(ProjectType::BB, &written)), expected);
}

// ---- Entries apart from their map ----

#[test]
fn a_map_is_the_same_after_its_entries_were_taken_out() {
    let mut others: Option<MapEntries> = None;
    for game in FORMATS {
        let name = format!("{}_original", format!("{game:?}").to_lowercase());
        let data = map_bytes(&name.replace("ds2s", "ds2"));
        let mut map = read(game, &data);
        let expected = map.to_bytes().unwrap();
        let MapEntries { models, parts, regions, events, part_poses } = map.take_entries();
        assert_eq!(map.parts().len() + map.regions().len() + map.events().len() + map.models().len(), 0);
        assert_eq!(part_poses.is_empty(), !matches!(game, ProjectType::DS2S | ProjectType::DS3), "{game:?}");
        let entries = MapEntries { models, parts, regions, events, part_poses };
        let lists = [&entries.models, &entries.parts, &entries.regions, &entries.events, &entries.part_poses];
        for entry in lists.into_iter().flatten() {
            assert!(map.accepts(entry.as_ref()));
            map.add_entry(entry.copy_entry().as_ref()).unwrap();
        }
        assert!(map.to_bytes().unwrap() == expected, "{game:?}");

        if let Some(others) = others.replace(entries) {
            for entry in others.parts.iter().chain(&others.models) {
                assert!(!map.accepts(entry.as_ref()));
                assert_eq!(map.add_entry(entry.as_ref()).unwrap_err().code, ErrorCode::Invalid);
            }
            assert!(map.to_bytes().unwrap() == expected, "{game:?}");
        }
    }
}

#[test]
fn games_without_a_reader_are_refused() {
    for game in [ProjectType::DB, ProjectType::Undefined] {
        assert!(!MapFile::is_supported(game));
        assert_eq!(MapFile::new(game).unwrap_err().code, ErrorCode::Unsupported);
        // Whatever the data is: its compression may not be supported either
        for data in [&map_bytes("er_original")[..], b"DCX\0", b""] {
            let error = MapFile::read(game, data, &ReadOptions::default()).unwrap_err();
            assert_eq!(error.code, ErrorCode::Unsupported);
            assert!(error.message.contains(&format!("{game:?}")), "{error:?}");
        }
    }
    assert!(ProjectType::GAMES.into_iter().filter(|game| MapFile::is_supported(*game)).count() == 12);
}

#[test]
fn settings_say_how_strictly_to_read() {
    let mut settings = Settings::default();
    assert_eq!(read_options(ProjectType::ER, &settings), ReadOptions::default());
    settings.program.System_Ignore_Read_Asserts = true;
    settings.program.System_Apply_DCX_Heuristic = true;
    for game in ProjectType::GAMES {
        use ProjectType::*;
        // `DCX.Decompress`
        let fallback = match game {
            DS1 | DS1R | DS2 | DS2S => Some(DcxType::DcxDflt10000_24_9),
            BB | DS3 => Some(DcxType::DcxDflt10000_44_9),
            SDT => Some(DcxType::DcxDflt11000_44_9),
            ER => Some(DcxType::DcxDflt11000_44_9_15),
            _ => None,
        };
        assert_eq!(
            read_options(game, &settings),
            ReadOptions { ignore_asserts: true, dcx_fallback: fallback },
            "{game:?}"
        );
    }
}

// ---- A project on disk ----

fn put(folder: &Path, path: &str, data: &[u8]) {
    let file = folder.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, data).unwrap();
}

struct World {
    folder: PathBuf,
    shared: Shared,
    model: ProjectModel,
}

impl World {
    /// With empty files, that the project lists.
    fn new(game: ProjectType, files: &[&str]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("sb-maps-read-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        files.iter().for_each(|file| put(&folder, file, b""));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        Self { folder, shared, model }
    }

    fn put(&self, path: &str, data: &[u8]) {
        put(&self.folder, path, data);
    }

    /// The names of the files in the project.
    fn files(&self) -> Vec<String> {
        let folder = self.folder.join("project/map/mapstudio");
        let files = fs::read_dir(folder).into_iter().flatten();
        let mut files: Vec<_> = files.map(|file| file.unwrap().file_name().to_str().unwrap().to_owned()).collect();
        files.sort();
        files
    }

    fn reader(&self) -> MapReader {
        let localization = self.shared.get::<Localization>();
        let text: Text = Arc::new(move |key, arguments| {
            let arguments: Vec<_> =
                arguments.iter().map(|argument| argument as &dyn sb_settings::localization::Argument).collect();
            localization.format(key, &arguments)
        });
        MapReader::new(&self.model, &self.shared.get::<Settings>(), &text)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn maps_of_a_project_are_listed() {
    let folder = "project/map/mapstudio";
    let files = ["m99_00_00_00", "autoroute/m99_01_00_00"].map(|name| format!("{folder}/{name}.msb.dcx"));
    let mut world = World::new(ProjectType::ER, &[&files[0], &files[1]]);
    let model = &mut world.model;
    let maps = maps(model);
    let names: Vec<_> = maps.iter().map(|map| map.name.as_str()).collect();
    assert!(names.len() > 1000 && names.contains(&"m99_00_00_00") && !names.contains(&"m99_01_00_00"));
    assert_eq!(map_names(model), names);
    for map in &maps[..50] {
        assert_eq!(find_map(model, &map.name).as_ref(), Some(map));
    }
    let stormveil = find_map(model, "m10_00_00_00").unwrap();
    assert_eq!(stormveil.path.as_str(), "/map/mapstudio/m10_00_00_00.msb.dcx");
    assert!(!stormveil.alias.is_empty());
    assert_eq!(stormveil.alias, map_alias(model, "M10_00_00_00"));
    assert_eq!((find_map(model, "M10_00_00_00"), find_map(model, "")), (None, None));

    model.descriptor.enable_map_editor = false;
    assert_eq!(map_names(model), [""; 0]);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Messages {
    missing: String,
    damaged: String,
    unreadable: String,
}

#[test]
fn maps_are_read_and_saved_in_a_project() {
    let world = World::new(ProjectType::ER, &[]);
    let map = find_map(&world.model, MAP).unwrap_or_else(|| {
        // Not one of the game's
        let mut map = find_map(&world.model, "m10_00_00_00").unwrap();
        map.path = map.path.parent().join(&format!("{MAP}.msb.dcx")).unwrap();
        map.name = MAP.to_owned();
        map
    });
    let reader = world.reader();
    let messages: Messages = json("messages");

    let error = reader.read(&map).unwrap_err();
    assert_eq!((error.code, error.message), (ErrorCode::Io, messages.missing));
    let error = read_map(&world.model, &map, &ReadOptions::default()).unwrap_err();
    assert!(error.code == ErrorCode::Io && error.message.contains(map.path.as_str()), "{error:?}");
    let project_file = "project/map/mapstudio/m24_01_00_00.msb.dcx";
    world.put(project_file, b"not a map");
    let error = reader.read(&map).unwrap_err();
    assert_eq!((error.code, error.message.as_str()), (ErrorCode::Invalid, messages.damaged.as_str()));
    assert!(error.details.as_ref().unwrap().contains(map.path.as_str()) && error.details.unwrap().lines().count() == 2);
    fs::remove_file(world.folder.join(project_file)).unwrap();
    // As on a drive that was pulled out
    let folders = ["project", "gone"].map(|folder| world.folder.join(folder));
    fs::rename(&folders[0], &folders[1]).unwrap();
    let error = reader.read(&map).unwrap_err();
    assert_eq!((error.code, error.message), (ErrorCode::Io, messages.unreadable));
    fs::rename(&folders[1], &folders[0]).unwrap();

    // The game's, until the project has its own
    let original = map_bytes("er_original");
    world.put("game/map/mapstudio/m24_01_00_00.msb.dcx", &fixture("er_original.msb.dcx"));
    let mut edited = reader.read(&map).unwrap();
    assert_eq!(edited, read(ProjectType::ER, &original));
    let cases: Vec<SaveCase> = json("saves");
    edit(&mut edited, &cases.iter().find(|case| case.name == "er").unwrap().renamed);
    write_map(&world.model, &map, &mut edited, &WriteOptions::default()).unwrap();
    assert_eq!(world.files(), ["m24_01_00_00.msb.dcx"]);
    let written = fs::read(world.folder.join(project_file)).unwrap();
    let (data, compression) = dcx::decompress(&written).unwrap();
    assert!(data == map_bytes("er_saved") && compression == DcxType::DcxDflt10000_44_9);
    let edited_again = read(ProjectType::ER, &edited.to_bytes().unwrap());
    assert_eq!(reader.read(&map).unwrap(), edited_again);
    assert_eq!(read_map(&world.model, &map, &ReadOptions::default()).unwrap(), edited_again);
    assert_eq!(reader.read_vanilla(&map).unwrap(), read(ProjectType::ER, &original));
    assert_eq!(
        read_vanilla_map(&world.model, &map, &ReadOptions::default()).unwrap(),
        read(ProjectType::ER, &original)
    );

    // One that can't be written leaves the file as it is
    let part = edited.parts_mut().entry_mut(0).unwrap();
    sb_fields::set(part, "ModelName", Value::String("x1".to_owned())).unwrap();
    let error = write_map(&world.model, &map, &mut edited, &WriteOptions::default()).unwrap_err();
    assert!(error.message.contains("x1") && error.details.unwrap().contains(map.path.as_str()));
    assert!(fs::read(world.folder.join(project_file)).unwrap() == written);
    assert_eq!(world.files(), ["m24_01_00_00.msb.dcx"]);

    // The last version stays beside it
    let mut again = read(ProjectType::ER, &original);
    write_map(&world.model, &map, &mut again, &WriteOptions::default()).unwrap();
    assert_eq!(world.files(), ["m24_01_00_00.msb.dcx", "m24_01_00_00.msb.dcx.prev"]);
    assert!(fs::read(world.folder.join(format!("{project_file}.prev"))).unwrap() == written);
    assert!(fs::read(world.folder.join(project_file)).unwrap() == again.to_compressed_bytes().unwrap());
}

struct Open(Vec<u8>);

impl OpenMaps for Open {
    fn read(&self, _project: &Project, map: &str) -> Option<Arc<MapSnapshot>> {
        (map == MAP).then(|| Arc::new(MapSnapshot { map: map.to_owned(), version: 7, bytes: self.0.clone() }))
    }
}

#[test]
fn an_open_map_comes_before_the_saved_one() {
    let world = World::new(ProjectType::DS3, &[]);
    let mut map = find_map(&world.model, "m30_00_00_00").unwrap();
    world.put("project/map/mapstudio/m30_00_00_00.msb.dcx", &fixture("ds3_original.msb.dcx"));
    let project = Project::new(ProjectId(1), world.shared.clone());
    assert!(open_map(&project, MAP).is_none());
    world.shared.provide::<dyn OpenMaps>(Arc::new(Open(map_bytes("ds3_saved"))));
    assert!(open_map(&project, &map.name).is_none());

    let reader = world.reader();
    let saved = read(ProjectType::DS3, &map_bytes("ds3_original"));
    assert_eq!(reader.read_open_or_saved(&map, open_map(&project, &map.name).as_deref()).unwrap(), saved);
    map.name = MAP.to_owned();
    let open = open_map(&project, &map.name).unwrap();
    let edited = read(ProjectType::DS3, &map_bytes("ds3_saved"));
    assert_eq!(reader.read_open_or_saved(&map, Some(&open)).unwrap(), edited);
    let broken = MapSnapshot { bytes: vec![0; 9], ..MapSnapshot::clone(&open) };
    let error = reader.read_open_or_saved(&map, Some(&broken)).unwrap_err();
    assert_eq!(error.message, format!("Failed to read MSB file: {}", map.path.as_str()));

    // As strictly as the user wants
    let mut odd = saved.clone();
    let MapFile::DS3(msb) = &mut odd else { unreachable!() };
    msb.regions.version = 4;
    let open = MapSnapshot { bytes: odd.to_bytes().unwrap(), ..broken };
    assert_eq!(reader.read_open_or_saved(&map, Some(&open)).unwrap_err().code, ErrorCode::Invalid);
    world.shared.update(|settings: &mut Settings| settings.program.System_Ignore_Read_Asserts = true);
    assert_eq!(world.reader().read_open_or_saved(&map, Some(&open)).unwrap(), odd);
}

/// The one test here that depends on the folder of the library, which is a setting of the whole process.
#[test]
fn without_oodle_no_map_of_armored_core_is_written() {
    if oodle::is_available() {
        return;
    }
    let world = World::new(ProjectType::AC6, &[]);
    let map = maps(&world.model).into_iter().next().unwrap();
    let mut edited = read(ProjectType::AC6, &map_bytes("ac6_original"));
    let error = write_map(&world.model, &map, &mut edited, &WriteOptions::default()).unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
    assert!(error.message.contains(&oodle::library_file_name(8)), "{error:?}");
    assert_eq!(world.files(), [""; 0]);
}
