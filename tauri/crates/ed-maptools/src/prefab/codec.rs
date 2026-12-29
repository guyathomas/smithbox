//! C# Prefab<T> stores the MSB of a selection in one base64 JSON property.
//! The project data is not the game's AEP asset-prefab format.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use sb_containers::ReadOptions;
use sb_contract::{AppError, ProjectType, Result};
use sb_maps::read::{MapEntry, MapFile};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(super) fn supports(game: ProjectType) -> bool {
    use ProjectType::*;
    matches!(game, DS1 | DS1R | DS2 | DS2S | BB | DS3 | SDT | ER | AC6 | NR)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Prefab {
    asset_container_bytes: String,
    pub prefab_name: String,
    #[serde(default = "separator")]
    prefix_separator: String,
    #[serde(rename = "Type")]
    pub game: ProjectType,
    #[serde(default)]
    pub tag_list: Option<Vec<String>>,
}

fn separator() -> String {
    "[]".into()
}

impl Prefab {
    pub fn from_map(game: ProjectType, name: String, tags: &str, map: &MapFile) -> Result<Self> {
        if !supports(game) {
            return Err(AppError::unsupported("Prefabs are unavailable for this game"));
        }
        Ok(Self {
            asset_container_bytes: STANDARD.encode(map.to_bytes()?),
            prefab_name: name,
            prefix_separator: separator(),
            game,
            tag_list: Some(tags.split(',').map(str::to_owned).collect()),
        })
    }

    pub fn read(data: &[u8]) -> Result<Self> {
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
        serde_json::from_slice(data).map_err(|e| AppError::invalid(format!("Invalid prefab JSON: {e}")))
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        serde_json::to_vec_pretty(self).map_err(|e| AppError::invalid(e.to_string()))
    }

    fn map(&self, game: ProjectType) -> Result<MapFile> {
        if self.game != game || !supports(game) {
            return Err(AppError::unsupported(format!("The prefab is for {:?}, this project is {game:?}", self.game)));
        }
        let bytes = STANDARD
            .decode(&self.asset_container_bytes)
            .map_err(|e| AppError::invalid(format!("Invalid prefab MSB encoding: {e}")))?;
        MapFile::read(game, &bytes, &ReadOptions::default())
    }

    pub fn entries(&self, game: ProjectType) -> Result<Vec<Arc<dyn MapEntry>>> {
        let entries = self.map(game)?.take_entries();
        Ok(entries.parts.into_iter().chain(entries.events).chain(entries.regions).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    fn load(game: ProjectType) -> Prefab {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/prefab");
        Prefab::read(&fs::read(dir.join(format!("{game:?}.json"))).unwrap()).unwrap()
    }

    #[test]
    fn csharp_maps_round_trip_through_the_json_of_every_prefab_type() {
        let mut total = 0;
        for game in ProjectType::GAMES.into_iter().filter(|&game| supports(game)) {
            let source = load(game);
            assert_eq!(source.game, game);
            assert_eq!(source.prefab_name, format!("Courtyard_{game:?}"));
            assert_eq!(source.prefix_separator, "[]");
            assert_eq!(source.tag_list.as_ref().unwrap(), &["castle", " stone", "", "庭"]);
            let map = source.map(game).unwrap();
            assert!(!source.entries(game).unwrap().is_empty());
            let written =
                Prefab::from_map(game, source.prefab_name, "castle, stone,,庭", &map).unwrap().write().unwrap();
            let back = Prefab::read(&written).unwrap();
            assert_eq!(back.tag_list, source.tag_list);
            assert!(back.asset_container_bytes == source.asset_container_bytes, "{game:?}");
            if let Some(folder) = std::env::var_os("SMITHBOX_PREFAB_ROUNDTRIP") {
                fs::write(Path::new(&folder).join(format!("{game:?}.json")), written).unwrap();
            }
            total += 1;
        }
        assert_eq!(total, 10);
    }

    #[test]
    fn wrong_game_and_damaged_maps_are_rejected() {
        let mut data = load(ProjectType::ER);
        assert!(data.entries(ProjectType::NR).is_err());
        data.asset_container_bytes = "!!".to_string();
        assert!(data.entries(ProjectType::ER).is_err());
        data.asset_container_bytes = STANDARD.encode([0; 8]);
        assert!(data.entries(ProjectType::ER).is_err());
        assert!(Prefab::read(br#"{"PrefabName":"no map"}"#).is_err());
    }
}
