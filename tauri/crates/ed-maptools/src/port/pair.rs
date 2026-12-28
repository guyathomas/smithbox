//! Supported routes. Each has independent donors, name allocations and reports.
use super::game::{self, Game};
use sb_containers::{oodle, DcxType};
use sb_contract::{
    AppError, Descriptor, Project,
    ProjectType::{self, *},
    Result, TaskContext,
};
use sb_core::app_host::Projects;
use sb_project::project_model::{is_kraken, save_compression, ProjectModel};
use sb_settings::{Assets, Settings};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Ds3,
    Sdt,
    ErNr,
    NrEr,
    DbntEr,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortPair {
    pub id: &'static str,
    pub source: ProjectType,
    pub target: ProjectType,
    pub suffix: &'static str,
    pub source_map_key: &'static str,
    pub light_shell: bool,
    pub breakables: bool,
    pub objects: bool,
    #[serde(skip)]
    pub route: Route,
}
impl PortPair {
    pub fn for_games(source: ProjectType, target: ProjectType) -> Result<Self> {
        Self::all(target)
            .find(|p| p.source == source)
            .ok_or_else(|| AppError::unsupported(format!("Cannot port a map from {source} into {target}.")))
    }
    pub fn all(target: ProjectType) -> impl Iterator<Item = Self> {
        [
            ("DS3_ER", DS3, ER, Route::Ds3, "", "PORT_DS3_Map"),
            ("ER_NR", ER, NR, Route::ErNr, "_ER_NR", "PORT_ER_Map"),
            ("NR_ER", NR, ER, Route::NrEr, "_NR_ER", "PORT_NR_Map"),
            ("DB_NT_ER", DB_NT, ER, Route::DbntEr, "_DB_NT_ER", "PORT_DB_NT_Map"),
            ("SDT_ER", SDT, ER, Route::Sdt, "_SDT_ER", "PORT_SDT_Map"),
            ("BB_ER", BB, ER, Route::Ds3, "_BB_ER", "PORT_BB_Map"),
            ("DS1R_ER", DS1R, ER, Route::Ds3, "_DS1R_ER", "PORT_DS1R_Map"),
        ]
        .into_iter()
        .filter(move |p| p.2 == target)
        .map(|(id, source, target, route, suffix, source_map_key)| Self {
            id,
            source,
            target,
            route,
            suffix,
            source_map_key,
            light_shell: route == Route::Ds3,
            breakables: route == Route::Ds3,
            objects: route != Route::Sdt,
        })
    }
    pub fn asset(self, file: &str) -> PathBuf {
        Assets::path("Game Port").join(self.id).join(file)
    }
    pub fn config<T: serde::de::DeserializeOwned>(self, file: &str) -> Result<T> {
        let path = self.asset(file);
        let data = std::fs::read(&path).map_err(|e| AppError::from(e).with_details(path.display().to_string()))?;
        serde_json::from_slice(data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data))
            .map_err(|e| AppError::invalid(format!("{}: {e}", path.display())))
    }
    pub fn validate(self, source: &Descriptor, target: &Descriptor, settings: &Settings) -> Result<()> {
        let folder = |name: &str| {
            let path = Path::new(name);
            if path.is_dir() {
                Ok(path.canonicalize()?)
            } else {
                Err(AppError::not_found(format!("Missing folder: {name}")))
            }
        };
        let source_game = folder(&source.data_path)?;
        let game = folder(&target.data_path)?;
        let input = folder(&source.project_path)?;
        let output = folder(&target.project_path)?;
        if input == output || input.to_string_lossy().eq_ignore_ascii_case(&output.to_string_lossy()) {
            return Err(AppError::refused("The source and target projects use the same folder."));
        }
        if output == game || output == source_game {
            return Err(AppError::refused("Port maps into a mod project in its own folder."));
        }
        let donor = if matches!(self.route, Route::Ds3 | Route::Sdt) { "Materials.json" } else { "Layouts.json" };
        for file in [donor, "HitMaterials.json"] {
            if !self.asset(file).is_file() {
                return Err(AppError::not_found(format!("Missing port asset: {}", self.asset(file).display())));
            }
        }
        if is_kraken(save_compression(self.target, settings, DcxType::DcxKrak)) && !oodle::is_available() {
            return Err(AppError::refused("The target needs Oodle to write Kraken compressed files. Configure the game library for this platform."));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, TS)]
