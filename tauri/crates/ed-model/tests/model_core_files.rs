//! `tests/fixtures/model_core` is made by `parity-app/Generators/VisualModelCore.cs`: small models of Demon's Souls with
//! what C# saves after an edit, the field names it reads, and Data Transfer files.

mod world;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

use ed_model::model_core::flver0::{only_flver_file, ModelFile};
use ed_model::model_core::transfer::{TransferDummy, TransferFile, TransferMaterial, TransferTexture};
use ed_model::model_core::*;
use ed_model::model_edits::DeleteObjects;
use sb_assets::flver::flver0::Flver0;
use sb_assets::flver::flver2::{FaceSet, Flver2, Material, Texture};
use sb_assets::flver::Dummy;
use sb_containers::binder::{Bxf4, FileFlags};
use sb_containers::{decompress, write_file, BinderFile, Bnd3, DcxType, ReadOptions};
use sb_contract::{ErrorCode, ProjectType, SaveScope};
use sb_edit::Edit as _;
use sb_io::{SoulsFile, Vector3};
use sb_project::vfs::{self, FileSystem, Listed, Text, VfsPath};
use sb_settings::{json, Settings};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use world::{bank, World};

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model_core").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// The key and what is filled in.
fn keys() -> Text {
    Arc::new(|key, arguments| [&[key], arguments].concat().join(" "))
}

