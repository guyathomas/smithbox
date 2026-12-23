//! `tests/fixtures/param_assets` is made by `parity-app/Generators/ParamAssets.cs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Instant;

use ed_param::assets::{ParamAssets, ParamMeta};
use sb_contract::{Descriptor, ProjectType};
use sb_params::ParamDef;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, OpenOptions, ProjectFiles, Warning};
use sb_settings::{Assets, ParamEditorSettings, Settings};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

fn fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_assets").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// `Append` of the generator: without members that are null, empty, false or zero, sorted by name.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(members) => {
            let mut members: Vec<_> = members.iter().collect();
            members.sort_by(|(first, _), (second, _)| first.encode_utf16().cmp(second.encode_utf16()));
            let mut text = "{".to_owned();
            for (name, value) in members {
                let value = canonical(value);
                if !matches!(value.as_str(), "" | "[]" | "{}" | "0" | "false") {
                    text += &format!("{name}:{value}\n");
                }
            }
            text + "}"
        }
        Value::Array(items) => format!("[{}]", items.iter().map(|item| canonical(item) + ",").collect::<String>()),
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn hash(value: &Value) -> String {
    let hash = canonical(value)
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

fn meta_json(meta: &ParamMeta) -> Value {
    let mut json = serde_json::to_value(meta).unwrap();
    for field in json["fields"].as_array_mut().unwrap() {
        for alias in ["flagAlias", "movieAlias"] {
            if !field[alias].is_null() {
                field[alias]["show"] = true.into();
            }
        }
    }
    json
}

fn sorted<'a, T: Serialize + 'a>(items: impl IntoIterator<Item = (&'a String, &'a T)>) -> Value {
    let items: BTreeMap<_, _> = items.into_iter().collect();
    json!(items.into_values().collect::<Vec<_>>())
}

/// As the generator's `Lists`.
fn lists(assets: &ParamAssets) -> BTreeMap<&'static str, Value> {
    let annotation = |a: &ed_param::assets::ParamAnnotation| {
        json!({
            "Param": a.param, "Name": a.name, "Description": a.description, "Fields": a.fields.values().collect::<Vec<_>>()
        })
    };
    let annotations: BTreeMap<_, _> = assets
        .annotations
        .iter()
        .map(|(language, types)| (language, types.iter().map(|(t, a)| (t, annotation(a))).collect::<BTreeMap<_, _>>()))
        .collect();
    let table_names: BTreeMap<_, _> = assets
        .table_names
        .iter()
        .map(|(param, names)| {
            let entries: Vec<_> = names.iter().map(|(id, name)| json!({ "ID": id, "Name": name })).collect();
            (param, json!({ "Param": param, "Entries": entries }))
        })
        .collect();
    BTreeMap::from([
        ("typeInfo", json!(assets.type_info)),
        ("annotations", json!(annotations)),
        ("enums", sorted(&assets.enums)),
        ("rowNameLanguages", json!(assets.row_name_languages)),
        ("annotationLanguages", json!(assets.annotation_languages)),
        ("graphs", json!(assets.graph_annotations)),
        ("rowFmgs", json!(assets.row_fmg_annotations.values().collect::<Vec<_>>())),
        ("icons", sorted(&assets.icon_configurations)),
        ("tableParams", json!(assets.table_params)),
        ("tableNames", json!(table_names.into_values().collect::<Vec<_>>())),
        ("reloader", sorted(&assets.reloader_offsets)),
        ("categories", sorted(&assets.categories)),
        ("commutativity", sorted(&assets.commutativity_groups)),
        ("fieldReferences", sorted(&assets.field_reference_groups)),
        ("layouts", sorted(&assets.layouts)),
    ])
}

