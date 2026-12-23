//! Reading the tables that come with the program: `Assets/Material Definitions/<game>[_<kind>].json`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;
use std::{fs, io};

use sb_contract::{ProjectType, Result};
use sb_settings::{json, Assets};
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::table::{ShaderEntry, ShaderTable};

/// The tables of a game, read once and then shared. A game without any has an empty one, and its shaders are just
/// unknown. The first call reads files, so make it in a task. `MaterialData.LoadShaderTable`.
pub fn shader_table(game: ProjectType) -> &'static ShaderTable {
    static NONE: OnceLock<ShaderTable> = OnceLock::new();
    static TABLES: [OnceLock<ShaderTable>; ProjectType::GAMES.len()] =
        [const { OnceLock::new() }; ProjectType::GAMES.len()];

    let mut tables = ProjectType::GAMES.iter().zip(&TABLES);
    let Some((_, table)) = tables.find(|(other, _)| **other == game) else {
        return NONE.get_or_init(ShaderTable::default);
    };
    table.get_or_init(|| {
        let (table, warnings) = load(&Assets::path("Material Definitions"), game);
        for warning in warnings {
            tracing::warn!("Some materials will look wrong, because a table of shaders can't be read: {warning}");
        }
        table
    })
}

/// The tables in a folder, and what couldn't be read. A damaged file costs only its own part.
fn load(folder: &Path, game: ProjectType) -> (ShaderTable, Vec<String>) {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "PascalCase", default)]
    struct Shaders {
        shaders: HashMap<String, ShaderEntry>,
    }

    let mut files = Files { folder, game, warnings: Vec::new() };
    let mut table = ShaderTable {
        shaders: files.read::<Shaders>("").shaders,
        texture_groups: files.read("_TextureGroups"),
        texture_inputs: files.read("_TextureInputs"),
        blends: files.read("_Blends"),
        details: files.read("_Details"),
        magma: files.read("_Magma"),
        water: files.read("_Water"),
        fur: files.read("_Fur"),
        slots: files.read("_ChrCustomize"),
        metallic: files.read("_Metallic"),
        uv_sets: files.read("_UvSets"),
        emissive_masks: files.read("_EmissiveMasks"),
        paint: files.read("_Paint"),
        laser: files.read("_Laser"),
    };
    table.merge_fur_masks(files.read("_FurMasks"));
    table.merge_blends(files.read("_GeneratedBlends"));
    table.merge_overlays(files.read("_Overlays"));
    // After the generated blends, so that they get it too
    table.merge_color_adjust(files.read("_ColorAdjust"));
    // After the overlays, whose entries a stack replaces
    table.merge_detail_stacks(files.read("_DetailStacks"));
    (table, files.warnings)
}

struct Files<'a> {
    folder: &'a Path,
    game: ProjectType,
    warnings: Vec<String>,
}

impl Files<'_> {
    /// The default for a file that is missing, damaged or only says `null`.
    fn read<T: DeserializeOwned + Default>(&mut self, kind: &str) -> T {
        let path = self.folder.join(format!("{}{kind}.json", self.game));
        let table: Result<Option<T>> = match fs::read(&path) {
            Ok(bytes) => json::from_str(&json::decode(&bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        };
        let table = table.unwrap_or_else(|error| {
            self.warnings.push(format!("{}: {error}", path.display()));
            None
        });
        table.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;
    use crate::material_definitions::{BlendRecipe, DetailRecipe, FurRecipe};

    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("sb-resources-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (name, text) in files {
            fs::write(folder.join(name), text).unwrap();
        }
        folder
    }

    #[test]
    fn every_shipped_table_can_be_read() {
        for game in ProjectType::GAMES {
            assert_eq!(load(&Assets::path("Material Definitions"), game).1, [""; 0], "{game}");
        }
        assert!(shader_table(ProjectType::ER).blends.len() > 100);
        assert!(shader_table(ProjectType::DS2).blends.is_empty());
        assert!(shader_table(ProjectType::Undefined).shaders.is_empty());
        assert!(std::ptr::eq(shader_table(ProjectType::ER), shader_table(ProjectType::ER)));
    }

    #[test]
    fn files_are_merged_as_in_csharp() {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Fixture {
            files: HashMap<String, Value>,
            merged: Merged,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Merged {
            blends: HashMap<String, BlendRecipe>,
            details: HashMap<String, DetailRecipe>,
            fur: HashMap<String, FurRecipe>,
        }

        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/material_definitions/merging.json");
        let fixture: Fixture = serde_json::from_slice(&fs::read(fixture).unwrap()).unwrap();
        let files = fixture.files.iter().map(|(kind, table)| (format!("ER{kind}.json"), table.to_string()));
        let files: Vec<_> = files.collect();
        let files: Vec<_> = files.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let folder = folder("merging", &files);
        let (table, warnings) = load(&folder, ProjectType::ER);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(warnings, [""; 0]);
        assert_eq!(table.blends, fixture.merged.blends);
        assert_eq!(table.details, fixture.merged.details);
        assert_eq!(table.fur, fixture.merged.fur);
    }

    #[test]
    fn a_damaged_file_costs_only_its_own_part() {
        let folder = folder(
            "damaged",
            &[
                ("ER.json", "\u{feff}{ \"Shaders\": { \"A\": { \"Deformer\": \"Sway\" } }, \"Unknown\": 1 }"),
                ("ER_Blends.json", "{ \"A\": { \"Albedo\": 1, \"Albedo\": "),
                ("ER_GeneratedBlends.json", r#"{ "B": { "Albedo": 2 }, "B": { "Albedo": 3 } }"#),
                ("ER_Details.json", "null"),
                ("ER_UvSets.json", r#"{ "A": { "1": "0" } }"#),
            ],
        );
        let (table, warnings) = load(&folder, ProjectType::ER);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("ER_Blends.json"), "{}", warnings[0]);
        assert_eq!(table.shaders["A"].deformer, super::super::Deformer::Sway);
        assert_eq!(table.blends["B"].albedo, 3);
        assert!(table.details.is_empty());
        assert_eq!(table.uv_sets["A"][&1], "0");
    }
}
