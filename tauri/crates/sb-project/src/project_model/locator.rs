use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, Descriptor, InFile, ProjectType, Result};
use sb_settings::settings::{json, ProjectSettings};
use sb_settings::Assets;
use serde::Deserialize;

use super::names::{culture_key, culture_order};
use super::profile::{AssetLayout, GameProfile, MapCollision, MapNavmesh};
use super::{scan, Step};
use crate::vfs::{ProjectFiles, Text, VfsPath, Warning};

/// A file of the game or the project. Clones share it.
#[derive(Debug, Clone)]
pub struct FileEntry(Arc<FileData>);

#[derive(Debug)]
pub struct FileData {
    pub path: VfsPath,
    /// Without folder, extension and `.dcx`: `m10_00_00_00`.
    pub name: String,
    /// In lower case, without the dot. Of `x.msb.dcx` it is `msb`.
    pub extension: Arc<str>,
    /// The archive the game has it in, or the name of the project's folder.
    pub archive: Arc<str>,
    /// Found in the project's folder and not among the files of the game.
    pub is_added: bool,
}

impl Deref for FileEntry {
    type Target = FileData;

    fn deref(&self) -> &FileData {
        &self.0
    }
}

impl From<FileData> for FileEntry {
    fn from(data: FileData) -> Self {
        Self(Arc::new(data))
    }
}

impl FileData {
    /// `/map/mapstudio`, spelled as in the path.
    pub fn folder(&self) -> &str {
        folder_of(self.path.as_str())
    }

    /// From an `sd` archive, whose files are smaller copies of others.
    pub fn is_low_detail(&self) -> bool {
        // C# also takes files of a project for them when its folder has "sd" in its name
        !self.is_added && self.archive.contains("sd")
    }
}

fn folder_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(end) if end > 0 => &path[..end],
        _ => "/",
    }
}

/// Finds an entry in a set by its path.
#[derive(Clone)]
struct ByPath(FileEntry);

impl Borrow<VfsPath> for ByPath {
    fn borrow(&self) -> &VfsPath {
        &self.0.path
    }
}

impl Hash for ByPath {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.path.hash(state);
    }
}

impl PartialEq for ByPath {
    fn eq(&self, other: &Self) -> bool {
        self.0.path == other.0.path
    }
}

impl Eq for ByPath {}

