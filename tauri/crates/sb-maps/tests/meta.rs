//! `tests/fixtures/meta` is made by `parity-app/Generators/MapMeta.cs`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, UNIX_EPOCH};

use sb_contract::{Descriptor, ErrorCode, ProjectType};
use sb_fields::{FieldType, TypeRef};
use sb_maps::meta::{
    AssetMaskSection, DisplayGroupPresetList, FieldMeta, FilterType, MapData, MapGroupEntry, MapGroups, MapGroupsList,
    MapListFilterCollection, MapListFilterSet, MapMeta, ParamScope, PinnedMapList, ProjectList, Reference,
    RenamedInGroup,
};
use sb_maps::read::MapFile;
use sb_msb::Msb;
use sb_project::vfs::{english, OpenOptions, ProjectFiles, Warning};
use sb_settings::Assets;
use serde::Deserialize;
use serde_json::{json, Value};

/// The same as in the generator.
const ODD: &str = "Zoë's \"q\" <a> & b+c \\ / \t\n\u{1}\u{7f}` 日本 \u{1F600} \u{2028}\u{a0} é";

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/meta").join(name)
}

fn fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    serde_json::from_slice(&fs::read(fixture_path(name)).unwrap()).unwrap()
}

/// As the generator's `Hash`. Files checked out on Windows have other line breaks.
fn hash(lines: impl IntoIterator<Item = String>) -> String {
    let text: String = lines.into_iter().map(|line| line.replace("\r\n", "\n") + "\n").collect();
    let hash = text
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

/// As the generator's `Line`.
fn line(field: Option<&FieldMeta>) -> String {
    let Some(field) = field else { return "-".to_owned() };
    let references = |references: &[Reference]| {
        let one = |reference: &Reference| {
            let condition = reference.condition.as_ref().map(|(field, value)| format!("({field}={value})"));
            format!("{}+{}{}", reference.name, reference.offset, condition.unwrap_or_default())
        };
        references.iter().map(one).collect::<Vec<_>>().join(",")
    };
    let flags = [
        field.is_bool,
        field.is_padding,
        field.is_unknown,
        field.is_obsolete,
        field.is_hidden,
        field.is_array,
        field.is_index,
        field.is_position,
        field.is_rotation,
        field.is_scale,
        field.is_entity_id,
        field.particle_alias,
        field.sound_alias,
        field.flag_alias,
        field.talk_alias,
        field.has_spawn_states,
        field.is_model,
    ];
    [
        field.alt_name.clone().unwrap_or_default(),
        field.wiki.clone(),
        references(&field.param_refs),
        match field.param_scope {
            ParamScope::Game => "",
            ParamScope::Area => "BankParam",
            ParamScope::Map => "MapParam",
            ParamScope::MapObjects => "ObjectInstanceParam",
        }
        .to_owned(),
        references(&field.fmg_refs),
        field.enum_name.clone().unwrap_or_default(),
        field.own_enum.iter().flat_map(|own| &own.options).map(|(value, name)| format!("{value}={name};")).collect(),
        flags.map(|flag| if flag { "1" } else { "0" }).concat(),
        field.esd_ref.clone().unwrap_or_default(),
    ]
    .join("|")
}

fn load_meta(game: ProjectType) -> MapMeta {
    let (meta, warnings) = MapMeta::load(game, &english());
    assert_eq!(warnings, [], "{game}");
    meta
}

/// The names of the fields in a META file, without the code that is tested.
fn fields_in(path: &Path) -> Vec<String> {
    let text = fs::read_to_string(path).unwrap();
    let xml = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).unwrap();
    let fields = xml.root_element().children().find(|node| node.has_tag_name("Field")).unwrap();
    let mut names: Vec<_> =
        fields.children().filter(|node| node.is_element()).map(|node| node.tag_name().name().to_owned()).collect();
    names.sort();
    names
}

