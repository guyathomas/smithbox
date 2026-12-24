//! Which sound files a project has and how they are read: `SoundData.cs`, and the first part of `SoundContainer.cs`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::{BinderFile, Bnd3, Bnd4, ReadOptions};
use sb_contract::{ProjectType, Result, VanillaStatus};
use sb_project::project_model::{self, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath};
use serde::Serialize;
use ts_rs::TS;

use super::cached::Cached;
use super::event_projects::EventProjects;
use super::index::SoundIndex;
use super::media_map::MediaMap;
use super::names::WwiseNames;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum BankKind {
    /// An FMOD bank, `.fsb`.
    Fsb,
    /// Dark Souls II: a binder in `/sound` with an FMOD bank, and in the first edition its event project.
    FsbBinder,
    /// A Wwise bank, `.bnk`.
    Wwise,
}

/// A sound bank of the project or the game. Nothing in it is read from the bank itself.
#[derive(Debug)]
pub struct BankFile {
    /// An id of the project, which stays when the bank is read again.
    pub id: u32,
    /// `/sound/fdp_c1070.fsb`, `/enus/vc100.bnk`
    pub path: VfsPath,
    /// `fdp_c1070`
    pub name: String,
    /// The letters its name begins with, in lower case and without those all banks of a game have: `c`, `m`, `cs`, `vc`.
    pub group: String,
    /// The folder of a Wwise bank in one language, such as `enus`. Empty for all others.
    pub language: String,
    pub kind: BankKind,
    /// Taken while it is read, so that it isn't read twice.
    pub(super) reading: Mutex<()>,
}

/// The sound files of a project, and what is worked out from them once. It never changes, so whoever works with it holds no
/// lock of the project.
pub struct SoundFiles {
    pub files: ProjectFiles,
    pub game: ProjectType,
    pub names: WwiseNames,
    /// By group, name and language.
    pub banks: Vec<BankFile>,
    /// How many of the files the game's file list had marked as uncertain.
    pub recovered: usize,
    options: ReadOptions,
    /// The streamed sounds by their id, one for each language.
    wems: HashMap<u32, Vec<VfsPath>>,
    /// The paths, in lower case, of banks and sounds from the `sd` archives.
    in_sd: HashSet<String>,
    /// FMOD: the event projects, and binders of them.
    pub(super) event_project_files: Vec<VfsPath>,
    /// Wwise: which bank has which event.
    pub(super) banks_info: Option<VfsPath>,
    pub(super) event_projects: Cached<EventProjects>,
    pub(super) index: Cached<SoundIndex>,
    pub(super) media_map: Cached<MediaMap>,
}

const LANGUAGES: [&str; 6] = ["enus", "ja", "eus", "jpjp", "frfr", "dede"];
const FMOD_PREFIXES: [&str; 5] = ["fdp_", "frpg2_", "frpg_", "sprj_", "fdlc_"];
const BINDERS: [&str; 2] = [".bnd", ".bnd.dcx"];

