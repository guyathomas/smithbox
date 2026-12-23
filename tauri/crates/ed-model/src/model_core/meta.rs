//! Names and descriptions of the fields of models and the files beside them, and what the fields refer to.
//! `ModelMeta.cs`

use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

use sb_contract::{AppError, InFile, Part, Result};
use sb_project::vfs::{Text, Warning};
use sb_settings::{json, Assets};

use super::transfer::json_objects;

/// By the kind of file, as its folder in `Assets/MODEL` is called (`FLVER`, `CLM2`, `EDGE`, `GRASS`, `HKXPWV`), then by
/// the full name of the C# type.
#[derive(Debug, Clone, Default)]
pub struct ModelMeta(pub HashMap<String, HashMap<String, ModelClass>>);

impl Part for ModelMeta {}

json_objects! {
    #[derive(Default)]
    ModelClass {
        r#type "Type": String,
        fields "Fields": Vec<ModelField>,
    }

    #[derive(Default)]
    ModelField {
        /// The name in C#.
        field "Field": String,
        name "Name": String,
        description "Description": String,
        /// The param whose rows the number is of.
        param_ref "ParamRef": String,
        dummy_ref "DummyRef": bool,
        node_ref "NodeRef": bool,
        mesh_ref "MeshRef": bool,
        material_ref "MaterialRef": bool,
        /// Vertices, indices and the like, which are only shown when a setting says so.
        is_mesh_data "IsMeshData": bool,
    }
}

impl ModelMeta {
    /// Reads a few small files.
    pub fn load(text: &Text) -> (Self, Vec<Warning>) {
        Self::load_from(&Assets::path("MODEL"), text)
    }

    /// `assets` is the folder `Assets/MODEL`.
    pub fn load_from(assets: &Path, text: &Text) -> (Self, Vec<Warning>) {
        let mut warnings = Vec::new();
        let mut warn = |path: &Path, error: AppError| {
            let message = text("MODEL_Data_Log_Failed_Model_Meta", &[&path.display().to_string()]);
            warnings.push(Warning { message, error: Some(error) });
        };
        let mut list = |folder: &Path, folders: bool| {
            entries(folder, folders).unwrap_or_else(|error| {
                warn(folder, error.into());
                Vec::new()
            })
        };

        let folders: Vec<_> =
            list(assets, true).into_iter().map(|name| (list(&assets.join(&name), false), name)).collect();
        let mut meta = HashMap::new();
        for (files, folder) in folders {
            let mut classes = HashMap::new();
            for file in files.iter().filter(|name| name.to_ascii_lowercase().ends_with(".json")) {
                let path = assets.join(&folder).join(file);
                match read(&path) {
                    Ok(class) => {
                        classes.entry(class.r#type.clone()).or_insert(class);
                    }
                    Err(error) => warn(&path, error),
                }
            }
            if !classes.is_empty() {
                meta.insert(folder, classes);
            }
        }
        (Self(meta), warnings)
    }

    /// `type_name` is the full name in C#, as in `SoulsFormats.FLVER2+Mesh`; what follows a backtick doesn't count.
    pub fn class(&self, kind: &str, type_name: &str) -> Option<&ModelClass> {
        self.0.get(kind)?.get(type_name.split('`').next()?)
    }
}

impl ModelClass {
    /// The first entry for a field.
    pub fn field(&self, field: &str) -> Option<&ModelField> {
        self.fields.iter().find(|entry| entry.field == field)
    }

    /// A field without an entry has its own name.
    pub fn name<'a>(&'a self, field: &'a str) -> &'a str {
        self.field(field).map_or(field, |entry| &entry.name)
    }

    pub fn description(&self, field: &str) -> &str {
        self.field(field).map_or("", |entry| &entry.description)
    }

    pub fn is_mesh_data(&self, field: &str) -> bool {
        self.field(field).is_some_and(|entry| entry.is_mesh_data)
    }
}

fn read(path: &Path) -> Result<ModelClass> {
    let data = fs::read(path).in_file(path)?;
    serde_json::from_str(&json::decode(&data)).in_file(path)
}

/// The names in a folder, in the order Windows gives them; none if there is no such folder.
fn entries(folder: &Path, folders: bool) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.path().is_dir() == folders {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort_by_cached_key(|name| name.to_uppercase());
    Ok(names)
}