#[test]
fn the_meta_of_every_game_is_as_in_csharp() {
    let games: BTreeMap<String, BTreeMap<String, String>> = fixture("files.json");
    assert_eq!(games.len(), ProjectType::GAMES.len());
    let mut wrong = Vec::new();
    let mut count = 0;
    for game in ProjectType::GAMES {
        let meta = load_meta(game);
        for (key, expected) in &games[game.folder()] {
            let (list, name) = key.split_once('_').unwrap();
            let path = Assets::path("MSB").join(game.folder()).join("Meta").join(list).join(format!("{name}.xml"));
            let class =
                if list == "Param" { meta.param(name) } else { meta.class(&format!("SoulsFormats.{list}+{name}")) };
            let fields = fields_in(&path).into_iter().map(|name| {
                let line = line(class.field(&name));
                format!("{name}|{line}")
            });
            if hash([class.wiki().to_owned()].into_iter().chain(fields)) != *expected {
                wrong.push(format!("{game} {key}"));
            }
            count += 1;
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(count, 522);
}

/// The types of the entries of a map, and of the objects in them.
fn entry_types(game: ProjectType) -> BTreeMap<String, TypeRef> {
    fn add(types: &mut BTreeMap<String, TypeRef>, desc: TypeRef) {
        if types.insert(desc.name.to_string(), desc.clone()).is_none() {
            desc.visible().for_each(|(_, field)| add_field(types, &field.ty));
        }
    }
    fn add_field(types: &mut BTreeMap<String, TypeRef>, ty: &FieldType) {
        match ty.element().unwrap_or(ty).required() {
            FieldType::Object(desc) => add(types, desc.clone()),
            FieldType::AnyOf(_, kinds) => kinds.iter().for_each(|desc| add(types, desc.clone())),
            _ => {}
        }
    }
    let mut types = BTreeMap::new();
    if let Ok(map) = MapFile::new(game) {
        for (_, param) in map.params() {
            (0..param.kinds().len()).for_each(|kind| add(&mut types, param.describe_kind(kind).unwrap()));
        }
    }
    types
}

/// `GetFieldMeta` for every property of every class, in the order of `MapPropertyCache`.
#[test]
fn every_field_of_every_entry_is_found_as_in_csharp() {
    let games: BTreeMap<String, BTreeMap<String, String>> = fixture("types.json");
    let mut wrong = Vec::new();
    for game in ProjectType::GAMES {
        let meta = load_meta(game);
        let types = entry_types(game);
        let expected = &games[game.folder()];
        assert!(types.keys().eq(expected.keys()), "{game}: {:?}", types.keys());
        for (name, desc) in &types {
            let class = meta.class(name);
            let fields = desc.visible().map(|(_, field)| {
                assert_eq!(meta.field(name, &field.name), class.field(&field.name));
                format!("{}|{}", field.name, line(class.field(&field.name)))
            });
            let found = hash([class.wiki().to_owned()].into_iter().chain(fields));
            if expected[name] != found {
                wrong.push(format!("{game} {name}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sample {
    game: String,
    r#type: Option<String>,
    param: Option<String>,
    field: String,
    meta: String,
    wiki: String,
}

#[test]
fn single_fields_are_as_in_csharp() {
    let samples: Vec<Sample> = fixture("samples.json");
    assert!(samples.len() > 15);
    for sample in samples {
        let meta = load_meta(sample.game.parse().unwrap());
        let class = match (&sample.r#type, &sample.param) {
            (Some(name), _) => meta.class(name),
            (_, param) => meta.param(param.as_ref().unwrap()),
        };
        let name = format!("{:?} {:?} {}", sample.r#type, sample.param, sample.field);
        assert_eq!(line(class.field(&sample.field)), sample.meta, "{name}");
        assert_eq!(class.wiki(), sample.wiki, "{name}");
    }
}

#[test]
fn names_that_are_no_class_have_no_meta() {
    let meta = load_meta(ProjectType::ER);
    for owner in ["", ".", "+", "Part+Enemy", "SoulsFormats.", "SoulsFormats.MSBE", "SoulsFormats.+", "a..Part"] {
        assert_eq!(meta.field(owner, "EntityID"), None, "{owner}");
    }
}

#[test]
fn params_of_a_map() {
    let refs = |name: &str| vec![Reference { name: name.to_owned(), offset: 0, condition: None }];
    let params = |param_scope, map: &str| {
        FieldMeta { param_refs: refs("Bank"), param_scope, ..FieldMeta::default() }.params(map)
    };
    assert_eq!(params(ParamScope::Game, "m10_01_00_00"), ["Bank"]);
    assert_eq!(params(ParamScope::Area, "m10_01_00_00"), ["m10_Bank"]);
    assert_eq!(params(ParamScope::Area, "m15_01_00_00"), ["m51_1_Bank"]);
    assert_eq!(params(ParamScope::Area, "日"), ["日_Bank"]);
    assert_eq!(params(ParamScope::Area, "é日"), ["é日_Bank"]);
    assert_eq!(params(ParamScope::Map, "m10_02_00_00"), ["Bank_m10_02_00_00"]);
    let objects = ["mapobjectinstanceparam_m10_02_00_00", "treasureboxparam_m10_02_00_00"];
    assert_eq!(params(ParamScope::MapObjects, "M10_02_00_00"), objects);
    let none = FieldMeta { param_scope: ParamScope::MapObjects, ..FieldMeta::default() };
    assert_eq!(none.params("m10_02_00_00"), [""; 0]);
}

/// A folder that is removed at the end.
struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder =
            std::env::temp_dir().join(format!("map-meta-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn put(&self, path: &str, text: impl AsRef<[u8]>) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap().replace("\r\n", "\n")
    }

    /// Every file in it.
    fn files(&self) -> BTreeSet<String> {
        fn add(folder: &Path, root: &Path, files: &mut BTreeSet<String>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, root, files);
                } else {
                    files.insert(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut files = BTreeSet::new();
        add(&self.0, &self.0, &mut files);
        files
    }

    fn open(&self) -> ProjectFiles {
        let descriptor = Descriptor {
            project_type: ProjectType::Undefined,
            project_path: self.0.display().to_string(),
            data_path: self.0.display().to_string(),
            ..Descriptor::default()
        };
        let options = OpenOptions { prefer_loose: false, dictionaries: PathBuf::new(), text: english() };
        ProjectFiles::open(&descriptor, &options, |_, _| Ok(())).unwrap().0
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    text: String,
    lines: Option<Vec<String>>,
}

#[test]
fn unusual_meta_is_read_as_in_csharp() {
    let assets = TempFolder::new();
    for Case { text, lines } in fixture::<Vec<Case>>("cases.json") {
        assets.put("ER/Meta/Part/Test.xml", &text);
        let (meta, warnings) = MapMeta::load_from(&assets.0, ProjectType::ER, &english());
        let class = meta.class("SoulsFormats.MSBE+Part+Test");
        let Some(lines) = lines else {
            // C# reads no META at all then. Elements that say nothing are left out without a warning here
            let is_harmless = [r#"ParamRef="""#, r#"ParamRef="A,,B""#, r#"<Option Value="1"/>"#]
                .iter()
                .any(|part| text.contains(part));
            assert_eq!(warnings.len(), usize::from(!is_harmless), "{text}\n{warnings:#?}");
            continue;
        };
        assert_eq!(warnings, [], "{text}");
        assert_eq!(class.wiki(), lines[0]);
        for expected in &lines[1..] {
            let (name, _) = expected.split_once('|').unwrap();
            assert_eq!(format!("{name}|{}", line(class.field(name))), *expected, "{text}");
            assert_ne!(class.field(name).unwrap().alt_name.as_deref(), Some(""), "{text}");
        }
        assert_eq!(class.field("b").is_some(), lines.iter().any(|line| line.starts_with("b|")), "{text}");
    }
}

#[test]
fn a_damaged_file_costs_only_itself() {
    let assets = TempFolder::new();
    let project = TempFolder::new();
    let fields = r#"<a AltName="A"/><b ParamRef="X+y"/><a AltName="B"/>"#;
    let text = format!("\u{feff}<MSBMETA XmlVersion=\"0\"><Field>{fields}</Field></MSBMETA>");
    assets.put("ER/Meta/Part/Part.xml", text);
    assets.put("ER/Meta/Part/Enemy.xml", "<MSBMETA XmlVersion=\"0\"><Field>");
    assets.put("ER/Meta/Part/Deep.xml", format!("<MSBMETA XmlVersion=\"0\">{}", "<a>".repeat(100_000)));
    assets.put(
        "ER/Meta/Part/Nested.xml",
        format!("<MSBMETA XmlVersion=\"0\">{}{}</MSBMETA>", "<a>".repeat(248), "</a>".repeat(248)),
    );
    assets.put("ER/Meta/Part/Bytes.xml", [0xFF, 0xFE, 0x00]);
    assets.put("ER/Meta/Part/notes.txt", "not a META file");
    assets.put("ER/SpeedTreeAssets.json", "{\"Entries\":[1]}");
    assets.put("ER/GrassAssets.json", "{\"Entries\":[\"AEG001\"]}");
    assets.put("ER/Asset Masks/a.json", "[]");
    assets.put("ER/Asset Masks/b.json", "{\"model\":\"AEG002\",\"section_one\":null}");
    assets.put("ER/Asset Masks/c.json", "null");
    const GROUPS: &str = ".smithbox/MSB/Map Groups.json";
    project.put(GROUPS, "damaged");
    let (data, warnings) = MapData::load_from(&assets.0, ProjectType::ER, &project.open(), &english());

    let details = |warning: &Warning| {
        let details = warning.error.as_ref().unwrap().details.clone().unwrap();
        Path::new(&details).file_name().unwrap().to_string_lossy().into_owned()
    };
    let files: Vec<_> = warnings.iter().map(details).collect();
    let meta = ["Bytes.xml", "Deep.xml", "Enemy.xml", "Part.xml", "Part.xml"];
    assert_eq!(files, [&meta[..], &["a.json", "SpeedTreeAssets.json", "Map Groups.json"]].concat());
    let field = |name| data.meta.field("SoulsFormats.MSBE+Part+Enemy", name).and_then(|field| field.alt_name.clone());
    assert_eq!((field("a").as_deref(), field("b")), (Some("A"), None));
    assert_eq!(data.asset_masks.keys().collect::<Vec<_>>(), ["AEG002"]);
    assert!(data.grass.contains("aeg001") && !data.speed_trees.contains("1"));
    assert_eq!(project.files(), BTreeSet::from([GROUPS.to_owned()]), "loading must not write");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Lists {
    files: BTreeMap<String, String>,
    lists: BTreeMap<String, ListsOfGame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListsOfGame {
    asset_masks: String,
    spawn_states: String,
    speed_trees: usize,
    grass: usize,
    names: String,
}

#[test]
fn the_lists_of_every_game_are_as_in_csharp() {
    let Lists { files, lists } = fixture("lists.json");
    let empty = TempFolder::new();
    let own = TempFolder::new();
    for (path, text) in &files {
        own.put(path, text);
    }
    // Not JSON files, and C# would read them
    own.put(".smithbox/Assets/MSB/ER/Asset Masks/a.json.bak", "{\"model\":\"BAK\"}");
    for (key, expected) in &lists {
        let (game, is_own) = key.split_once(' ').map_or((key.as_str(), false), |(game, _)| (game, true));
        let game: ProjectType = game.parse().unwrap();
        let project = if is_own { &own } else { &empty };
        let (data, warnings) = MapData::load(game, &project.open(), &english());
        assert_eq!(warnings.len(), usize::from(key == "DS2S project"), "{key}: {warnings:#?}");

        let section = |entries: &[AssetMaskSection]| {
            entries
                .iter()
                .map(|entry| format!("{}={}", entry.mask, entry.name))
                .chain([String::new()])
                .collect::<Vec<_>>()
        };
        let masks = data.asset_masks.iter().collect::<BTreeMap<_, _>>().into_iter().flat_map(|(model, entry)| {
            let sections = [&entry.section_one, &entry.section_two, &entry.section_three];
            [model.clone()].into_iter().chain(sections.into_iter().flat_map(|entries| section(entries)))
        });
        assert_eq!(hash(masks), expected.asset_masks, "{key}");
        let states = data.spawn_states.iter().collect::<BTreeMap<_, _>>().into_iter().flat_map(|(id, entry)| {
            let states = entry.states.iter().map(|state| format!("{}={}", state.value, state.name));
            [format!("{id} {}", entry.name)].into_iter().chain(states)
        });
        assert_eq!(hash(states), expected.spawn_states, "{key}");

        for (file, names, count) in
            [("SpeedTreeAssets", &data.speed_trees, expected.speed_trees), ("GrassAssets", &data.grass, expected.grass)]
        {
            let path = Assets::path("MSB").join(game.folder()).join(format!("{file}.json"));
            let json: Value = fs::read(path).map_or(Value::Null, |data| serde_json::from_slice(&data).unwrap());
            let entries: Vec<_> = json["Entries"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            assert_eq!(entries.len(), count, "{key} {file}");
            assert!(
                entries.iter().all(|name| names.contains(name) && names.contains(&name.to_uppercase())),
                "{key} {file}"
            );
            assert!(!names.contains("") && !names.contains("nothing"));
        }

        let folder = Assets::path("MSB").join(game.folder()).join("Map Object Names");
        let folder = if is_own { own.0.join(".smithbox/Project/Map Object Names") } else { folder };
        let mut entries = Vec::new();
        let mut paths: Vec<_> = fs::read_dir(folder).into_iter().flatten().map(|entry| entry.unwrap().path()).collect();
        paths.sort();
        for path in paths {
            let json: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            let map = json["Name"].as_str().unwrap();
            entries.push(map.to_owned());
            for entry in json["Entries"].as_array().unwrap() {
                let (id, name) = (entry["ID"].as_str().unwrap(), entry["Name"].as_str().unwrap());
                entries.push(format!("{id}={name}"));
                assert!(name.is_empty() || data.object_names.get(map, id).is_some());
            }
        }
        assert_eq!(hash(entries), expected.names, "{key}");
    }
}

#[test]
fn of_two_entries_with_the_same_key_the_first_file_counts() {
    let project = TempFolder::new();
    // Windows gives the files by their names in upper case, where _ comes after the letters
    for (file, id) in [("a.JSON", "1"), ("B.json", "1"), ("_.json", "2"), ("Z.json", "2")] {
        let path = format!(".smithbox/Assets/MSB/DS2S/Spawn States/{file}");
        project.put(&path, json!({ "id": id, "name": file }).to_string());
    }
    let (data, _) = MapData::load(ProjectType::DS2S, &project.open(), &english());
    assert_eq!((&data.spawn_states["1"].name[..], &data.spawn_states["2"].name[..]), ("a.JSON", "Z.json"));
}

#[test]
fn spawn_states_go_by_the_start_of_the_id() {
    let (data, _) = MapData::load(ProjectType::DS2S, &TempFolder::new().open(), &english());
    let name = |row| data.spawn_states_of(row).map(|entry| entry.name.as_str());
    assert_eq!((name(100_100), name(1000), name(100)), (Some("Goblin"), Some("Goblin"), None));
    assert_eq!((name(-1), name(0), name(i32::MIN), name(999_000)), (None, None, None, None));
}

fn saved(name: &str) -> String {
    fs::read_to_string(fixture_path(name)).unwrap().replace("\r\n", "\n")
}

#[test]
fn object_names_are_saved_as_in_csharp() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Twice {
        text: String,
        names: BTreeMap<String, String>,
    }
    const FOLDER: &str = ".smithbox/Project/Map Object Names";
    let folder = TempFolder::new();
    let project = folder.open();
    let text = |map: &str| folder.text(&format!("{FOLDER}/{map}.json"));
    let load = || MapData::load(ProjectType::ER, &project, &english()).0.object_names;

    let mut names = load();
    assert_eq!(names.get("m10_01_00_00", "教会入口"), Some("church entrance"));
    names.set("m10_01_00_00", "教会穴", ODD);
    names.set("m10_01_00_00", ODD, "new").save(&project).unwrap();
    assert_eq!(text("m10_01_00_00"), saved("names/shipped.json"));
    assert_eq!((names.get("m10_01_00_00", "教会穴"), names.get("m10_01_00_00", ODD)), (Some(ODD), Some("new")));

    names.set("m99_00_00_00", "a", "A").save(&project).unwrap();
    assert_eq!(text("m99_00_00_00"), saved("names/new_map.json"));
    assert!(names.rename_object("m99_00_00_00", "x", "b").is_none());
    assert!(names.rename_object("m99_00_00_00", "a", "a").is_none());
    assert!(names.rename_object("m98_00_00_00", "a", "b").is_none());
    names.rename_object("m99_00_00_00", "a", "b").unwrap().save(&project).unwrap();
    assert_eq!(text("m99_00_00_00"), saved("names/renamed.json"));
    assert_eq!((names.get("m99_00_00_00", "a"), names.get("m99_00_00_00", "b")), (None, Some("A")));
    assert_eq!(names.set("../../x", "a", "b").save(&project).unwrap_err().code, ErrorCode::Invalid);

    // Now that the project has names, those of the program aren't used any more
    assert_eq!(load().get("m11_10_00_00", "宝死体000"), None);
    assert_eq!(load().get("m10_01_00_00", ODD), Some("new"));

    let Twice { text: twice, names: before } = fixture("names.json");
    folder.put(&format!("{FOLDER}/m10_00_00_00.json"), twice);
    let mut names = load();
    for (object, name) in before {
        assert_eq!(names.get("m10_00_00_00", &object).unwrap_or_default(), name);
    }
    names.set("m10_00_00_00", "a", "5").save(&project).unwrap();
    assert_eq!(text("m10_00_00_00"), saved("names/twice.json"));
}

#[test]
fn the_file_named_after_the_map_wins() {
    const FOLDER: &str = ".smithbox/Project/Map Object Names";
    let folder = TempFolder::new();
    let file = |map: &str, name: &str| json!({ "Name": map, "Entries": [{ "ID": "a", "Name": name }] }).to_string();
    folder.put(&format!("{FOLDER}/a.json"), file("m10", "of a"));
    folder.put(&format!("{FOLDER}/m10.json"), file("m10", "of m10"));
    folder.put(&format!("{FOLDER}/z.json"), file("m10", "of z"));
    folder.put(&format!("{FOLDER}/b.json"), file("m11", "of b"));
    folder.put(&format!("{FOLDER}/c.json"), file("m11", "of c"));
    let (data, warnings) = MapData::load(ProjectType::ER, &folder.open(), &english());
    assert_eq!(warnings, []);
    assert_eq!((data.object_names.get("m10", "a"), data.object_names.get("m11", "a")), (Some("of m10"), Some("of b")));
}

#[test]
fn a_file_that_does_not_name_its_map_is_for_the_map_it_is_named_after() {
    const FILE: &str = ".smithbox/Project/Map Object Names/m10.json";
    let folder = TempFolder::new();
    folder.put(FILE, r#"{"Name":null,"Entries":[{"ID":"a","Name":"A"}]}"#);
    let project = folder.open();
    let (mut data, warnings) = MapData::load(ProjectType::ER, &project, &english());
    assert_eq!((data.object_names.get("m10", "a"), warnings.len()), (Some("A"), 0));
    data.object_names.set("m10", "b", "B").save(&project).unwrap();
    let entries = json!([{ "ID": "a", "Name": "A" }, { "ID": "b", "Name": "B" }]);
    let written: Value = serde_json::from_str(&folder.text(FILE)).unwrap();
    assert_eq!(written, json!({ "Name": "m10", "Entries": entries }));
}

#[test]
fn selection_groups_are_saved_as_in_csharp() {
    const FILE: &str = ".smithbox/MSB/Map Groups.json";
    let folder = TempFolder::new();
    let project = folder.open();
    MapGroupsList::default().save(&project).unwrap();
    assert_eq!(folder.text(FILE), saved("groups/empty.json"));

    let mut groups = MapGroupsList::default();
    let group = |guid: &str, name: &str, objects: &[&str]| MapGroupEntry {
        guid: guid.to_owned(),
        name: name.to_owned(),
        objects: objects.iter().map(|&name| name.to_owned()).collect(),
        ..MapGroupEntry::default()
    };
    groups.add("m10_00_00_00", group("1-2", ODD, &["a", "b", "c"]));
    groups.add("m10_00_00_00", group("3", "Empty", &[]));
    groups.maps.insert(ODD.to_owned(), MapGroups { map: ODD.to_owned(), ..MapGroups::default() });
    groups.save(&project).unwrap();
    assert_eq!(folder.text(FILE), saved("groups/full.json"));
    assert_eq!(MapGroupsList::load(&project, &english()), (groups.clone(), Vec::new()));

    let mut changed = groups.clone();
    assert_eq!(changed.remove("m10_00_00_00", "1-2").unwrap().guid, "1-2");
    assert_eq!(changed.remove("m10_00_00_00", "1-2"), None);
    assert_eq!(changed.of("m10_00_00_00").iter().map(|group| &group.guid[..]).collect::<Vec<_>>(), ["3"]);
    assert_eq!(changed.of("m13_00_00_00"), []);

    let renamed = groups.renamed("m10_00_00_00", &renames(&[("a", "z")]));
    assert_eq!(groups.rename("m10_00_00_00", renamed).len(), 1);
    assert_eq!(groups.of("m10_00_00_00")[0].objects, ["z", "b", "c"]);
    // The C# puts the new name at the end
    groups.maps[0].groups[0].objects.rotate_left(1);
    groups.save(&project).unwrap();
    assert_eq!(folder.text(FILE), saved("groups/renamed.json"));
}

fn renames(names: &[(&str, &str)]) -> HashMap<String, String> {
    names.iter().map(|(old, new)| ((*old).to_owned(), (*new).to_owned())).collect()
}

#[test]
fn renamed_objects_keep_their_places_in_selection_groups() {
    const MAP: &str = "m10_00_00_00";
    let mut groups = MapGroupsList::default();
    let lists: [(&str, &str, &[&str]); 5] = [
        (MAP, "1", &["x", "a", "y"]),
        (MAP, "2", &["b"]),
        // "c" is no object of the map any more
        (MAP, "3", &["c", "b", "a", "a"]),
        (MAP, "4", &["x"]),
        ("m11_00_00_00", "1", &["a", "b"]),
    ];
    for (map, guid, objects) in lists {
        let objects = objects.iter().map(|name| (*name).to_owned()).collect();
        groups.add(map, MapGroupEntry { guid: guid.to_owned(), objects, ..MapGroupEntry::default() });
    }
    let names = |groups: &MapGroupsList| -> Vec<String> {
        groups.maps.values().flat_map(|map| &map.groups).map(|group| group.objects.join(" ")).collect()
    };
    let old = groups.clone();

    // Two trade their names
    let renamed = groups.renamed(MAP, &renames(&[("a", "b"), ("b", "a"), ("x", "x")]));
    let back = groups.rename(MAP, renamed);
    assert_eq!(names(&groups), ["x b y", "a", "c a b b", "x", "a b"]);
    assert_eq!(groups.rename(MAP, back).len(), 5);
    assert_eq!(groups, old);

    // A name that was there already stays when the other one goes back
    let renamed = groups.renamed(MAP, &renames(&[("b", "c")]));
    let back = groups.rename(MAP, renamed);
    assert_eq!(names(&groups), ["x a y", "c", "c c a a", "x", "a b"]);
    let mut changed = groups.clone();
    groups.rename(MAP, back.clone());
    assert_eq!(groups, old);

    // The user took an object out of one group since, and deleted another
    changed.maps[0].groups[2].objects.remove(0);
    changed.remove(MAP, "2");
    let place = RenamedInGroup { guid: "3".to_owned(), index: 0, old: "b".to_owned(), new: "c".to_owned() };
    assert_eq!(changed.rename(MAP, back), std::slice::from_ref(&place));
    assert_eq!(names(&changed), ["x a y", "b a a", "x", "a b"]);

    assert_eq!(groups.renamed("m12_00_00_00", &renames(&[("a", "b")])), []);
    assert_eq!(groups.rename("m12_00_00_00", vec![place]), []);
}

#[test]
fn display_group_presets_are_saved_as_in_csharp() {
    const FILE: &str = ".smithbox/MSB/Display Groups.json";
    let folder = TempFolder::new();
    let project = folder.open();
    let mut presets = DisplayGroupPresetList::default();
    presets.store("First", vec![1, 0, u32::MAX, 4]);
    presets.store(ODD, Vec::new());
    presets.store("FIRST", vec![5]);
    presets.save(&project).unwrap();
    assert_eq!(folder.text(FILE), saved("presets/stored.json"));
    assert_eq!(presets.find("fIRST").unwrap().groups, [5]);
    assert_eq!((presets.remove("first").unwrap().name.as_str(), presets.remove("first")), ("First", None));
    presets.save(&project).unwrap();
    assert_eq!(folder.text(FILE), saved("presets/removed.json"));
}

#[test]
fn map_list_filters_are_saved_as_in_csharp() {
    const FILE: &str = ".smithbox/MSB/Map List Filters.json";
    let folder = TempFolder::new();
    let project = folder.open();
    let mut filters = MapListFilterCollection::default();
    filters.save(&project).unwrap();
    assert_eq!(folder.text(FILE), saved("filters/empty.json"));
    filters.entries.push(MapListFilterSet {
        id: "0f8fad5b-d9cb-469f-a165-70867728950e".to_owned(),
        r#type: FilterType::Any,
        name: ODD.to_owned(),
        entries: vec!["m10.*".to_owned(), String::new()],
        ..MapListFilterSet::default()
    });
    filters.entries.push(MapListFilterSet::default());
    filters.save(&project).unwrap();
    assert_eq!(folder.text(FILE), saved("filters/full.json"));
}

/// Reads each text of a fixture, changes the list and compares what is saved.
fn check_reread<T: ProjectList>(name: &str, change: impl Fn(&mut T)) {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Reread {
        text: String,
        saved: String,
    }
    let cases: Vec<Reread> = fixture(name);
    assert!(!cases.is_empty());
    for Reread { text, saved } in cases {
        let folder = TempFolder::new();
        let path = T::PATH.trim_start_matches('/');
        folder.put(path, &text);
        let project = folder.open();
        let (mut list, warnings) = T::load(&project, &english());
        assert_eq!(folder.files().len(), 1, "loading must not write");
        change(&mut list);
        list.save(&project).unwrap();
        if text.contains("\"list\"") {
            // C# loses the member that it doesn't know
            assert_eq!(folder.text(path), "{\n  \"List\": {},\n  \"list\": {\n    \"a\": {}\n  }\n}");
        } else {
            assert_eq!(folder.text(path), saved, "{name}: {text}");
        }

        // What couldn't be read isn't lost
        let copy = fs::read_to_string(folder.0.join(format!("{path}.bak"))).ok();
        assert_eq!(copy, (!warnings.is_empty()).then(|| text.clone()), "{name}: {text}");
        if let [warning] = &warnings[..] {
            assert!(warning.message.contains(path), "{}", warning.message);
        }
    }
}

#[test]
fn odd_files_of_a_project_are_read_as_in_csharp() {
    check_reread("groups.json", |_: &mut MapGroupsList| {});
    check_reread("presets.json", |_: &mut DisplayGroupPresetList| {});
    check_reread("filters.json", |_: &mut MapListFilterCollection| {});
    check_reread("pins.json", |pins: &mut PinnedMapList| {
        pins.maps.insert(ODD.to_owned());
    });
}

#[test]
fn members_of_a_newer_version_are_kept() {
    fn check<T: ProjectList>(json: &Value) {
        let folder = TempFolder::new();
        let project = folder.open();
        folder.put(T::PATH.trim_start_matches('/'), json.to_string());
        let (list, warnings) = T::load(&project, &english());
        assert_eq!(warnings, []);
        list.save(&project).unwrap();
        let written: Value = serde_json::from_str(&folder.text(T::PATH.trim_start_matches('/'))).unwrap();
        assert_eq!(written, *json);
    }
    let new = json!({ "a": [1, 2.5, null, "日本"], "b": u64::MAX });
    let group = json!({ "GUID": "1", "Name": "", "Objects": ["a"], "New": new });
    check::<MapGroupsList>(
        &json!({ "List": { "m10": { "MapID": "m10", "Groups": [group], "New": new } }, "New": new }),
    );
    let preset = json!({ "Name": "a", "Groups": [1], "New": new });
    check::<DisplayGroupPresetList>(&json!({ "Presets": [preset], "LastUsed": "", "New": new }));
    check::<PinnedMapList>(&json!({ "Maps": ["m10"], "New": new }));
    let filter = json!({ "ID": "x", "Type": 1, "Name": "", "Entries": ["a"], "New": new });
    check::<MapListFilterCollection>(&json!({ "Entries": [filter], "New": new }));

    const FILE: &str = ".smithbox/Project/Map Object Names/m10.json";
    let folder = TempFolder::new();
    let project = folder.open();
    folder.put(
        FILE,
        json!({ "Name": "m10", "Entries": [{ "ID": "a", "Name": "A", "New": new }], "New": new }).to_string(),
    );
    let mut names = MapData::load(ProjectType::ER, &project, &english()).0.object_names;
    names.set("m10", "a", "B").save(&project).unwrap();
    let expected = json!({ "Name": "m10", "Entries": [{ "ID": "a", "Name": "B", "New": new }], "New": new });
    assert_eq!(serde_json::from_str::<Value>(&folder.text(FILE)).unwrap(), expected);
}

#[test]
fn an_unchanged_file_is_not_written_again() {
    let folder = TempFolder::new();
    let project = folder.open();
    let file = folder.0.join(PinnedMapList::PATH.trim_start_matches('/'));
    let modified = || fs::metadata(&file).unwrap().modified().unwrap();
    let mut pins = PinnedMapList::default();
    pins.save(&project).unwrap();
    let old = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
    pins.save(&project).unwrap();
    assert_eq!(modified(), old);
    pins.maps.insert("m10_00_00_00".to_owned());
    pins.save(&project).unwrap();
    assert_ne!(modified(), old);
}

#[test]
fn a_better_copy_is_kept_too() {
    const FILE: &str = ".smithbox/MSB/Pinned Maps.json";
    let folder = TempFolder::new();
    let project = folder.open();
    folder.put(FILE, "damaged");
    folder.put(&format!("{FILE}.bak"), "{\"Maps\":[\"m10\"]}");
    PinnedMapList::default().save(&project).unwrap();
    assert_eq!(folder.text(&format!("{FILE}.bak")), "damaged");
    assert_eq!(folder.text(&format!("{FILE}.bak.prev")), "{\"Maps\":[\"m10\"]}");
    folder.put(FILE, "damaged");
    PinnedMapList::default().save(&project).unwrap();
    assert_eq!(folder.text(&format!("{FILE}.bak.prev")), "{\"Maps\":[\"m10\"]}");
}

#[test]
fn the_data_can_be_shared_between_threads() {
    fn check<T: Send + Sync>() {}
    check::<MapData>();
}