impl SoundFiles {
    /// Lists the files; none is read, but it asks the file system for some.
    pub fn list(model: &ProjectModel, names: WwiseNames, options: ReadOptions) -> Self {
        let game = model.descriptor.project_type;
        let is_wwise = project_model::uses_wwise(game);
        let (listed, unvalidated) = (model.locator.files(), model.locator.unvalidated());

        let from_sd = listed.iter().chain(unvalidated).filter(|entry| {
            let is_sd = entry.archive.get(..2).is_some_and(|start| start.eq_ignore_ascii_case("sd"));
            is_sd && !entry.is_added && is_wwise_file(&entry.path)
        });
        let in_sd: HashSet<_> = from_sd.map(|entry| entry.path.key().to_owned()).collect();

        let mut known = HashSet::new();
        // What was saved from an sd archive is in the project's folder `sd`. C# lists it as a second bank of that name
        let is_copy = |path: &VfsPath| path.key().strip_prefix("/sd").is_some_and(|path| in_sd.contains(path));
        let paths = listed.iter().filter(|entry| !(entry.is_added && is_copy(&entry.path)));
        let mut paths: Vec<_> =
            paths.map(|entry| &entry.path).filter(|path| known.insert(path.key().to_owned())).cloned().collect();
        let count = paths.len();
        // A mod can also bring one that the game only lists
        let exists = |path: &VfsPath| {
            model.files.fs().exists(path)
                || in_sd.contains(path.key())
                    && in_sd_folder(path).is_some_and(|path| model.files.project().exists(&path))
        };
        // Most of those of sd_dlc02 in Elden Ring exist, while Armored Core VI lists many banks it doesn't have
        for entry in unvalidated.iter().filter(|entry| is_sound_file(&entry.path, is_wwise)) {
            if !known.contains(entry.path.key()) && exists(&entry.path) {
                known.insert(entry.path.key().to_owned());
                paths.push(entry.path.clone());
            }
        }
        let recovered = paths.len() - count;

        let mut banks = Vec::new();
        let mut wems: HashMap<u32, Vec<VfsPath>> = HashMap::new();
        for path in &paths {
            if let Some(kind) = kind_of(path, is_wwise) {
                banks.push(BankFile::new(path.clone(), kind));
            } else if is_wwise && path.has_extension(".wem") {
                if let Ok(media) = sb_sound::file_stem(path.as_str()).parse() {
                    wems.entry(media).or_default().push(path.clone());
                }
            }
        }
        banks.sort_by_cached_key(|bank| (upper(&bank.group), upper(&bank.name), upper(&bank.language)));

        // Those that aren't sure to exist don't count here, as in C#
        let sure = &paths[..count];
        let is_event_project =
            |path: &&VfsPath| [".fev", ".fevbnd", ".fevbnd.dcx"].iter().any(|end| path.has_extension(end));
        Self {
            files: model.files.clone(),
            game,
            names,
            banks,
            recovered,
            options,
            wems,
            in_sd,
            event_project_files: sure.iter().filter(is_event_project).cloned().collect(),
            banks_info: sure.iter().find(|path| path.has_extension("/soundbanksinfo.mobnkinfo")).cloned(),
            event_projects: Cached::default(),
            index: Cached::default(),
            media_map: Cached::default(),
        }
    }

    /// The banks get the ids from `first` on.
    pub(super) fn set_ids(&mut self, first: u32) {
        for (id, bank) in (first..).zip(&mut self.banks) {
            bank.id = id;
        }
    }

    /// The bank with this id, and its place in the list.
    pub fn bank(&self, id: u32) -> Option<(usize, &BankFile)> {
        let index = id.checked_sub(self.banks.first()?.id)? as usize;
        Some((index, self.banks.get(index)?))
    }

    pub fn is_wwise(&self) -> bool {
        project_model::uses_wwise(self.game)
    }

    /// Sounds can be replaced in the Wwise games for the PC. The others can't, because nothing here writes FMOD banks, and
    /// the banks of the Duskbloods are from a console.
    pub fn can_edit(&self) -> bool {
        matches!(self.game, ProjectType::ER | ProjectType::NR | ProjectType::AC6)
    }

    pub fn streamed_count(&self) -> usize {
        self.wems.len()
    }

    /// Where the project has its copy of a file: at the same path, except for those of the `sd` archives, which the game
    /// looks for in the folder `sd`.
    pub fn project_path(&self, path: &VfsPath) -> VfsPath {
        in_sd_folder(path).filter(|_| self.in_sd.contains(path.key())).unwrap_or_else(|| path.clone())
    }

    /// The file as the project has it, or else the game. `None` when there is none.
    pub fn read(&self, path: &VfsPath) -> Result<Option<Arc<[u8]>>> {
        self.read_from(&self.files, path)
    }

    /// As [`read`](Self::read), with the files of a save.
    pub fn read_from(&self, files: &ProjectFiles, path: &VfsPath) -> Result<Option<Arc<[u8]>>> {
        let in_project = self.project_path(path);
        if in_project != *path {
            if let Some(data) = files.project().try_read(&in_project)? {
                return Ok(Some(data));
            }
        }
        files.fs().try_read(path)
    }

    /// Fails when there is no such file.
    pub fn read_existing(&self, path: &VfsPath) -> Result<Arc<[u8]>> {
        self.read(path)?.ok_or_else(|| self.files.fs().missing(path))
    }

    pub fn read_vanilla(&self, path: &VfsPath) -> Result<Option<Arc<[u8]>>> {
        self.files.vanilla().try_read(path)
    }

    /// Whether the project has a copy of its own.
    pub fn is_in_project(&self, path: &VfsPath) -> bool {
        self.files.project().exists(&self.project_path(path))
    }

    /// How the project's copy compares with the game's. Doesn't wait: `None` until that is known.
    pub fn status(&self, path: &VfsPath) -> VanillaStatus {
        self.files.status_against(&self.project_path(path), path)
    }

