//! Reads the params of a project or game (`ParamBank.LoadParameters_*`). What can't be read is a warning; the rest loads, and
//! a save leaves it as it is.

use std::sync::Arc;

use indexmap::map::Entry;
use indexmap::IndexMap;
use sb_containers::{DcxType, Game, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_params::{Param, ParamDef};
use sb_project::project_model::{containers_game, read_options};
use sb_project::vfs::{FileSystem, Source, Text, VfsPath, Warning};
use sb_settings::Settings;

use super::doc::Origin;
use super::files::{
    expand_rows, has_extension, has_tentative_types, stem, wanted, AnyBinder, Kind, ParamFile, Role, DB_NETWORK,
    DS2_REGULATION, DS3_LOOSE, DS3_REGULATION,
};
use super::{Bank, ParamDoc, StayParam};
use crate::assets::ParamTypeInfo;

/// What every bank is read with.
pub(super) struct Reading<'a> {
    pub vanilla: bool,
    pub project_type: ProjectType,
    pub defs: &'a IndexMap<String, Arc<ParamDef>>,
    pub type_info: &'a ParamTypeInfo,
    pub settings: &'a Settings,
    pub text: &'a Text,
    /// Fails when the task was cancelled.
    pub check: &'a (dyn Fn() -> Result<()> + Sync),
}

/// Fails only when it is cancelled.
pub(super) fn read_bank(name: &str, fs: &dyn FileSystem, reading: &Reading) -> Result<(Bank, Vec<Warning>)> {
    let bank = Bank { name: name.to_owned(), ..Bank::default() };
    let mut reader = match containers_game(reading.project_type) {
        Ok(game) => {
            let options = read_options(game, reading.settings);
            Reader { bank, warnings: Vec::new(), fs, reading, game, options }
        }
        Err(error) => return Ok((bank, vec![Warning { message: error.message.clone(), error: Some(error) }])),
    };
    reader.read()?;
    Ok((reader.bank, reader.warnings))
}

struct Reader<'a> {
    bank: Bank,
    warnings: Vec<Warning>,
    fs: &'a dyn FileSystem,
    reading: &'a Reading<'a>,
    game: Game,
    options: ReadOptions,
}

