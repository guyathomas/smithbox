//! C# snapshot and material comparison sets. Validate destinations before
//! rotating any previous run. A container or material is never a path.
use sb_contract::{AppError, InFile, ProjectType, Result};
use sb_project::project_model::names::is_safe_file_name;
use sb_settings::Assets;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use ts_rs::TS;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct SnapshotSet {
    game: String,
    width: u32,
    height: u32,
    yaw: f32,
    pitch: f32,
    fov: f32,
    time: f32,
    #[serde(deserialize_with = "render_mode")]
    render_mode: i32,
    models: Vec<Snapshot>,
}

// C#'s JsonStringEnumConverter writes ViewportRenderMode by name and also accepts numbers.
fn render_mode<'de, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<i32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Mode {
        Number(i32),
        Name(String),
    }
    match Mode::deserialize(deserializer)? {
        Mode::Number(value) => Ok(value),
        Mode::Name(name) if name.trim().eq_ignore_ascii_case("Editor") || name.trim() == "0" => Ok(0),
        Mode::Name(name) if name.trim().eq_ignore_ascii_case("Game") || name.trim() == "1" => Ok(1),
        Mode::Name(_) => Err(serde::de::Error::custom("Expected RenderMode Editor or Game")),
    }
}

impl Default for SnapshotSet {
    fn default() -> Self {
        Self {
            game: String::new(),
            width: 768,
            height: 768,
            yaw: 35.,
            pitch: 20.,
            fov: 60.,
            time: 0.,
            render_mode: 1,
            models: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Snapshot {
    container: String,
    model: Option<String>,
    shows: Option<String>,
    yaw: Option<f32>,
    pitch: Option<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct OracleSet {
    game: String,
    size: u32,
    entries: Vec<OracleEntry>,
}

impl Default for OracleSet {
    fn default() -> Self {
        Self { game: String::new(), size: 256, entries: Vec::new() }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OracleEntry {
    container: String,
    model: Option<String>,
    #[serde(default)]
    material: String,
    meshes: Option<Vec<i32>>,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotEntry {
    pub container: String,
    pub model: Option<String>,
    pub shows: Option<String>,
    pub yaw: f32,
    pub pitch: f32,
    pub output: String,
    pub material: Option<String>,
    pub meshes: Option<Vec<i32>>,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotPlan {
    pub game: String,
    pub source: String,
    pub size: [u32; 2],
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub time: f32,
    pub render_mode: i32,
    pub entries: Vec<SnapshotEntry>,
    pub oracle: bool,
}

pub fn source(game: ProjectType) -> PathBuf {
    Assets::path("Snapshots").join(format!("{game}.json"))
}

fn component(name: &str) -> Result<String> {
    let safe = name.replace(|c: char| c.is_control() || "\\/:*?\"<>|".contains(c), "_");
    if !is_safe_file_name(&safe) {
        return Err(AppError::invalid(format!("Invalid output file name {name}.")));
    }
    Ok(safe)
}

impl SnapshotPlan {
    pub fn read(game: ProjectType, path: &Path, oracle: bool) -> Result<Self> {
        let data = std::fs::read(path).in_file(path)?;
        let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data);
        let mut plan = if oracle {
            let set: OracleSet = serde_json::from_slice(data).in_file(path)?;
            let mut entries = Vec::with_capacity(set.entries.len());
            for entry in set.entries {
                let OracleEntry { container, model, material, meshes } = entry;
                let output = if material.is_empty() {
                    format!("{container}_{}", model.as_deref().unwrap_or_default())
                } else {
                    material.clone()
                };
                entries.push(SnapshotEntry {
                    container,
                    model,
                    shows: None,
                    yaw: 0.,
                    pitch: 0.,
                    output: component(&output)?,
                    material: Some(material),
                    meshes,
                });
            }
            Self {
                game: set.game,
                source: path.display().to_string(),
                size: [set.size; 2],
                yaw: 0.,
                pitch: 0.,
                fov: 60.,
                time: 0.,
                render_mode: 1,
                entries,
                oracle,
            }
        } else {
            let set: SnapshotSet = serde_json::from_slice(data).in_file(path)?;
            let mut entries = Vec::with_capacity(set.models.len());
            for entry in set.models {
                let Snapshot { container, model, shows, yaw, pitch } = entry;
                let name = match model.as_deref() {
                    Some(name) if !name.is_empty() && !name.eq_ignore_ascii_case(&container) => {
                        format!("{container}__{name}.png")
                    }
                    _ => format!("{container}.png"),
                };
                entries.push(SnapshotEntry {
                    container,
                    model,
                    shows,
                    yaw: yaw.unwrap_or(set.yaw),
                    pitch: pitch.unwrap_or(set.pitch),
                    output: component(&name)?,
                    material: None,
                    meshes: None,
                });
            }
            Self {
                game: set.game,
                source: path.display().to_string(),
                size: [set.width, set.height],
                yaw: set.yaw,
                pitch: set.pitch,
                fov: set.fov,
                time: set.time,
                render_mode: set.render_mode,
                entries,
                oracle,
            }
        };
        if plan.entries.is_empty() {
            return Err(AppError::invalid("The capture set has no entries."));
        }
        if !plan.game.is_empty() && !plan.game.eq_ignore_ascii_case(game.folder()) {
            return Err(AppError::invalid(format!("The {} capture set is for a different game.", plan.game)));
        }
        plan.game = game.to_string();
        if !matches!(plan.render_mode, 0 | 1)
            || !(0.01..179.99).contains(&plan.fov)
            || plan.size.iter().any(|s| *s == 0 || *s > 8192)
            || plan.size[0] * plan.size[1] > 4096 * 4096
        {
            return Err(AppError::invalid("Invalid viewport size, field of view or render mode."));
        }
        let mut names = HashSet::new();
        for entry in &plan.entries {
            if entry.container.is_empty() || !names.insert(entry.output.to_lowercase()) {
                return Err(AppError::invalid(format!("Missing container or duplicate output {}", entry.output)));
            }
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_mode_accepts_csharp_names_and_numbers_and_defaults_to_game() {
        let mode = |json: &str| serde_json::from_str::<SnapshotSet>(json).map(|set| set.render_mode);
        assert_eq!(mode("{}").unwrap(), 1);
        for (value, expected) in [
            (r#""Editor""#, 0),
            (r#""Game""#, 1),
            (r#""editor""#, 0),
            (r#""GAME""#, 1),
            ("0", 0),
            ("1", 1),
            (r#""0""#, 0),
            (r#""1""#, 1),
        ] {
            assert_eq!(mode(&format!(r#"{{"RenderMode":{value}}}"#)).unwrap(), expected);
        }
        assert!(mode(r#"{"RenderMode":"Unknown"}"#).is_err());
        assert!(mode(r#"{"RenderMode":null}"#).is_err());
    }

    #[test]
    fn supplied_game_sets_have_distinct_names_and_appropriate_cameras() {
        let mut count = 0;
        for game in ProjectType::GAMES {
            let path = source(game);
            if !path.exists() {
                continue;
            }
            let plan = SnapshotPlan::read(game, &path, false).unwrap();
            assert_eq!(plan.game, game.folder());
            assert_eq!(plan.size, [768; 2]);
            assert_eq!(plan.entries.iter().filter(|e| e.output.ends_with(".png")).count(), plan.entries.len());
            count += 1;
        }
        assert!(count >= 12);
    }
    #[test]
    fn untrusted_names_cannot_reach_outside_the_run_folder() {
        assert!(component(".").is_err());
        assert!(component("..").is_err());
        assert!(component("NUL.png").is_err());
        assert!(component("com1").is_err());
        assert_eq!(component("M[A/B]\\..:C").unwrap(), "M[A_B]_.._C");
    }
}