macro_rules! kinds {
    ($($(#[$note:meta])* $kind:ident)*) => {
        /// The lists of files that editors work with.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum FileKind {
            $($(#[$note])* $kind,)*
        }

        impl FileKind {
            pub const ALL: &[Self] = &[$(Self::$kind),*];
        }
    };
}

kinds! {
    /// `.msb`, without the automatic routes.
    Maps
    MapPieces
    Characters
    /// Also objects of the older games.
    Assets
    Parts
    Collisions
    /// `.btl`
    Lights
    /// The binders with lights, light atlases and light probes of Dark Souls II.
    Ds2Lights
    /// `.nva`
    Navmeshes
    /// For flying enemies (AC6).
    NavVolumes
    /// The limits of a mission (AC6).
    MapLimits
    MultiplayerWalls
    FogVolumes
    /// One `.ivinfobnd` for each level of quality.
    IrradianceVolumes
    /// The textures with irradiance volumes and reflections.
    EnvMapTextures
    BreakData
    AutoInvadePoints
    LightAtlases
    LightProbes
    EntryFileLists
    LoadLists
    /// AC6.
    PartsTokenIdLists
    /// One for each mission (AC6).
    AiThreadInfos
    Gparams
    /// Binders of effects. Some of Dark Souls III have only resources.
    Effects
    Texts
    Mtds
    Matbins
    Textures
    /// `.tpfbhd`
    PackedTextures
    /// Layouts of icons.
    Shoeboxes
    /// Scaleform movies of the menus.
    Movies
    TimeActs
    HavokAnimations
    HavokBehaviors
    HavokCharacters
    HavokCollisions
    HavokCutscenes
    HavokNavmeshes
    HavokRumbles
    HavokParts
    HavokAssets
    /// `.hks`
    HavokScripts
}

/// Which files there are, and which editor they are for. Cheap to clone; a clone doesn't see what is added later.
#[derive(Clone)]
pub struct Locator(Arc<Lists>);

#[derive(Clone)]
struct Lists {
    project_type: ProjectType,
    files: Vec<FileEntry>,
    unvalidated: Vec<FileEntry>,
    by_path: HashSet<ByPath>,
    /// The files of `files` that `by_path` leaves out: their path is there with another archive.
    copies: HashSet<(String, String)>,
    kinds: Vec<Vec<FileEntry>>,
}

impl Locator {
    /// Reads the game's file dictionary and looks for more files in the project's folder. Problems are warnings: with fewer
    /// files in the lists the project can still be used.
    pub(super) fn load(
        files: &ProjectFiles,
        descriptor: &Descriptor,
        settings: &ProjectSettings,
        text: &Text,
        on_step: &mut dyn FnMut(Step) -> Result<()>,
    ) -> Result<(Self, Vec<Warning>)> {
        let project_type = descriptor.project_type;
        let mut warnings = Vec::new();

        on_step(Step::Dictionary)?;
        let name = GameProfile::of(project_type).file_dictionary;
        let scan = settings.Project_Scan_Directory_For_Additions;
        let empty = || Self::new(project_type, Vec::new(), Vec::new());
        let mut locator = if name.is_empty() {
            empty()
        } else {
            let path = Assets::path("File Dictionaries").join(name);
            static LAST: Mutex<Vec<Indexed>> = Mutex::new(Vec::new());
            let read = || Indexed::load(&LAST, fs::read(&path)?, project_type, scan, |path| files.fs().exists(path));
            read().in_file(&path).unwrap_or_else(|error| {
                let message = text("PROJECT_Setup_File_Directory_Read_FAIL", &[&path.display().to_string()]);
                warnings.push(Warning { message, error: Some(error) });
                empty()
            })
        };
        if scan {
            on_step(Step::Scan)?;
            let (added, failures) = locator.find_new(files, settings, text);
            warnings.extend(failures);
            if !added.is_empty() {
                let lists = Arc::make_mut(&mut locator.0);
                lists.insert(added);
                // The dictionary is already in name order. A stable sort keeps
                // its entries ahead of additions with the same name.
                lists.files.sort_by(|a, b| culture_order(&a.name, &b.name));
            }
        }

        on_step(Step::Lists)?;
        let lists = Arc::make_mut(&mut locator.0);
        if project_type == ProjectType::DES {
            lists.remove_uncompressed_twins();
        }
        lists.sort_into_kinds();
        Ok((locator, warnings))
    }

    fn new(project_type: ProjectType, files: Vec<FileEntry>, unvalidated: Vec<FileEntry>) -> Self {
        let mut lists = Lists {
            project_type,
            files: Vec::with_capacity(files.len()),
            unvalidated,
            by_path: HashSet::with_capacity(files.len()),
            copies: HashSet::new(),
            kinds: Vec::new(),
        };
        lists.insert(files);
        Self(Arc::new(lists))
    }

    /// The files of one kind, in the order the lists show them.
    pub fn list(&self, kind: FileKind) -> &[FileEntry] {
        self.0.kinds.get(kind as usize).map_or(&[], |files| files)
    }

    /// Of several copies the one in full detail.
    pub fn find(&self, path: &VfsPath) -> Option<&FileEntry> {
        self.0.by_path.get(path).map(|entry| &entry.0)
    }

    /// Every file. One that is in several archives is there more than once.
    pub fn files(&self) -> &[FileEntry] {
        &self.0.files
    }

    /// Files of the dictionary that may not be in the game. Some are, such as the sounds of `sd_dlc02` in Elden Ring, so ask the
    /// file system before you use one.
    pub fn unvalidated(&self) -> &[FileEntry] {
        &self.0.unvalidated
    }

    /// Files in the project's folder that aren't in the lists yet, such as those a tool wrote. Reads the folder, so don't call it
    /// in an `edit`. Then give them to [`add`](Self::add).
    ///
    /// It looks whether or not `Project_Scan_Directory_For_Additions` is on; that setting is for opening a project.
    pub fn find_new(
        &self,
        files: &ProjectFiles,
        settings: &ProjectSettings,
        text: &Text,
    ) -> (Vec<FileEntry>, Vec<Warning>) {
        let (mut found, warnings) = scan::scan(files.root(), text);
        found.retain(|entry| self.find(&entry.path).is_none());
        if settings.Project_Scan_Directory_Strict_Mode {
            let known: HashSet<&str> = self.0.files.iter().map(|entry| folder_of(entry.path.key())).collect();
            found.retain(|entry| {
                let folder = folder_of(entry.path.key());
                ["/map", "/aeg", "/aet"].iter().any(|part| folder.contains(part)) || known.contains(folder)
            });
        }
        (found, warnings)
    }

    /// Puts new files at the end of the lists. Returns how many were new.
    pub fn add(&mut self, files: Vec<FileEntry>) -> usize {
        let files: Vec<_> = files.into_iter().filter(|entry| self.find(&entry.path).is_none()).collect();
        if files.is_empty() {
            return 0;
        }
        let lists = Arc::make_mut(&mut self.0);
        let before = lists.files.len();
        lists.insert(files);
        lists.sort_into_kinds();
        lists.files.len() - before
    }

    /// Takes a file out of the lists, such as one that only the project had and that was deleted.
    pub fn remove(&mut self, path: &VfsPath) {
        if self.find(path).is_none() {
            return;
        }
        let lists = Arc::make_mut(&mut self.0);
        lists.by_path.remove(path);
        lists.copies.retain(|(key, _)| key != path.key());
        lists.files.retain(|entry| entry.path != *path);
        lists.unvalidated.retain(|entry| entry.path != *path);
        lists.sort_into_kinds();
    }
}

impl Lists {
    fn insert(&mut self, files: Vec<FileEntry>) {
        let copy = |entry: &FileEntry| (entry.path.key().to_owned(), entry.archive.to_ascii_lowercase());
        for entry in files {
            let known = self.by_path.get(&entry.path).map(|known| known.0.clone());
            match known {
                Some(known) if known.archive.eq_ignore_ascii_case(&entry.archive) => continue,
                Some(_) if !self.copies.insert(copy(&entry)) => continue,
                Some(known) if known.is_low_detail() && !entry.is_low_detail() => {
                    self.copies.insert(copy(&known));
                    self.by_path.replace(ByPath(entry.clone()));
                }
                Some(_) => {}
                None => {
                    self.by_path.insert(ByPath(entry.clone()));
                }
            }
            self.files.push(entry);
        }
    }

    /// Demon's Souls has most files as `X` and `X.dcx` with the same content. Saving the second writes the first too.
    fn remove_uncompressed_twins(&mut self) {
        let by_path = &self.by_path;
        let has_twin = |path: &VfsPath| path.with_suffix(".dcx").is_ok_and(|twin| by_path.contains(&twin));
        let twins: Vec<_> = self.files.iter().map(|entry| has_twin(&entry.path)).collect();
        let mut twins = twins.into_iter();
        self.files.retain(|entry| {
            let is_twin = twins.next().unwrap_or(false);
            if is_twin {
                self.by_path.remove(&entry.path);
            }
            !is_twin
        });
    }

    fn sort_into_kinds(&mut self) {
        let mut kinds = vec![Vec::new(); FileKind::ALL.len()];
        for entry in &self.files {
            kinds_of(entry, self.project_type, |kind| kinds[kind as usize].push(entry.clone()));
        }
        if self.project_type == ProjectType::ER {
            // The game first, then its downloadable content
            kinds[FileKind::Texts as usize].sort_by_cached_key(|entry| {
                let has = |part| entry.name.contains(part);
                (culture_key(entry.folder()), has("dlc02"), has("dlc01"), culture_key(&entry.name))
            });
        }
        self.kinds = kinds;
    }
}

/// The lists that a file belongs to: `ProjectFileLocator.CompileDictionaries`. Case doesn't count, unlike in C#, as a project may
/// have `Map/MapStudio`.
fn kinds_of(entry: &FileEntry, game: ProjectType, mut add: impl FnMut(FileKind)) {
    use FileKind as K;
    use ProjectType as P;

    let profile = GameProfile::of(game);
    let extension = &*entry.extension;
    let folder = folder_of(entry.path.key());
    let is_in = |start: &str| folder.starts_with(start);
    let is_full = !entry.is_low_detail();
    // For lists that take files of the other archives when the game has no copies in low detail
    let is_detailed = is_full || !profile.low_detail_archives;
    let is_ds2_map = is_in("/model/map");
    // Prefabs of the Duskbloods are maps too
    let is_map = is_in("/map") || matches!(game, P::DB | P::DB_NT) && is_in("/asset/aep/mapstudio");
    let has_objects = profile.asset_layout == AssetLayout::Objects;
    let is_known = game != P::Undefined;
    let mut add_if = |condition: bool, kinds: &[FileKind]| {
        if condition {
            kinds.iter().for_each(|kind| add(*kind));
        }
    };

    // Lists with rules of their own for low detail
    if profile.ds2_layout {
        let is_binder = extension == "bnd";
        add_if(is_binder && is_in("/model/chr"), &[K::Characters, K::HavokCharacters]);
        add_if(is_binder && is_in("/model/obj"), &[K::Assets, K::HavokAssets]);
        add_if(is_binder && is_in("/model/parts"), &[K::Parts, K::HavokParts]);
        add_if(extension == "mapbhd" && is_ds2_map, &[K::MapPieces]);
    } else {
        add_if(extension == "chrbnd" && is_full, &[K::Characters, K::HavokCharacters]);
        if has_objects {
            add_if(is_known && extension == "objbnd" && is_in("/obj"), &[K::Assets, K::HavokAssets]);
        } else {
            add_if(extension == "geombnd" && is_in("/asset") && is_detailed, &[K::Assets]);
            add_if(extension == "geomhkxbnd" && is_in("/asset") && is_detailed, &[K::HavokAssets]);
        }
        add_if(is_known && extension == "partsbnd" && is_in("/parts") && is_detailed, &[K::Parts, K::HavokParts]);
        if profile.loose_map_pieces {
            add_if(is_map && extension == "flver", &[K::MapPieces]);
        } else {
            add_if(is_map && extension == "mapbnd" && is_detailed, &[K::MapPieces]);
        }
    }
    let is_collision = match profile.map_collision {
        MapCollision::None => false,
        MapCollision::Ds2Binders => extension == "hkxbhd" && is_ds2_map,
        MapCollision::LooseHkx => is_map && extension == "hkx",
        MapCollision::HkxBhd | MapCollision::LayeredHkxBhd => is_map && extension == "hkxbhd" && is_detailed,
    };
    add_if(is_collision, &[K::Collisions, K::HavokCollisions]);

    if !is_full {
        return;
    }

    if is_map {
        match extension {
            "msb" => add_if(!folder.contains("autoroute"), &[K::Maps]),
            "btl" => add_if(true, &[K::Lights]),
            "nva" => add_if(true, &[K::Navmeshes]),
            "nvva" => add_if(true, &[K::NavVolumes]),
            "msld" => add_if(true, &[K::MapLimits]),
            "mpw" => add_if(true, &[K::MultiplayerWalls]),
            "fvb" => add_if(true, &[K::FogVolumes]),
            "ivinfobnd" => add_if(true, &[K::IrradianceVolumes]),
            "tpfbnd" | "tpf" => add_if(entry.name.to_ascii_lowercase().contains("_envmap_"), &[K::EnvMapTextures]),
            "btab" => add_if(true, &[K::LightAtlases]),
            "btpb" => add_if(true, &[K::LightProbes]),
            "nvmhktbnd" => add_if(profile.navmesh == MapNavmesh::NvmHktBnd, &[K::HavokNavmeshes]),
            _ => {}
        }
    }
    let is_ds2 = profile.ds2_layout;
    match extension {
        "breakobj" | "breakgeom" => add_if(true, &[K::BreakData]),
        "aipbnd" => add_if(is_in("/other"), &[K::AutoInvadePoints]),
        "gibhd" => add_if(is_ds2_map, &[K::Ds2Lights, K::LightAtlases, K::LightProbes]),
        "entryfilelist" => {
            let has_them = matches!(game, P::DS3 | P::BB | P::SDT | P::ER | P::AC6 | P::NR | P::DB_NT | P::DB);
            add_if(has_them, &[K::EntryFileLists]);
        }
        "worldloadlistlist" => add_if(folder == "/map", &[K::LoadLists]),
        "loadlist" => add_if(folder == "/other", &[K::LoadLists]),
        "ptidlbnd" => add_if(game == P::AC6, &[K::PartsTokenIdLists]),
        "aith" => add_if(game == P::AC6 && folder == "/map/aithreadinfo", &[K::AiThreadInfos]),
        "gparam" => add_if(is_in("/param"), &[K::Gparams]),
        "gparambnd" => add_if(game == P::BB && is_in("/param"), &[K::Gparams]),
        "fltparam" => add_if(is_ds2 && is_in("/filter"), &[K::Gparams]),
        "msgbnd" => add_if(is_in("/msg"), &[K::Texts]),
        "fmg" => add_if(is_ds2 && is_in("/menu"), &[K::Texts]),
        "mtdbnd" => add_if(!is_ds2 && is_in("/mtd"), &[K::Mtds]),
        "matbinbnd" => add_if(is_in("/material"), &[K::Matbins]),
        "tpf" | "texbnd" | "commonbnd" | "objbnd" | "partsbnd" => add_if(true, &[K::Textures]),
        "ffxbnd" => {
            add_if(is_in("/sfx"), &[K::Effects]);
            add_if(true, &[K::Textures]);
        }
        "bnd" if is_ds2 => {
            let is_material = is_in("/material") && entry.name.eq_ignore_ascii_case("allmaterialbnd");
            add_if(is_material, &[K::Mtds]);
            add_if(folder == "/model/obj" || folder.contains("/model/parts"), &[K::Textures]);
        }
        "tpfbhd" => add_if(true, &[K::PackedTextures]),
        "sblytbnd" => add_if(true, &[K::Shoeboxes]),
        "gfx" => add_if(is_in("/menu"), &[K::Movies]),
        "anibnd" => {
            add_if(true, &[K::TimeActs, K::HavokAnimations]);
            // Bloodborne has no behbnds. A graph is in the binder without a suffix, the others have only animations
            add_if(game == P::BB && is_bloodborne_behavior(entry), &[K::HavokBehaviors]);
        }
        "behbnd" => add_if(true, &[K::HavokBehaviors]),
        "cutscenebnd" | "remobnd" => add_if(true, &[K::HavokCutscenes]),
        "rumblebnd" => add_if(true, &[K::HavokRumbles]),
        "hks" => add_if(true, &[K::HavokScripts]),
        _ => {}
    }
}

/// Whether a binder of Bloodborne can have a behavior graph: `/chr/cNNNN.anibnd`. 19 of the 194 have none.
pub fn is_bloodborne_behavior(entry: &FileEntry) -> bool {
    &*entry.extension == "anibnd" && folder_of(entry.path.key()) == "/chr" && !entry.name.contains('_')
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Dictionary {
    entries: Vec<DictionaryEntry>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct DictionaryEntry {
    archive: String,
    path: String,
    filename: String,
    extension: String,
    validated: bool,
}

/// An entry of the dictionary. One that isn't validated may not be in the game.
struct Listed {
    data: FileData,
    is_valid: bool,
}

/// Reuse the source and target dictionaries across project switches. No project files,
/// aliases or per-project choices are kept. Compare the complete contents
/// so replacing a dictionary in place also takes effect on the next open.
struct Indexed {
    bytes: Vec<u8>,
    by_name: bool,
    locator: Locator,
}

impl Indexed {
    fn load(
        last: &Mutex<Vec<Self>>,
        bytes: Vec<u8>,
        game: ProjectType,
        by_name: bool,
        exists: impl Fn(&VfsPath) -> bool,
    ) -> Result<Locator> {
        // DS1 resolves names against each installation, even for a byte-identical dictionary.
        if game != ProjectType::DS1 {
            let mut recent = last.lock();
            if let Some(at) = recent
                .iter()
                .position(|old| old.locator.0.project_type == game && old.by_name == by_name && old.bytes == bytes)
            {
                recent.swap(0, at);
                return Ok(recent[0].locator.clone());
            }
        }
        let mut entries = read_dictionary(&bytes)?;
        if game == ProjectType::DS1 {
            use_unpacked_names(&mut entries, exists);
        }
        let (valid, unvalidated): (Vec<_>, Vec<_>) = entries.into_iter().partition(|entry| entry.is_valid);
        let into_entries = |entries: Vec<Listed>| entries.into_iter().map(|entry| entry.data.into()).collect();
        let mut locator = Locator::new(game, into_entries(valid), into_entries(unvalidated));
        // As in C#, keep dictionary order when the project scan is disabled.
        if by_name {
            Arc::make_mut(&mut locator.0).files.sort_by_cached_key(|entry| culture_key(&entry.name));
        }
        if game != ProjectType::DS1 {
            let mut recent = last.lock();
            recent.retain(|old| old.locator.0.project_type != game);
            recent.truncate(1);
            recent.insert(0, Self { bytes, by_name, locator: locator.clone() });
        }
        Ok(locator)
    }
}

fn read_dictionary(bytes: &[u8]) -> Result<Vec<Listed>> {
    let entries = json::from_str::<Option<Dictionary>>(&json::decode(bytes))?.unwrap_or_default().entries;

    let mut texts: HashMap<String, Arc<str>> = HashMap::new();
    let mut shared = move |text: String| texts.entry(text).or_insert_with_key(|text| text.as_str().into()).clone();
    let listed = entries.into_iter().filter_map(|entry| {
        let path = VfsPath::new(&entry.path)
            .inspect_err(|error: &AppError| tracing::warn!("Left out of the file dictionary: {error}"));
        let data = FileData {
            path: path.ok()?,
            name: entry.filename,
            extension: shared(entry.extension),
            archive: shared(entry.archive),
            is_added: false,
        };
        Some(Listed { data, is_valid: entry.validated })
    });
    Ok(listed.collect())
}

/// The dictionary of Dark Souls has the names in its archives, but the game is modded unpacked, where files are neither
/// compressed nor named `.dcx`. So an entry takes the name that is on disk, and one that is there counts as validated.
fn use_unpacked_names(entries: &mut [Listed], exists: impl Fn(&VfsPath) -> bool) {
    for entry in entries {
        let path = &entry.data.path;
        if path.has_extension(".dcx") && !exists(path) {
            let unpacked = VfsPath::new(&path.as_str()[..path.as_str().len() - 4]);
            if let Some(unpacked) = unpacked.ok().filter(|unpacked| exists(unpacked)) {
                entry.data.path = unpacked;
                entry.is_valid = true;
            }
        } else if !entry.is_valid && exists(path) {
            entry.is_valid = true;
        }
    }
}

#[cfg(test)]
mod tests;