    /// The streamed file of a sound: the one of this language, else the one that is for all, else any.
    pub fn streamed(&self, media: u32, language: &str) -> Option<&VfsPath> {
        let paths = self.wems.get(&media)?;
        let is_in = |path: &VfsPath, language: &str| path.key().contains(&format!("/{language}/"));
        let own = paths.iter().find(|path| !language.is_empty() && is_in(path, &language.to_ascii_lowercase()));
        let for_all = || paths.iter().find(|path| !LANGUAGES.iter().any(|language| is_in(path, language)));
        own.or_else(for_all).or(paths.first())
    }

    /// The files in a binder of either kind, compressed or not.
    pub(super) fn read_binder(&self, data: &[u8]) -> Result<Vec<BinderFile>> {
        let (data, _) = sb_containers::unwrap_dcx(data, &self.options)?;
        Ok(if data.get(3) == Some(&b'4') {
            sb_containers::read_file_with::<Bnd4>(&data, &self.options)?.0.files
        } else {
            sb_containers::read_file_with::<Bnd3>(&data, &self.options)?.0.files
        })
    }
}

impl BankFile {
    fn new(path: VfsPath, kind: BankKind) -> Self {
        let file = path.file_name();
        let name = match file.find('.') {
            Some(end) if end > 0 => &file[..end],
            _ => file,
        };
        let mut language = String::new();
        let mut stem = name;
        if kind == BankKind::Wwise {
            let folder = path.parent();
            let first = folder.parts().next().unwrap_or_default();
            if LANGUAGES.iter().any(|language| language.eq_ignore_ascii_case(first)) {
                language = first.to_owned();
            } else if folder.key().trim_matches('/').contains("/eus") {
                language = "eus".to_owned();
            }
        } else if let Some(prefix) = FMOD_PREFIXES.iter().find(|prefix| starts_with(name, prefix)) {
            stem = &name[prefix.len()..];
        }
        let letters = stem.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(stem.len());
        let group = if letters == 0 { "other".to_owned() } else { stem[..letters].to_ascii_lowercase() };
        Self { id: 0, name: name.to_owned(), group, language, kind, reading: Mutex::default(), path }
    }

    /// How an export names its folder.
    pub fn label(&self) -> String {
        if self.language.is_empty() {
            self.name.clone()
        } else {
            format!("{}_{}", self.name, self.language)
        }
    }

    /// Another file beside the bank.
    pub(super) fn beside(&self, name: &str) -> Result<VfsPath> {
        self.path.parent().join(name)
    }
}

/// Case doesn't count, and neither does the language: `starts_with("FDP_c1070", "fdp_")`.
fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|found| found.eq_ignore_ascii_case(start))
}

/// `/sd/cs_main.bnk`
fn in_sd_folder(path: &VfsPath) -> Option<VfsPath> {
    VfsPath::new(&format!("/sd{}", path.as_str())).ok()
}

fn is_wwise_file(path: &VfsPath) -> bool {
    path.has_extension(".bnk") || path.has_extension(".wem")
}

fn kind_of(path: &VfsPath, is_wwise: bool) -> Option<BankKind> {
    let is_binder = || path.key().starts_with("/sound/") && BINDERS.iter().any(|end| path.has_extension(end));
    match is_wwise {
        true => path.has_extension(".bnk").then_some(BankKind::Wwise),
        false if path.has_extension(".fsb") => Some(BankKind::Fsb),
        false => is_binder().then_some(BankKind::FsbBinder),
    }
}

fn is_sound_file(path: &VfsPath, is_wwise: bool) -> bool {
    kind_of(path, is_wwise).is_some() || is_wwise && path.has_extension(".wem")
}

/// For the order of names as `StringComparer.OrdinalIgnoreCase` has it: `_` comes after the letters.
pub(super) fn upper(text: &str) -> String {
    let upper = |c: char| {
        let mut all = c.to_uppercase();
        let first = all.next();
        first.filter(|_| all.next().is_none()).unwrap_or(c)
    };
    text.chars().map(upper).collect()
}

/// Whether a file of a binder has this extension, and its name without folders.
pub(super) fn named<'a>(file: &'a BinderFile, extension: &str) -> Option<&'a str> {
    let name = file.name.as_deref()?.rsplit(['/', '\\']).next()?;
    let start = name.len().checked_sub(extension.len())?;
    name.get(start..)?.eq_ignore_ascii_case(extension).then_some(name)
}
