use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::assets::ParamAssets;
use ed_param::bank::Bank;
use ed_preview::composition::{CharacterFiles, Characters};
use flate2::read::GzDecoder;
use indexmap::IndexMap;
use sb_containers::ReadOptions;
use sb_contract::{Descriptor, ProjectType};
use sb_params::{Param, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Assets, Settings};
use serde::Deserialize;

use ed_facegen::facegen_core::FaceParams;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Fixture {
    /// Face files of all games.
    pub files: Vec<String>,
    pub games: Vec<Case>,
    pub loads: Vec<LoadOf>,
    /// The files that new faces with these names get, one after the other.
    pub names: Vec<NameOf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LoadOf {
    pub text: String,
    pub read: bool,
    pub name: Option<String>,
    pub shape: Option<Vec<f32>>,
    pub fields: Option<IndexMap<String, f64>>,
    /// Empty for what the reader of the JSON says.
    pub error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NameOf {
    pub name: String,
    pub file: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Case {
    pub game: String,
    pub params: BTreeMap<String, Vec<RowOf>>,
    pub referenced: String,
    pub users: BTreeMap<i32, Vec<String>>,
    pub missing: Vec<String>,
    pub issues: Vec<String>,
    pub all: usize,
    pub unused_faces: usize,
    pub faces: Vec<FacesOf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RowOf {
    #[serde(rename = "ID")]
    pub id: i32,
    pub name: Option<String>,
    /// In hexadecimal.
    pub data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct FacesOf {
    pub param: String,
    pub groups: Vec<GroupOf>,
    pub captions: IndexMap<String, String>,
    pub modified: Vec<Vec<String>>,
    pub imports: Vec<ImportOf>,
    pub random: Vec<RandomOf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GroupOf {
    pub title: String,
    pub fields: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ImportOf {
    pub file: usize,
    pub options: [bool; 4],
    pub values: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RandomOf {
    pub seed: i32,
    pub strength: f32,
    pub around_current: bool,
    pub parts: bool,
    pub colours: bool,
    pub locked: Vec<String>,
    /// Of the rows 1 and 8.
    pub faces: Vec<Vec<String>>,
}

/// The part of a fixture of `ed-preview` that is needed here.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Given {
    pub files: BTreeMap<String, String>,
    pub params: BTreeMap<String, Vec<GivenRow>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GivenRow {
    id: i32,
    name: String,
    fields: BTreeMap<String, f64>,
}

pub fn csharp() -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/facegen_core.json.gz");
    serde_json::from_reader(GzDecoder::new(fs::File::open(path).unwrap())).unwrap()
}

/// A folder for a test, which runs beside the others.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-facegen-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A version with all fields.
const NEWEST: u64 = u64::MAX;

fn empty(version: u64, game: &str, name: &str) -> Param {
    let def = fs::read(Assets::path(&format!("PARAM/{game}/Defs/{name}.xml"))).unwrap();
    Param::from_paramdef(Arc::new(ParamDef::from_xml(&def, true).unwrap()), false, version).unwrap()
}

pub fn given_param(version: u64, game: &str, name: &str, rows: &[GivenRow]) -> Param {
    let mut param = empty(version, game, name);
    for row in rows {
        let mut new = param.new_row(row.id, Some(row.name.clone()));
        new.data.fill(0);
        for (field, value) in &row.fields {
            let column = param.column(field).unwrap();
            let value = Value::F64(*value).convert(column.display_type(), column.is_bit_field()).unwrap();
            column.write(&mut new.data, false, &value).unwrap();
        }
        param.add_row(new).unwrap();
    }
    param
}

pub fn written_param(version: u64, game: &str, name: &str, rows: &[RowOf]) -> Param {
    let mut param = empty(version, game, name);
    for row in rows {
        let mut new = param.new_row(row.id, row.name.clone());
        let byte = |at: usize| u8::from_str_radix(&row.data[at * 2..at * 2 + 2], 16).unwrap();
        new.data = (0..row.data.len() / 2).map(byte).collect();
        param.add_row(new).unwrap();
    }
    param
}

/// The game of a fixture of `ed-preview`, with its files in the folder.
pub fn given(game: &str, folder: &Path) -> Given {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ed-preview/tests/fixtures/composition");
    let given: Given = serde_json::from_slice(&fs::read(from.join(format!("{game}.json"))).unwrap()).unwrap();
    for (path, name) in &given.files {
        let path = folder.join("game").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(from.join(name), path).unwrap();
    }
    fs::create_dir_all(folder.join("project")).unwrap();
    given
}

/// The project of a game.
pub struct World {
    _folder: Folder,
    model: ProjectModel,
    primary: Bank,
    vanilla: Bank,
    assets: ParamAssets,
    files: CharacterFiles,
}

impl World {
    pub fn new(case: &Case) -> Self {
        let game = case.game.as_str();
        let folder = Folder::new();
        let given = given(game, &folder.0);
        let descriptor = Descriptor {
            project_type: ProjectType::GAMES.into_iter().find(|kind| kind.folder() == game).unwrap(),
            project_path: folder.0.join("project").display().to_string(),
            data_path: folder.0.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let (model, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
        let params = || given.params.iter().map(|(name, rows)| (name.clone(), given_param(NEWEST, game, name, rows)));
        let mut changed: IndexMap<_, _> = params().collect();
        changed.extend(case.params.iter().map(|(name, rows)| (name.clone(), written_param(NEWEST, game, name, rows))));
        let (assets, _) = ParamAssets::load(&model, &Settings::default(), &english());
        Self {
            _folder: folder,
            model,
            primary: Bank::of_params(changed),
            vanilla: Bank::of_params(params()),
            assets,
            files: CharacterFiles::default(),
        }
    }

    pub fn params(&self) -> FaceParams<'_> {
        let characters = Characters::new(&self.model, Some(&self.primary), &self.files, ReadOptions::default());
        FaceParams::new(&characters, &self.primary, &self.vanilla, &self.assets)
    }
}
