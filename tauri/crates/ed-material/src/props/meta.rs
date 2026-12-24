use std::collections::HashMap;
use std::path::PathBuf;

use sb_contract::Part;
use sb_project::vfs::Text;
use sb_settings::{json, Assets};
use serde::Deserialize;

use crate::material::MaterialSource;

/// The names and descriptions of the fields, from `Assets/MATERIAL/{MTD,MATBIN}/*.json` (`MaterialMeta.cs`).
#[derive(Debug, Default)]
pub struct MaterialMeta(HashMap<(MaterialSource, String), Class>);

impl Part for MaterialMeta {}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Class {
    /// The full name of the C# class, `SoulsFormats.MATBIN+Param`.
    r#type: Option<String>,
    fields: Vec<FieldMeta>,
}

/// `ParamRef`, which no file of the program uses, isn't read.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct FieldMeta {
    pub field: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
}

impl MaterialMeta {
    /// A file that can't be read is left out, with a line in the log.
    pub(crate) fn load(text: &Text) -> Self {
        let mut meta = Self::default();
        for source in [MaterialSource::Mtd, MaterialSource::Matbin] {
            let folder = Assets::path(&format!("MATERIAL/{}", source.name()));
            let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
                .map(|entries| entries.filter_map(|entry| Some(entry.ok()?.path())).collect())
                .unwrap_or_default();
            files.sort();
            for file in files {
                let class = std::fs::read(&file).map_err(|error| error.to_string());
                let class = class
                    .and_then(|data| json::from_str::<Class>(&json::decode(&data)).map_err(|error| error.to_string()));
                match class {
                    // Of several for one class the first one counts
                    Ok(Class { r#type: Some(name), fields }) => {
                        meta.0.entry((source, name)).or_insert(Class { r#type: None, fields });
                    }
                    Ok(_) => {}
                    Err(error) => {
                        let path = file.display().to_string();
                        tracing::error!("{}: {error}", text("MAT_Data_Deserialize_Material_Meta_FAIL", &[&path]));
                    }
                }
            }
        }
        meta
    }

    /// `class` is the name behind `SoulsFormats.`.
    pub fn field(&self, source: MaterialSource, class: &str, field: &str) -> Option<&FieldMeta> {
        let class = self.0.get(&(source, format!("SoulsFormats.{class}")))?;
        class.fields.iter().find(|meta| meta.field.as_deref() == Some(field))
    }
}