pub(super) struct PortSource {
    guid: String,
    name: String,
    path: String,
    data: String,
    pair: &'static str,
}
#[derive(Debug, Serialize, TS)]
pub(super) struct PortProjects {
    pairs: Vec<PortPair>,
    name: String,
    path: String,
    projects: Vec<PortSource>,
}

pub(super) fn projects(project: &Project, (): ()) -> Result<PortProjects> {
    let model = project.parts.get::<ProjectModel>()?;
    let target = model.descriptor.project_type;
    let pairs = PortPair::all(target).collect();
    let mut projects: Vec<_> = project
        .shared
        .get::<Projects>()
        .list
        .iter()
        .filter_map(|source| {
            let pair = PortPair::for_games(source.project_type, target).ok()?.id;
            Some(PortSource {
                guid: source.project_guid.clone(),
                name: source.project_name.clone(),
                path: source.project_path.clone(),
                data: source.data_path.clone(),
                pair,
            })
        })
        .collect();
    projects.sort_by_cached_key(|s| s.name.to_lowercase());
    Ok(PortProjects {
        pairs,
        projects,
        name: model.descriptor.project_name.clone(),
        path: model.descriptor.project_path.clone(),
    })
}

#[derive(Debug, Deserialize, TS)]
pub(super) struct PortSelection {
    pub source: String,
}

#[derive(Debug, Serialize, TS)]
pub(super) struct PortMaps {
    source: Vec<String>,
    target: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortRequest {
    pub source: String,
    pub source_map: String,
    pub target_map: String,
    pub offset: [f32; 3],
    pub clear_target: bool,
    pub collision: bool,
    pub objects: bool,
    pub breakables: bool,
    pub light_shell: bool,
}
impl PortRequest {
    pub fn options(&mut self, pair: PortPair) -> Result<()> {
        if !game::map_id(&self.target_map)
            || !game::map_id(&self.source_map)
            || self.offset.iter().any(|n| !n.is_finite())
        {
            return Err(AppError::invalid("Select valid map names and a finite offset."));
        }
        self.objects &= pair.objects;
        self.breakables |= !pair.breakables;
        self.light_shell &= pair.light_shell;
        Ok(())
    }
}

pub(super) struct Selected {
    pub source: Arc<Descriptor>,
    pub target: ProjectModel,
    pub pair: PortPair,
}
impl Selected {
    pub fn new(cx: &TaskContext, guid: &str) -> Result<Self> {
        let source = cx
            .shared()
            .get::<Projects>()
            .list
            .iter()
            .find(|d| d.project_guid == guid)
            .cloned()
            .ok_or_else(|| AppError::not_found("The selected source project is unavailable."))?;
        let target = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone()))?;
        let pair = PortPair::for_games(source.project_type, target.descriptor.project_type)?;
        pair.validate(&source, &target.descriptor, &cx.shared().get::<Settings>())?;
        if target.files.writes_redirected() {
            return Err(AppError::refused("Wait for the project export to finish."));
        }
        Ok(Self { source, target, pair })
    }
    pub fn games(&self, cx: &TaskContext) -> Result<(Game, Game)> {
        let input = Game::from_model(cx, &game::open(cx, &self.source)?)?;
        cx.check()?;
        let output = Game::from_model(cx, &self.target)?;
        Ok((input, output))
    }
}
pub(super) fn maps(cx: TaskContext, args: PortSelection) -> Result<PortMaps> {
    let selected = Selected::new(&cx, &args.source)?;
    let (source, target) = selected.games(&cx)?;
    Ok(PortMaps { source: source.maps(true), target: target.maps(false) })
}