impl Reader<'_> {
    fn warn(&mut self, key: &str, arguments: &[&str], error: Option<AppError>) {
        self.warnings.push(Warning { message: (self.reading.text)(key, arguments), error });
    }

    fn failed(&mut self, role: Role, path: &str, error: AppError) {
        let bank = self.bank.name.clone();
        self.warn(role.keys().0, &[path.trim_start_matches('/'), &bank], Some(error));
    }

    fn read(&mut self) -> Result<()> {
        for wanted in wanted(self.reading.project_type) {
            (self.reading.check)()?;
            let paths = wanted.paths.iter().map(|path| VfsPath::new(path)).collect::<Result<Vec<_>>>()?;
            if self.reading.project_type == ProjectType::DB && wanted.role == Role::Game {
                // SaveParameters_DB wrote the project binder under the network test's name.
                // This exception is only for a project copy. Never load the game's network test
                // file or replace a newer, correctly named project binder with the old one.
                let legacy = VfsPath::new(DB_NETWORK)?;
                let current = &paths[0];
                if matches!(self.fs.source(&legacy), Some(Source::Project(_))) {
                    let args = &[legacy.relative(), current.relative()];
                    if matches!(self.fs.source(current), Some(Source::Project(_))) {
                        self.warn("PARAM_Data_DB_Both_GameParams", args, None);
                    } else {
                        self.warn("PARAM_Data_DB_Legacy_GameParam", args, None);
                        let file = ParamFile {
                            path: legacy,
                            kind: wanted.kind,
                            role: wanted.role,
                            write_to: Some(current.clone()),
                            missing: None,
                        };
                        self.add_file(file, true);
                        continue;
                    }
                }
            }
            let found = paths.iter().find(|path| self.fs.exists(path)).cloned();
            let missing = (found.is_none() && wanted.is_required).then(|| wanted.role.keys().1);
            let path = found.clone().unwrap_or_else(|| paths[0].clone());
            let write_to = wanted.write_to.map(VfsPath::new).transpose()?;
            if missing.is_some() {
                let bank = self.bank.name.clone();
                self.warn("PARAM_Data_Failed_to_Find_Param_Path", &[path.relative(), &bank], None);
            }
            if found.is_some() || missing.is_some() {
                let file = ParamFile { path, kind: wanted.kind, role: wanted.role, write_to, missing };
                self.add_file(file, found.is_some());
            }
        }
        match self.reading.project_type {
            ProjectType::DS2 | ProjectType::DS2S => self.read_ds2()?,
            ProjectType::DS3 => self.read_ds3()?,
            ProjectType::SDT => self.read_far_models()?,
            _ => {}
        }
        match self.reading.project_type {
            // C# doesn't see the ones that aren't compressed: it saves them, but never loads them. In Demon's Souls the
            // compressed one of two counts, and the other is written with it
            ProjectType::DES => self.read_draw_params(&[".parambnd.dcx", ".parambnd"], Kind::Bnd3),
            // Of the game params the plain one counts too
            ProjectType::DS1 => self.read_draw_params(&[".parambnd", ".parambnd.dcx"], Kind::Bnd3),
            ProjectType::DS1R => self.read_draw_params(&[".parambnd.dcx"], Kind::Bnd3),
            ProjectType::DS3 => self.read_draw_params(&[".parambnd.dcx"], Kind::Bnd4),
            _ => Ok(()),
        }
    }

    fn record_binder(&mut self, file: &ParamFile, binder: &AnyBinder, loaded: &[bool], mirror: bool) {
        // Merge exports start from the entire game regulation. Upgrade saves only need its
        // individual member selections when a name occurs more than once.
        let merge_base = self.reading.vanilla && matches!(self.game, Game::Ds3 | Game::Er | Game::Ac6 | Game::Nr);
        if let (true, Kind::Regulation, AnyBinder::Bnd4(binder)) = (merge_base, file.kind, binder) {
            self.bank.regulation_revision = Some(super::regulation_revision(binder));
        }
        // Remember the exact occurrence accepted by the loader, including game-specific
        // exclusions. Only DS3's packed mirror needs a separate check of ordinary params.
        self.bank.members.read(&file.path, binder.files(), merge_base, |index| {
            if !mirror || loaded[index] {
                return loaded[index];
            }
            let entry = &binder.files()[index];
            let path = entry.name.as_deref().unwrap_or_default();
            if !has_extension(path, ".param") {
                return false;
            }
            Param::from_bytes_with(&entry.bytes, self.options.ignore_asserts)
                .is_ok_and(|mut param| self.prepare_param(stem(path), &mut param, binder.version()).is_ok())
        });
    }

    fn add_file(&mut self, file: ParamFile, is_there: bool) {
        if is_there {
            let (path, kind) = (file.path.clone(), file.kind);
            let binder = self.fs.read(&path).and_then(|data| AnyBinder::read(&data, kind, self.game, &self.options));
            match binder {
                Ok((binder, _)) => {
                    let mut loaded = vec![false; binder.files().len()];
                    self.take_params(&binder, file.role, &mut loaded);
                    self.record_binder(&file, &binder, &loaded, false);
                }
                Err(error) => self.failed(file.role, path.as_str(), error),
            }
        }
        self.bank.files.push(file);
    }

    /// The names of the files in a folder with one of these endings, those with the first ending first.
    fn list(&mut self, folder: &str, extensions: &[&str], role: Role) -> Result<Vec<VfsPath>> {
        let folder = VfsPath::new(folder)?;
        let listed = match self.fs.list(&folder) {
            Ok(listed) => listed,
            Err(error) => {
                self.failed(role, folder.as_str(), error);
                Vec::new()
            }
        };
        let of = |extension: &&str| {
            let files = listed.iter().filter(|entry| !entry.is_folder && has_extension(&entry.name, extension));
            files.map(|entry| folder.join(&entry.name)).collect::<Result<Vec<_>>>()
        };
        Ok(extensions.iter().map(of).collect::<Result<Vec<_>>>()?.concat())
    }

    /// Not needed: one that can't be read is a warning.
    fn read_draw_params(&mut self, extensions: &[&str], kind: Kind) -> Result<()> {
        let mut seen: Vec<String> = Vec::new();
        for path in self.list("param/drawparam", extensions, Role::Draw)? {
            (self.reading.check)()?;
            let base = path.key().trim_end_matches(".dcx").to_owned();
            if seen.contains(&base) {
                continue;
            }
            seen.push(base);
            self.add_file(ParamFile { path, kind, role: Role::Draw, write_to: None, missing: None }, true);
        }
        Ok(())
    }

    /// The params in a binder. Of params with the same name the first one counts, also over several binders.
    fn take_params(&mut self, binder: &AnyBinder, role: Role, loaded: &mut [bool]) {
        let version = binder.version();
        if matches!(role, Role::Game | Role::LooseGame) {
            self.bank.version = version;
        }
        let file = self.bank.files.len();
        for (entry, loaded) in binder.files().iter().zip(loaded) {
            let Some(name) = entry.name.as_deref().filter(|name| has_extension(name, ".param")) else { continue };
            let name = stem(name);
            // They were made to be read by nothing
            let is_unreadable = matches!(name, "m99_ToneCorrectBank" | "m99_ToneMapBank" | "default_ToneCorrectBank");
            if is_unreadable && matches!(self.reading.project_type, ProjectType::DS1 | ProjectType::DS1R) {
                tracing::info!("{}", (self.reading.text)("PARAM_Data_Skipped_Param", &[name]));
                continue;
            }
            if self.bank.docs.contains_key(&to_lower_invariant(name)) {
                continue;
            }
            match Param::from_bytes_with(&entry.bytes, self.options.ignore_asserts) {
                Ok(param) => {
                    self.take_param(name, param, version, file, DcxType::None, false);
                    *loaded = self.bank.get(name).is_some();
                }
                Err(error) => {
                    let bank = self.bank.name.clone();
                    self.warn("PARAM_Data_Failed_Read_Param", &[name, &bank], Some(error.into()));
                }
            }
        }
    }

    fn take_param(
        &mut self,
        name: &str,
        mut param: Param,
        version: u64,
        file: usize,
        compression: DcxType,
        replaces: bool,
    ) {
        let file_type = match self.prepare_param(name, &mut param, version) {
            Ok(file_type) => file_type,
            Err(warning) => return self.warnings.push(warning),
        };
        let doc = ParamDoc::new(name.to_owned(), param, Origin { file, file_type, compression });
        match self.bank.docs.entry(to_lower_invariant(name)) {
            Entry::Vacant(entry) => drop(entry.insert(doc)),
            Entry::Occupied(mut entry) if replaces => drop(entry.insert(doc)),
            Entry::Occupied(_) => {}
        }
    }

    fn prepare_param(
        &self,
        name: &str,
        param: &mut Param,
        version: u64,
    ) -> std::result::Result<Option<Option<String>>, Warning> {
        let reading = self.reading;
        let warning = |key: &str, args: &[&str], error| Warning { message: (reading.text)(key, args), error };
        let own = param.param_type.clone().filter(|own| !own.is_empty());
        let mut file_type = None;
        if has_tentative_types(self.reading.project_type) {
            let info = reading.type_info;
            let is_known = own.as_ref().is_some_and(|own| reading.defs.contains_key(own));
            if !is_known || info.exceptions.iter().any(|other| other == name) {
                let Some(tentative) = info.mapping.get(name) else {
                    let key =
                        if own.is_some() { "PARAM_Data_Missing_ParamDef" } else { "PARAM_Data_Missing_ParamType" };
                    return Err(warning(key, &[name], None));
                };
                file_type = Some(param.param_type.replace(tentative.clone()));
            }
        }
        let used = param.param_type.clone().unwrap_or_default();
        let Some(def) = reading.defs.get(&used) else {
            return Err(warning("PARAM_Data_Missing_ParamDef_ParamType", &[name, &used], None));
        };
        let applied = expand_rows(self.reading.project_type, version, param).and_then(|is_expanded| {
            if is_expanded {
                tracing::info!("{}", (self.reading.text)("PARAM_Data_Fixed_Up_Param", &[&used]));
            }
            Ok(param.apply_paramdef(def.clone(), version)?)
        });
        if let Err(error) = applied {
            return Err(warning("PARAM_Data_Failed_to_Apply_ParamDef_Bank", &[name, &self.bank.name], Some(error)));
        }
        Ok(file_type)
    }

    /// A file that is a single param, including the exact bytes that were parsed.
    fn read_param(&self, path: &VfsPath) -> Result<(Param, DcxType, Arc<[u8]>)> {
        let data = self.fs.read(path)?;
        let (param, compression) = sb_containers::read_file_with(&data, &self.options)?;
        Ok((param, compression, data))
    }

    fn read_ds2(&mut self) -> Result<()> {
        let path = VfsPath::new(DS2_REGULATION)?;
        let is_there = self.fs.exists(&path);
        let missing = (!is_there).then(|| Role::Game.keys().1);
        if !is_there {
            let bank = self.bank.name.clone();
            self.warn("PARAM_Data_Failed_to_Find_Param_Path", &[path.relative(), &bank], None);
        }
        let file = ParamFile { path, kind: Kind::Regulation, role: Role::Game, write_to: None, missing };
        self.add_file(file, is_there);
        let of_regulation = self.bank.get("EnemyParam").map(|doc| doc.shared().clone());

        let mut enemies = None;
        let loose_wins = self.reading.settings.param_editor.ParamEditor_Loose_Param_Mode_DS2;
        for path in self.list("Param", &[".param"], Role::Loose)? {
            (self.reading.check)()?;
            let name = stem(path.file_name()).to_owned();
            let (param, compression, data) = match self.read_param(&path) {
                Ok(read) => read,
                Err(error) => {
                    let bank = self.bank.name.clone();
                    self.warn("PARAM_Data_Failed_Read_Param", &[&name, &bank], Some(error));
                    continue;
                }
            };
            if param.param_type.as_deref() == Some("GENERATOR_DBG_LOCATION_PARAM") {
                continue;
            }
            if name.eq_ignore_ascii_case("EnemyParam") {
                let mut param = param.clone();
                let def = self.reading.defs.get(param.param_type.as_deref().unwrap_or_default());
                if def.is_some_and(|def| param.apply_paramdef(def.clone(), u64::MAX).is_ok()) {
                    enemies = Some(Arc::new(param));
                }
            }
            if !loose_wins && self.bank.docs.contains_key(&to_lower_invariant(&name)) {
                continue;
            }
            let file = self.bank.files.len();
            self.take_param(&name, param, u64::MAX, file, compression, loose_wins);
            if self.bank.get(&name).is_some_and(|doc| doc.origin.file == file) {
                self.bank.members.loose(&path, &name, &data);
            }
            let file = ParamFile { path, kind: Kind::Loose, role: Role::Loose, write_to: None, missing: None };
            self.bank.files.push(file);
        }
        self.bank.enemies = enemies.or(of_regulation);
        Ok(())
    }

    fn read_ds3(&mut self) -> Result<()> {
        let (packed, loose) = (VfsPath::new(DS3_REGULATION)?, VfsPath::new(DS3_LOOSE)?);
        let is_there = self.fs.exists(&packed);
        if !is_there {
            let bank = self.bank.name.clone();
            self.warn("PARAM_Data_Failed_to_Find_Param_Path", &[packed.relative(), &bank], None);
        }
        let missing = (!is_there).then(|| Role::Game.keys().1);
        let file =
            ParamFile { path: packed.clone(), kind: Kind::Regulation, role: Role::Game, write_to: None, missing };
        if !is_there {
            self.bank.files.push(file);
            return Ok(());
        }
        let read = self.fs.read(&packed);
        match read.and_then(|data| AnyBinder::read(&data, Kind::Regulation, self.game, &self.options)) {
            Ok((binder, _)) => {
                // Even in loose mode a stay-param edit can write Data0.bdt.
                let mut loaded = vec![false; binder.files().len()];
                self.take_stay_params(&binder, &mut loaded);
                let mirror =
                    self.reading.settings.param_editor.ParamEditor_Loose_Param_Mode_DS3 && self.fs.exists(&loose);
                if !mirror {
                    self.take_params(&binder, Role::Game, &mut loaded);
                }
                self.record_binder(&file, &binder, &loaded, mirror);
                self.bank.files.push(file);
                if mirror {
                    let (kind, role) = (Kind::Bnd4, Role::LooseGame);
                    self.add_file(ParamFile { path: loose, kind, role, write_to: None, missing: None }, true);
                }
            }
            Err(error) => {
                self.failed(Role::Game, packed.as_str(), error);
                self.bank.files.push(file);
            }
        }
        Ok(())
    }

    /// They have no loose form: also in the loose mode they are in `Data0.bdt`.
    fn take_stay_params(&mut self, binder: &AnyBinder, loaded: &mut [bool]) {
        for (entry, loaded) in binder.files().iter().zip(loaded) {
            let Some(name) = entry.name.as_deref().filter(|name| has_extension(name, ".stayparam")) else { continue };
            let name = stem(name);
            if self.bank.stay_params.iter().any(|stay| stay.name.eq_ignore_ascii_case(name)) {
                continue;
            }
            match self.read_stay(name, &entry.bytes) {
                Ok(stay) => {
                    self.bank.stay_params.push(stay);
                    *loaded = true;
                }
                Err(error) => self.warn("PARAM_Data_Failed_to_Load_StayParam", &[name], Some(error)),
            }
        }
    }

    fn read_stay(&self, name: &str, data: &[u8]) -> Result<StayParam> {
        let reading = self.reading;
        let def = reading.type_info.mapping.get(name).and_then(|used| reading.defs.get(used));
        match def {
            Some(def) => StayParam::read(name.to_owned(), data, def),
            None => Err(AppError::not_found(format!("There is no paramdef for {name}"))),
        }
    }

    /// `map/<map>/<map>_farmodel.param.dcx`
    fn read_far_models(&mut self) -> Result<()> {
        let folder = VfsPath::new("map")?;
        let maps = match self.fs.list(&folder) {
            Ok(listed) => listed,
            Err(error) => {
                self.failed(Role::FarModel, folder.as_str(), error);
                return Ok(());
            }
        };
        for map in maps.into_iter().filter(|entry| entry.is_folder) {
            let name = format!("{}_farmodel", map.name);
            let path = folder.join(&format!("{}/{name}.param.dcx", map.name))?;
            if !self.fs.exists(&path) || self.bank.docs.contains_key(&to_lower_invariant(&name)) {
                continue;
            }
            (self.reading.check)()?;
            match self.read_param(&path) {
                Ok((param, compression, _)) => {
                    let (version, file) = (self.bank.version, self.bank.files.len());
                    self.take_param(&name, param, version, file, compression, false);
                    let (kind, role) = (Kind::Loose, Role::FarModel);
                    self.bank.files.push(ParamFile { path, kind, role, write_to: None, missing: None });
                }
                Err(error) => self.failed(Role::FarModel, path.as_str(), error),
            }
        }
        Ok(())
    }
}