fn load(
    game: ProjectType,
    project: Option<&ProjectFiles>,
    settings: &ParamEditorSettings,
) -> (ParamAssets, Vec<Warning>) {
    ParamAssets::load_from(game, &Assets::path("PARAM"), project, settings, &english())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Shipped {
    metas: BTreeMap<String, String>,
    lists: BTreeMap<String, String>,
}

#[test]
fn every_game_loads_as_in_csharp() {
    let games: BTreeMap<String, Shipped> = fixture("games.json");
    assert_eq!(games.len(), ProjectType::GAMES.len());
    let mut wrong = Vec::new();
    for game in ProjectType::GAMES {
        let start = Instant::now();
        let (assets, warnings) = load(game, None, &ParamEditorSettings::default());
        println!("{game}: {} paramdefs in {:?}", assets.defs.len(), start.elapsed());
        // These have the param type of another file
        let expected = if game == ProjectType::DB { 4 } else { 0 };
        assert_eq!(warnings.len(), expected, "{game}: {warnings:#?}");

        let shipped = &games[game.folder()];
        assert!(assets.defs.keys().all(|name| assets.meta(name).is_some()));
        assert_eq!(assets.defs.len(), shipped.metas.len());
        for (param_type, expected) in &shipped.metas {
            let meta = assets.meta(param_type).unwrap();
            assert_eq!(meta.fields.len(), assets.def(param_type).unwrap().fields.len());
            if hash(&meta_json(meta)) != *expected {
                wrong.push(format!("{game} META {param_type}"));
            }
        }
        for (name, list) in lists(&assets) {
            if hash(&list) != shipped.lists[name] {
                wrong.push(format!("{game} {name}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_row_names_of_every_game_load() {
    for game in ProjectType::GAMES {
        for language in load(game, None, &ParamEditorSettings::default()).0.row_name_languages {
            let folder = Assets::path("PARAM");
            let files = fs::read_dir(folder.join(game.folder()).join("Param Row Names").join(&language.folder));
            let files = files.map_or(0, Iterator::count);
            let read = |param| ParamAssets::read_row_names(game, &folder, &language.folder, param, &english());
            let (names, warnings) = read(None);
            assert_eq!((names.len(), warnings), (files, Vec::new()), "{game} {}", language.name);
            if let Some(name) = names.keys().next() {
                assert_eq!(read(Some(name)).0.keys().collect::<Vec<_>>(), [name]);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MetaCases {
    def: String,
    cases: Vec<MetaCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MetaCase {
    text: String,
    meta: Option<Value>,
}

#[test]
fn unusual_meta_is_read_as_in_csharp() {
    let MetaCases { def, cases } = fixture("meta_cases.json");
    let def = ParamDef::from_xml(def.as_bytes(), true).unwrap();
    for case in cases {
        let meta = ParamMeta::from_xml(case.text.as_bytes(), &def).ok().map(|(meta, _)| meta_json(&meta));
        let text = |meta: Option<Value>| meta.map(|meta| canonical(&meta));
        assert_eq!(text(meta), text(case.meta), "{}", case.text);
    }
}

/// A project folder that is removed at the end.
struct TempProject(PathBuf);

impl TempProject {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder =
            std::env::temp_dir().join(format!("param-assets-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn put(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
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

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn settings(addition: bool, replace: bool) -> ParamEditorSettings {
    ParamEditorSettings {
        Param_Editor_Enable_Param_Enum_Override: replace,
        Param_Editor_Enable_Param_Enum_Addition: addition,
        Param_Editor_Enable_Param_Category_Override: replace,
        Param_Editor_Enable_Param_Category_Addition: addition,
        Param_Editor_Enable_Param_Commutativity_Group_Override: replace,
        Param_Editor_Enable_Param_Commutativity_Group_Addition: addition,
        Param_Editor_Enable_Param_Field_Reference_Group_Override: replace,
        Param_Editor_Enable_Param_Field_Reference_Group_Addition: addition,
        Param_Editor_Enable_Param_Field_Layout_Override: replace,
        Param_Editor_Enable_Field_Layout_Addition: addition,
        Param_Editor_Enable_Icon_Configuration_Override: replace,
        Param_Editor_Enable_Icon_Configuration_Addition: addition,
        Param_Editor_Enable_Graph_Annotation_Override: replace,
        Param_Editor_Enable_Graph_Annotation_Addition: addition,
        Param_Editor_Enable_Row_FMG_Annotation_Override: replace,
        Param_Editor_Enable_Row_FMG_Annotation_Addition: addition,
        ..ParamEditorSettings::default()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfProject {
    files: BTreeMap<String, String>,
    results: Vec<Overlay>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Overlay {
    addition: bool,
    r#override: bool,
    lists: BTreeMap<String, String>,
}

#[test]
fn files_of_the_project_count_as_in_csharp() {
    let OfProject { files, results } = fixture("project.json");
    let project = TempProject::new();
    for (path, text) in &files {
        project.put(path, text);
    }
    // Not JSON files, and C# would read them
    project.put(".smithbox/Assets/PARAM/NR/Param Enums/first.json.prev", "{\"Key\":\"OLD\"}");
    let opened = project.open();
    for Overlay { addition, r#override, lists: expected } in results {
        let (assets, warnings) = load(ProjectType::NR, Some(&opened), &settings(addition, r#override));
        let damaged: Vec<_> = warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(damaged.len(), usize::from(addition), "{warnings:#?}");
        assert!(damaged.iter().all(|message| message.ends_with("/Param Enums/damaged.json")), "{damaged:?}");

        for (name, list) in lists(&assets) {
            // There C# lets the app's file replace the project's
            if addition && !r#override && matches!(name, "graphs" | "rowFmgs") {
                continue;
            }
            assert_eq!(hash(&list), expected[name], "{name}, addition {addition}, override {}", r#override);
        }
        if addition && !r#override {
            assert_eq!(assets.enums["ATKPARAM_ATKATTR_TYPE"].option("1").unwrap().name("English"), "From the project");
            assert_eq!(assets.graph_annotations[0].x, "project");
            assert_eq!(assets.row_fmg_annotations["New"].fmg_base, "b");
            assert!(assets.row_fmg_annotations.len() > 1);
        }
    }
}

#[test]
fn meta_of_the_project_is_only_used_when_it_replaces_the_apps() {
    let folder = ".smithbox/Assets/PARAM/DES/Param Meta";
    let own = "<PARAMMETA XmlVersion=\"0\"><Self Wiki=\"mine\" /></PARAMMETA>";
    let project = TempProject::new();
    let defs = Assets::path("PARAM/DES/Defs");
    let name = fs::read_dir(&defs).unwrap().next().unwrap().unwrap().file_name().into_string().unwrap();
    let param_type = ParamDef::from_xml(&fs::read(defs.join(&name)).unwrap(), true).unwrap().param_type;
    // In another case, which on Windows is the same file
    let path = format!("{folder}/{}", name.to_uppercase());
    project.put(&path, own);
    let opened = project.open();

    let mut settings = ParamEditorSettings::default();
    let (app, _) = load(ProjectType::DES, Some(&opened), &settings);
    assert_ne!(app.meta(&param_type).unwrap().wiki, "mine");
    assert_eq!(fs::read_dir(project.0.join(folder)).unwrap().count(), 1, "nothing is written without the setting");

    settings.Param_Editor_Enable_Param_Meta_Override = true;
    for _ in 0..2 {
        let (own_meta, warnings) = load(ProjectType::DES, Some(&opened), &settings);
        assert_eq!(warnings, []);
        assert_eq!(own_meta.meta(&param_type).unwrap().wiki, "mine");
        assert!(own_meta.meta.iter().all(|(name, meta)| *name == param_type || app.meta(name) == Some(meta)));
    }
    assert_eq!(fs::read_to_string(project.0.join(&path)).unwrap(), own, "the user's file stays");
    let count = |folder: &Path| fs::read_dir(folder).unwrap().count();
    assert_eq!(count(&project.0.join(folder)), count(&Assets::path("PARAM/DES/Param Meta")));
}

/// Its files could be there all the same, and copies of the app's would replace them.
#[cfg(unix)]
#[test]
fn meta_isnt_copied_into_a_folder_that_cant_be_listed() {
    let project = TempProject::new();
    project.put(".smithbox/Assets/PARAM/DES/other.txt", "");
    let folder = project.0.join(".smithbox/Assets/PARAM/DES/Param Meta");
    std::os::unix::fs::symlink(&folder, &folder).unwrap();
    let settings = ParamEditorSettings { Param_Editor_Enable_Param_Meta_Override: true, ..Default::default() };
    let (assets, warnings) = load(ProjectType::DES, Some(&project.open()), &settings);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let (app, _) = load(ProjectType::DES, None, &ParamEditorSettings::default());
    assert_eq!(assets.meta, app.meta, "the app's are used meanwhile");
}

#[test]
fn nothing_is_there() {
    let folder = TempProject::new();
    let settings = ParamEditorSettings::default();
    let (assets, warnings) = ParamAssets::load_from(ProjectType::ER, &folder.0, None, &settings, &english());
    assert!(assets.defs.is_empty());
    assert_eq!(warnings.len(), 1);
    assert_eq!(assets.row_name_languages[0].folder, "English");
    assert_eq!(assets.annotation("X", "y", "English"), None);
}

#[test]
fn the_first_of_equal_files_is_the_one_windows_lists_first() {
    let folder = TempProject::new();
    for (file, name) in [("a_b.json", "second"), ("AB.json", "first")] {
        let text = format!(r#"{{"Key":"k","Names":[{{"Language":"English","Text":"{name}"}}]}}"#);
        folder.put(&format!("ER/Param Enums/{file}"), &text);
    }
    let settings = ParamEditorSettings::default();
    let (assets, _) = ParamAssets::load_from(ProjectType::ER, &folder.0, None, &settings, &english());
    assert_eq!(assets.enums["k"].name("English"), "first");
}

#[test]
fn damaged_files_leave_the_others() {
    let folder = TempProject::new();
    let def = |name: &str, fields: &str| {
        format!(
            "<PARAMDEF XmlVersion=\"3\"><ParamType>{name}</ParamType><DataVersion>1</DataVersion><BigEndian>False</BigEndian>\
             <Unicode>True</Unicode><FormatVersion>203</FormatVersion><Fields>{fields}</Fields></PARAMDEF>"
        )
    };
    folder.put("ER/Defs/A.xml", &def("A", "<Field Def=\"s32 x\"/>"));
    folder.put("ER/Defs/B.xml", "<PARAMDEF");
    folder.put("ER/Defs/C.xml", &def("C", "<Field Def=\"s32 x\"/><Field Def=\"s32 y\"/>"));
    folder.put("ER/Param Meta/A.xml", &"<a>".repeat(100_000));
    folder.put(
        "ER/Param Meta/C.xml",
        "<PARAMMETA XmlVersion=\"0\"><Field><x Refs=\"A+z\"/><y IsBool=\"\"/></Field></PARAMMETA>",
    );
    let settings = ParamEditorSettings::default();
    let (assets, warnings) = ParamAssets::load_from(ProjectType::ER, &folder.0, None, &settings, &english());
    assert_eq!(assets.defs.keys().collect::<Vec<_>>(), ["A", "C"]);
    assert_eq!(warnings.len(), 3, "{warnings:#?}");
    assert_eq!(assets.meta("A").unwrap().fields.len(), 1);
    assert!(assets.meta("C").unwrap().field("y").unwrap().is_bool);
    assert!(assets.meta("C").unwrap().field("x").unwrap().refs.is_empty());
}

#[test]
fn an_open_project_loads() {
    let folder = TempProject::new();
    folder.put("game/a.txt", "");
    folder.put(
        "project/.smithbox/Assets/PARAM/DES/Param Categories/new.json",
        "{\"Key\":\"NEW\",\"DisplayNames\":[{\"Language\":\"English\",\"Name\":\"New\"}],\"Params\":[\"Bullet\"]}",
    );
    let descriptor = Descriptor {
        project_type: ProjectType::DES,
        project_path: folder.0.join("project").display().to_string(),
        data_path: folder.0.join("game").display().to_string(),
        ..Descriptor::default()
    };
    let (settings, text) = (Settings::default(), english());
    let (model, _) = ProjectModel::open(&descriptor, &settings, &text, |_| Ok(())).unwrap();
    let (assets, warnings) = ParamAssets::load(&model, &settings, &text);
    assert_eq!(warnings, []);
    assert_eq!(assets.categories.get_index(0).unwrap().1.name("English"), "New");
    assert!(!assets.defs.is_empty());
}