fn base64<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Vec<u8>>, D::Error> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    Ok(Option::<String>::deserialize(from)?.map(|text| {
        let groups = text.trim_end_matches('=').as_bytes().chunks(4);
        let bytes = groups.map(|group| {
            let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
            bits.to_be_bytes()[1..group.len()].to_vec()
        });
        bytes.collect::<Vec<_>>().concat()
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    game: String,
    compression: DcxType,
    #[serde(deserialize_with = "base64")]
    input: Option<Vec<u8>>,
    /// The input as C# holds it.
    #[serde(default, deserialize_with = "base64")]
    flver2: Option<Vec<u8>>,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edit {
    ops: Vec<Op>,
    /// C# doesn't know that the model was read from a FLVER0.
    #[serde(default)]
    without_origin: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    is_same: bool,
    #[serde(deserialize_with = "base64")]
    saved: Option<Vec<u8>>,
}

/// As in the generator.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Op {
    kind: String,
    a: i32,
    b: i32,
}

fn apply(flver: &mut Flver2, op: &Op) {
    let (a, b) = (op.a as usize, op.b as usize);
    let flags = op.b as u32;
    let copied = |index: usize| flver.materials[index].clone();
    match op.kind.as_str() {
        "AddMaterials" => flver.materials.extend((0..b).map(|i| Material {
            name: format!("new {i}"),
            mtd: "new.mtd".into(),
            textures: vec![Texture { param_name: "g_Bumpmap".into(), path: "c.tga".into(), ..Default::default() }],
            ..Default::default()
        })),
        "CopyMaterial" => {
            let mut material = copied(a);
            material.name += "_2";
            flver.materials.insert(b, material);
        }
        "RemoveMaterial" => drop(flver.materials.remove(a)),
        "RemoveUsedMaterial" => {
            flver.materials.remove(a);
            for mesh in &mut flver.meshes {
                match mesh.material_index.cmp(&op.a) {
                    std::cmp::Ordering::Greater => mesh.material_index -= 1,
                    std::cmp::Ordering::Equal => mesh.material_index = 0,
                    std::cmp::Ordering::Less => {}
                }
            }
        }
        "MoveMaterial" => {
            let material = flver.materials.remove(a);
            flver.materials.insert(b, material);
        }
        "NameTexture" => flver.materials[a].textures[b].param_name = "g_Named".into(),
        "MeshMaterial" => flver.meshes[a].material_index = op.b,
        "CopyMesh" => flver.meshes.insert(b % flver.meshes.len(), flver.meshes[a].clone()),
        "RemoveMesh" => drop(flver.meshes.remove(a)),
        "AddLayout" => flver.buffer_layouts.push(flver.buffer_layouts[a].clone()),
        "RemoveLayout" => drop(flver.buffer_layouts.remove(a)),
        "MeshLayout" => flver.meshes[a].vertex_buffers[0].layout_index = op.b,
        "RemoveBuffers" => flver.meshes[a].vertex_buffers.clear(),
        "AddFaceSet" => flver.meshes[a].face_sets.insert(
            0,
            FaceSet { flags, triangle_strip: true, cull_backfaces: false, unk06: 3, indices: vec![2, 1, 0] },
        ),
        "RemoveFaceSet" => drop(flver.meshes[a].face_sets.remove(b)),
        "RemoveFaceSets" => flver.meshes[a].face_sets.clear(),
        "Bones" => flver.meshes[a].bone_indices = (0..op.b).map(|i| i * 3).collect(),
        "Bone" => flver.meshes[a].bone_indices.push(op.b),
        "Node" => flver.meshes[a].node_index = op.b,
        "Weights" => flver.meshes[a].use_bone_weights = b == 1,
        "Index" => flver.meshes[a].face_sets[0].indices.push(op.b),
        "Header" => {
            flver.header.big_endian ^= a == 1;
            flver.header.unicode ^= a == 1;
            flver.header.bounding_box_min = Vector3::new(op.b as f32, 0.0, 0.0);
            flver.header.bounding_box_max = Vector3::new(0.0, op.b as f32, 0.0);
        }
        "Dummy" => flver.dummies.push(Dummy { reference_id: op.b as i16, ..Default::default() }),
        other => panic!("{other}"),
    }
}

fn plain(data: Vec<u8>, compression: DcxType) -> Vec<u8> {
    if compression == DcxType::None {
        return data;
    }
    let (data, found) = decompress(&data).unwrap();
    assert_eq!(found, compression);
    data
}

fn read(game: ProjectType, data: &[u8]) -> ModelFile {
    ModelFile::read(game, data, &ReadOptions::default()).unwrap()
}

#[test]
fn models_are_converted_and_saved_as_in_csharp() {
    for case in fixture::<Vec<Case>>("flver0.json") {
        let game = ProjectType::GAMES.into_iter().find(|game| game.folder() == case.game).unwrap();
        let input = case.input.unwrap();
        let read = read(game, &input);
        assert_eq!(read.compression, case.compression, "{}", case.name);
        assert_eq!(read.origin.is_some(), game == ProjectType::DES);
        if let Some(flver2) = &case.flver2 {
            assert!(read.flver.to_bytes().unwrap() == *flver2, "{} is another FLVER2", case.name);
        }

        let input = plain(input, case.compression);
        for edit in case.edits {
            let what = format!("{} after {:?}, without origin: {}", case.name, edit.ops, edit.without_origin);
            let mut file = read.clone();
            if edit.without_origin {
                let flver = Flver2::from_bytes(case.flver2.as_ref().unwrap()).unwrap();
                file = ModelFile { flver, origin: None, compression: DcxType::None };
            }
            edit.ops.iter().for_each(|op| apply(&mut file.flver, op));
            let saved = file.write(game);
            if let Some(message) = edit.error {
                let error = saved.expect_err(&what);
                assert_eq!((error.code, error.message), (ErrorCode::Invalid, message), "{what}");
                continue;
            }
            let saved = plain(saved.unwrap_or_else(|error| panic!("{what}: {error:?}")), file.compression);
            let expected = if edit.is_same { &input } else { edit.saved.as_ref().unwrap() };
            let differs = saved.iter().zip(expected).position(|(ours, theirs)| ours != theirs);
            assert_eq!((differs, saved.len()), (None, expected.len()), "{what}");
        }
    }
}

#[test]
fn a_model_of_another_kind_is_refused() {
    let cases = fixture::<Vec<Case>>("flver0.json");
    let options = ReadOptions::default();
    let (flver0, flver2) = (cases[0].input.as_ref().unwrap(), cases[0].flver2.as_ref().unwrap());
    assert!(ModelFile::read(ProjectType::DES, flver2, &options).is_err());
    assert!(ModelFile::read(ProjectType::DS1, flver0, &options).is_err());
    assert!(ModelFile::read(ProjectType::DS1, flver2, &options).is_ok());
    for game in [ProjectType::DES, ProjectType::DS1] {
        assert!(ModelFile::read(game, &[], &options).is_err());
    }
}

/// Values of a FLVER0 that the editors don't have, and that C# loses too.
#[test]
fn what_a_save_loses() {
    let case = fixture::<Vec<Case>>("flver0.json").into_iter().find(|case| case.name == "v15_be").unwrap();
    let mut before = Flver0::from_bytes(&case.input.unwrap()).unwrap();
    before.meshes[1].bone_indices[2] = 7;
    let file = read(ProjectType::DES, &before.to_bytes().unwrap());
    let after = Flver0::from_bytes(&file.write(ProjectType::DES).unwrap()).unwrap();
    assert_eq!((before.meshes[2].dynamic, after.meshes[2].dynamic), (2, 0));
    before.meshes[2].dynamic = 0;
    // One after an unused one
    assert_eq!(before.meshes[1].bone_indices[..3], [-1, -1, 7]);
    before.meshes[1].bone_indices[2] = -1;
    assert!(before == after);
}

#[test]
fn textures_without_a_name_of_their_own_keep_none() {
    let cases = fixture::<Vec<Case>>("flver0.json");
    let names = |file: &ModelFile| -> Vec<Option<String>> {
        let saved = Flver0::from_bytes(&file.write(ProjectType::DES).unwrap()).unwrap();
        saved.materials.into_iter().flat_map(|material| material.textures).map(|texture| texture.param_name).collect()
    };
    let model = |name: &str| {
        let case = cases.iter().find(|case| case.name == name).unwrap();
        let mut file = read(ProjectType::DES, case.input.as_ref().unwrap());
        file.flver.materials.push(Material { textures: vec![Texture::default()], ..Default::default() });
        file
    };
    assert_eq!(names(&model("v10_be_unnamed")), [None, None, None, None]);
    let named = |name: &str| Some(name.to_owned());
    assert_eq!(names(&model("v14_le")), [named("g_Diffuse"), named(""), named("g_Diffuse"), named("")]);
    assert_eq!(names(&model("v0f_le_mixed")), [None, named(""), None, None]);
}

/// The model of the game brings its header, layouts and compression with it, as `ReadVanillaFlver` gives a `FLVER2` of its
/// own.
#[test]
fn a_revert_saves_the_model_of_the_game() {
    const BINDER: &str = "chr/c2000/c2000.chrbnd.dcx";
    const LOOSE: &str = "map/m02_00_00_00/m0100b0.flver.dcx";
    let cases: Vec<Case> = fixture("flver0.json");
    let input = |name: &str| cases.iter().find(|case| case.name == name).unwrap().input.clone().unwrap();
    let (game, mine) = (input("v15_be"), input("v0f_le_mixed"));
    let binder = |model: Vec<u8>| {
        let name = r"N:\DemonsSoul\data\Model\chr\c2000\c2000.flver".to_owned();
        let file = BinderFile::new(FileFlags::FLAG1, 200, Some(name), model);
        Bnd3 { files: vec![file], ..Bnd3::default() }.to_bytes().unwrap()
    };
    let loose = |model: &[u8], compression| write_file(&Flver0::from_bytes(model).unwrap(), compression).unwrap();
    let world = World::of(
        ProjectType::DES,
        &[(BINDER, binder(game.clone())), (LOOSE, loose(&game, DcxType::DcxEdge))],
        &[(BINDER, binder(mine.clone())), (LOOSE, loose(&mine, DcxType::DcxDflt10000_24_9))],
    );
    let expected = read(ProjectType::DES, &game).write(ProjectType::DES).unwrap();
    let revert = |path: &str| {
        let (file, name) = world.read(|project| {
            let bank = bank(project);
            let file = bank.containers().find(|file| file.path.as_str().to_lowercase().ends_with(path)).unwrap();
            (file.id, file.name.clone())
        });
        let model = show_model(&world.cx(), 0, file, &name).unwrap().unwrap();
        revert_to_vanilla(&world.cx(), 0).unwrap();
        assert_eq!(world.save(SaveScope::All).saved.len(), 1);
        (model, world.saved(path))
    };
    let (_, saved) = revert(LOOSE);
    let (saved, compression) = decompress(&saved).unwrap();
    assert_eq!(compression, DcxType::DcxEdge);
    assert!(saved == expected);

    let model_of = |saved: &[u8]| Bnd3::from_bytes(saved).unwrap().files.remove(0).bytes;
    let (model, saved) = revert(BINDER);
    assert!(model_of(&saved) == expected);
    // The file of the project has fewer layouts then
    let material = world.objects(model, ObjectKind::Material)[2];
    world.edit(|project| {
        let delete = DeleteObjects::new(project, model, &[material])?.unwrap();
        project.execute(history(0), Box::new(delete))
    });
    world.save(SaveScope::All);
    reload_from_disk(&world.cx(), 0).unwrap();
    let (_, saved) = revert(BINDER);
    assert!(model_of(&saved) == expected);
}

#[test]
fn the_only_model_of_a_binder() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Binder {
        names: Vec<String>,
        index: i32,
    }
    let file = |name: Option<String>| BinderFile::new(FileFlags::FLAG1, 0, name, Vec::new());
    for binder in fixture::<Vec<Binder>>("only_model.json") {
        let files: Vec<_> = binder.names.iter().map(|name| file(Some(name.clone()))).collect();
        assert_eq!(only_flver_file(&files), usize::try_from(binder.index).ok(), "{:?}", binder.names);
    }
    assert_eq!(only_flver_file(&[file(None), file(Some("a.flv".into()))]), Some(1));
}

/// Two files that are saved after the first read of one of them.
struct SavedMeanwhile {
    header: VfsPath,
    before: [Arc<[u8]>; 2],
    after: [Arc<[u8]>; 2],
    reads: AtomicUsize,
}

impl FileSystem for SavedMeanwhile {
    fn try_read(&self, path: &VfsPath) -> sb_contract::Result<Option<Arc<[u8]>>> {
        let files = if self.reads.fetch_add(1, Relaxed) == 0 { &self.before } else { &self.after };
        Ok(Some(files[usize::from(*path != self.header)].clone()))
    }
    fn exists(&self, _: &VfsPath) -> bool {
        true
    }
    fn list(&self, _: &VfsPath) -> sb_contract::Result<Vec<Listed>> {
        Ok(Vec::new())
    }
    fn source(&self, _: &VfsPath) -> Option<vfs::Source> {
        None
    }
}

/// The old header has other places than the new data.
#[test]
fn a_split_binder_that_is_saved_between_the_reads_of_its_files() {
    let pair = |sizes: [usize; 2]| {
        let file = |size| BinderFile::new(FileFlags::FLAG1, 0, Some("m10_0001.flv".into()), vec![7; size]);
        let (header, data) = Bxf4 { files: sizes.map(file).to_vec(), ..Default::default() }.write().unwrap();
        [header.into(), data.into()]
    };
    let header = VfsPath::new("model/map/m10_02_00_00.mapbhd").unwrap();
    let files = SavedMeanwhile { header, before: pair([5000, 100]), after: pair([20, 30]), reads: AtomicUsize::new(0) };
    let reading = Reading::new(ProjectType::DS2S, &Settings::default()).unwrap();
    let binder = ModelBinder::read(&files, &files.header, &reading).unwrap().unwrap();
    let read: Vec<_> = binder.files().iter().map(|file| file.bytes.len()).collect();
    assert_eq!((read, files.reads.load(Relaxed)), (vec![20, 30], 6));
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Meta {
    program: Classes,
    odd: BTreeMap<String, String>,
    read: Classes,
    failed: Vec<String>,
    lookups: Vec<Lookup>,
}

/// The fields by kind and type.
type Classes = BTreeMap<String, BTreeMap<String, serde_json::Value>>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Lookup {
    r#type: String,
    field: String,
    name: String,
    description: String,
    is_mesh_data: bool,
    has_entry: bool,
}

fn compare(meta: &ModelMeta, expected: &Classes) {
    for (kind, classes) in expected {
        for (name, fields) in classes {
            let class = meta.class(kind, name).unwrap_or_else(|| panic!("{kind} {name}"));
            assert_eq!((&class.r#type, &serde_json::to_value(&class.fields).unwrap()), (name, fields), "{kind}");
        }
        assert_eq!(meta.0[kind].len(), classes.len(), "{kind}");
    }
    assert_eq!(meta.0.len(), expected.len());
}

/// A folder that is removed again.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ed-model-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn field_names_of_the_program() {
    let (meta, warnings) = ModelMeta::load(&keys());
    assert_eq!(warnings, []);
    compare(&meta, &fixture::<Meta>("meta.json").program);

    let mesh = meta.class("FLVER", "SoulsFormats.FLVER2+Mesh").unwrap();
    assert_eq!(mesh.name("NodeIndex"), "Node Index");
    assert_eq!(mesh.name("Unheard"), "Unheard");
    assert!(mesh.field("NodeIndex").unwrap().node_ref);
    assert!(meta.class("FLVER", "SoulsFormats.FLVER2+Mesh`1[[System.Int32]]").is_some());
    assert!(meta.class("EDGE", "SoulsFormats.FLVER2+Mesh").is_none());
}

#[test]
fn odd_files_of_field_names() {
    let expected = fixture::<Meta>("meta.json");
    let temp = Temp::new("meta");
    expected.odd.iter().for_each(|(name, text)| temp.put(name, text));
    let (meta, warnings) = ModelMeta::load_from(&temp.0, &keys());
    let mut read = expected.read;
    compare(&meta, &read);
    let folder = format!("{}/", temp.0.display()).replace('\\', "/");
    let name = |message: &str| message.replace('\\', "/").replace(&folder, "");
    let mut warned: Vec<_> = warnings.iter().map(|warning| name(&warning.message)).collect();
    warned.sort_unstable();
    let failed = expected.failed.iter().map(|text| text.rsplit(' ').next().unwrap());
    // Here a type that is null is no type, as in a file without one
    let failed = failed.filter(|name| *name != "FLVER/null_type.json");
    let failed: Vec<_> = failed.map(|name| format!("MODEL_Data_Log_Failed_Model_Meta {name}")).collect();
    assert_eq!(warned, failed);

    for lookup in expected.lookups {
        let class = meta.class("FLVER", &lookup.r#type).unwrap();
        let found = (class.name(&lookup.field), class.description(&lookup.field), class.is_mesh_data(&lookup.field));
        assert_eq!(found, (&*lookup.name, &*lookup.description, lookup.is_mesh_data));
        assert_eq!(class.field(&lookup.field).is_some(), lookup.has_entry);
    }

    // Of two files with one type, the first by name counts. Those with another extension aren't read
    temp.put("CLM2/b.json", r#"{ "Type": "T", "Fields": [ { "Field": "b" } ] }"#);
    temp.put("CLM2/A.JSON", r#"{ "Type": "T", "Fields": [ { "Field": "a" } ] }"#);
    temp.put("CLM2/A.json.bak", "{");
    let (meta, _) = ModelMeta::load_from(&temp.0, &keys());
    assert!(meta.class("CLM2", "T").unwrap().field("a").is_some());
    read.insert("CLM2".into(), BTreeMap::new());
    assert_eq!(meta.0.len(), read.len());

    let (meta, warnings) = ModelMeta::load_from(&temp.0.join("missing"), &keys());
    assert_eq!((meta.0.len(), warnings), (0, vec![]));
}

#[test]
fn a_class_without_entries_keeps_the_names() {
    let class = ModelClass::default();
    assert_eq!((class.name("A"), class.description("A"), class.is_mesh_data("A")), ("A", "", false));
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Transfer {
    texts: Vec<TransferText>,
    crashing: Vec<Crashing>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TransferText {
    text: String,
    /// Read and written again, if C# reads it.
    written: Option<String>,
    /// C# says that it is no Data Transfer file.
    is_other: bool,
}

/// C# fails with it only when it is used.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Crashing {
    text: String,
    used: String,
}

#[test]
fn transfer_files_are_read_and_written_as_in_csharp() {
    let fixture = fixture::<Transfer>("transfer.json");
    for TransferText { text, written, is_other } in fixture.texts {
        match (TransferFile::read(text.as_bytes(), &keys()), written) {
            (Ok(file), Some(written)) => {
                let ours = String::from_utf8(file.write().unwrap()).unwrap();
                assert_eq!(ours, written.replace('\n', json::NEWLINE), "{text}");
            }
            (Err(error), None) => {
                assert_eq!(error.code, ErrorCode::Invalid);
                assert_eq!(error.message == "MODEL_Transfer_Not_Transfer_File", is_other, "{text}: {}", error.message);
            }
            (read, _) => panic!("{text}: {read:?}"),
        }
    }

    assert!(fixture.crashing.iter().all(|crashing| !crashing.used.is_empty()));
    let mut results = fixture.crashing.iter().map(|crashing| TransferFile::read(crashing.text.as_bytes(), &keys()));
    // A null in a list
    for _ in 0..3 {
        assert!(results.next().unwrap().is_err());
    }
    let without_items = results.next().unwrap().unwrap();
    assert_eq!(without_items.materials[0].gx.as_ref().unwrap().items, []);
    let too_large = results.next().unwrap().unwrap();
    assert_eq!(too_large.dummies[0].position, Some(vec![f32::INFINITY]));
    assert!(too_large.write().is_err());
}

#[test]
fn numbers_that_json_does_not_have_are_not_written() {
    let dummy = |numbers| TransferFile {
        dummies: vec![TransferDummy { upward: Some(numbers), ..Default::default() }],
        ..Default::default()
    };
    let material = |unk1c| TransferFile {
        materials: vec![TransferMaterial {
            textures: vec![TransferTexture { unk1c, ..Default::default() }],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(dummy(vec![f32::MAX]).write().is_ok());
    assert!(material(f32::MIN).write().is_ok());
    assert!(dummy(vec![0.0, f32::NAN]).write().is_err());
    assert!(material(f32::NEG_INFINITY).write().is_err());
}

#[test]
fn transfer_files_in_other_encodings() {
    let file = TransferFile { game: Some("日本 é".into()), ..Default::default() };
    let text = r#"{ "Game": "日本 é" }"#;
    let wide: Vec<u8> = "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    for data in [text.as_bytes().to_vec(), format!("\u{feff}{text}").into_bytes(), wide] {
        assert_eq!(TransferFile::read(&data, &keys()).unwrap(), file);
    }
}
