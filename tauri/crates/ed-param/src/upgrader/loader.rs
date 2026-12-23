//! Reads the params of any regulation, not only of those the project works with (`RegulationParamLoader.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use sb_containers::{decrypt_regulation, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_io::SoulsFile;
use sb_params::{parse_integer, Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};

use crate::assets::source::in_parallel;
use crate::assets::{ParamAssets, ParamTypeInfo};
use crate::bank::expand_rows;

/// The params of a version, by name, in the order of the file.
pub type Params = IndexMap<String, Arc<Param>>;

/// What a regulation is read with.
#[derive(Clone)]
pub struct Context {
    pub game: ProjectType,
    /// By param type.
    pub defs: IndexMap<String, Arc<ParamDef>>,
    pub type_info: ParamTypeInfo,
    pub options: ReadOptions,
    pub words: Arc<Localization>,
}

/// A regulation that was read.
pub struct Regulation {
    pub version: u64,
    pub params: Params,
    /// The files of all params, also of those that couldn't be read.
    pub files: HashMap<String, Vec<u8>>,
    pub unloaded: IndexSet<String>,
    /// Why, for the user.
    pub warnings: Vec<String>,
}

/// `None` when the game's params can't be upgraded.
pub fn regulation_game(game: ProjectType) -> Option<Game> {
    match game {
        ProjectType::ER => Some(Game::Er),
        ProjectType::AC6 => Some(Game::Ac6),
        ProjectType::NR => Some(Game::Nr),
        _ => None,
    }
}

impl Context {
    pub fn of(project: &Project) -> Result<Self> {
        let assets = project.parts.get::<ParamAssets>()?;
        let settings = project.shared.get::<Settings>();
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let fallback = settings.program.System_Apply_DCX_Heuristic;
        Ok(Self {
            game,
            defs: assets.defs.clone(),
            type_info: assets.type_info.clone(),
            options: ReadOptions {
                ignore_asserts: settings.program.System_Ignore_Read_Asserts,
                dcx_fallback: regulation_game(game).filter(|_| fallback).and_then(DcxType::fallback_for),
            },
            words: project.shared.get::<Localization>(),
        })
    }

    pub fn read_binder(&self, data: &[u8]) -> Result<(Bnd4, u64)> {
        let game = regulation_game(self.game)
            .ok_or_else(|| AppError::unsupported(self.words.get("PARAM_Upgrader_Not_Supported")))?;
        let (binder, _) = decrypt_regulation(data, game, &self.options)?;
        let version = parse_integer(&binder.version).map_err(|_| {
            AppError::invalid(self.words.format("PARAM_Upgrader_Error_Version", &[&binder.version.as_str()]))
        })?;
        Ok((binder, version))
    }

    /// The error is for the user, as one of [`Regulation::warnings`].
    pub fn read_param(&self, name: &str, data: &[u8], version: u64) -> Result<Param, String> {
        let failed = |key: &str, why: &str| self.words.format(key, &[&name, &why]);
        let mut param = Param::from_bytes_with(data, self.options.ignore_asserts)
            .map_err(|error| failed("PARAM_Upgrader_Note_Unreadable", &error.to_string()))?;
        let def = self.def_for(name, &mut param).ok_or_else(|| {
            failed("PARAM_Upgrader_Note_No_ParamDef", param.param_type.as_deref().unwrap_or_default())
        })?;
        let applied = expand_rows(self.game, version, &mut param).and_then(|_| Ok(param.apply_paramdef(def, version)?));
        applied.map_err(|error| failed("PARAM_Upgrader_Note_ParamDef_Not_Fitting", &error.message))?;
        Ok(param)
    }

    /// Gives a param its type when its file doesn't have the right one, which only happens in Armored Core VI.
    fn def_for(&self, name: &str, param: &mut Param) -> Option<Arc<ParamDef>> {
        let own = param.param_type.as_deref().and_then(|own| self.defs.get(own));
        let is_exception =
            name == "EquipParamWeapon_Npc" || self.type_info.exceptions.iter().any(|exception| exception == name);
        if self.game == ProjectType::AC6 && (own.is_none() || is_exception) {
            let mapped = self.type_info.mapping.get(name)?;
            param.param_type = Some(mapped.clone());
            return self.defs.get(mapped).cloned();
        }
        own.cloned()
    }
}

impl Regulation {
    pub fn read(data: &[u8], context: &Context) -> Result<Self> {
        let (binder, version) = context.read_binder(data)?;
        let mut files: IndexMap<String, Vec<Vec<u8>>> = IndexMap::new();
        for file in binder.files {
            if let Some(name) = file.name.as_deref().and_then(param_name) {
                files.entry(name.to_owned()).or_default().push(file.bytes);
            }
        }

        let files: Vec<_> = files.into_iter().collect();
        // Of files with the same name it is the first that can be read
        let read = in_parallel(&files, |(name, files)| {
            let mut warnings = Vec::new();
            let param = files.iter().find_map(|file| {
                context.read_param(name, file, version).map_err(|warning| warnings.push(warning)).ok()
            });
            (param, warnings)
        });

        let mut regulation = Self {
            version,
            params: Params::new(),
            files: HashMap::new(),
            unloaded: IndexSet::new(),
            warnings: Vec::new(),
        };
        for ((name, files), (param, warnings)) in files.into_iter().zip(read) {
            regulation.warnings.extend(warnings);
            match param {
                Some(param) => drop(regulation.params.insert(name.clone(), Arc::new(param))),
                None => drop(regulation.unloaded.insert(name.clone())),
            }
            regulation.files.extend(files.into_iter().next().map(|file| (name, file)));
        }
        Ok(regulation)
    }
}

/// `EquipParamWeapon` for `N:\...\EquipParamWeapon.param`. `None` when it is no param.
fn param_name(path: &str) -> Option<&str> {
    let name = path.rsplit(['/', '\\']).next()?;
    let (stem, extension) = name.rsplit_once('.')?;
    extension.eq_ignore_ascii_case("param").then_some(stem)
}
