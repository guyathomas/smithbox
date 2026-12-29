//! The Developer Kit has its own read-only, unmodded sources. Opening a
//! source never creates a project, document, mod folder or save destination.
mod assets;
mod descriptors;
mod strip;

use super::{
    dictionary::Dictionary,
    enabled,
    output::{existing, Destination, Output},
    report::Report,
};
use sb_containers::ReadOptions;
use sb_contract::{App, AppError, InFile, ProjectType, Registry, Result, Shared, TaskContext};
use sb_project::{
    project_model::{containers_game, read_options, GameProfile},
    vfs::{english, open_game, FileSystem, OpenOptions, VfsPath},
};
use sb_settings::{settings::json, Assets, Settings};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use ts_rs::TS;

pub(super) fn register(r: &mut Registry) {
    r.app_query("developer/kit", sources);
    r.app_task("developer/kit/open", open);
    r.app_edit("developer/kit/close", close);
    r.app_task("developer/kit/export", export);
}

#[derive(Default)]
struct Kit(Mutex<Sources>);

#[derive(Default)]
struct Sources {
    revision: u32,
    games: Vec<Arc<Source>>,
}

struct Source {
    game: ProjectType,
    folder: String,
    data: String,
    root: PathBuf,
    files: Arc<dyn FileSystem>,
    options: ReadOptions,
    dictionary: Dictionary,
}

#[derive(Serialize, TS)]
#[ts(rename = "DeveloperSources")]
struct Status {
    revision: u32,
    sources: Vec<StatusRow>,
}

#[derive(Serialize, TS)]
#[ts(rename = "DeveloperSource")]
struct StatusRow {
    game: ProjectType,
    key: String,
    entries: Option<usize>,
    stale: bool,
}

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperKitExport")]
struct Export {
    game: ProjectType,
    revision: u32,
    kind: Kind,
    destination: Destination,
}

#[derive(Deserialize, TS, Clone, Copy, PartialEq, Eq)]
#[ts(rename = "DeveloperKitAction")]
enum Kind {
    Validate,
    SpeedTree,
    Grass,
    Edge,
    Havok,
    StripTrees,
    StripGrass,
}

fn folder(settings: &Settings, game: ProjectType) -> &str {
    use ProjectType::*;
    let dev = &settings.developer;
    match game {
        Undefined => "",
        DES => &dev.DEVKIT_DataPath_DES,
        DS1 => &dev.DEVKIT_DataPath_DS1,
        DS1R => &dev.DEVKIT_DataPath_DS1R,
        DS2 => &dev.DEVKIT_DataPath_DS2,
        DS2S => &dev.DEVKIT_DataPath_DS2S,
        BB => &dev.DEVKIT_DataPath_BB,
        DS3 => &dev.DEVKIT_DataPath_DS3,
        SDT => &dev.DEVKIT_DataPath_SDT,
        ER => &dev.DEVKIT_DataPath_ER,
        AC6 => &dev.DEVKIT_DataPath_AC6,
        NR => &dev.DEVKIT_DataPath_NR,
        DB_NT => &dev.DEVKIT_DataPath_DB_NT,
        DB => &dev.DEVKIT_DataPath_DB,
    }
}

fn same_folders(a: &Settings, b: &Settings) -> bool {
    a.developer.DEVKIT_DataPath_DataFolder == b.developer.DEVKIT_DataPath_DataFolder
        && ProjectType::GAMES.iter().all(|game| folder(a, *game) == folder(b, *game))
}

impl Source {
    fn current(&self, settings: &Settings) -> bool {
        folder(settings, self.game) == self.folder && settings.developer.DEVKIT_DataPath_DataFolder == self.data
    }

    fn open(cx: &TaskContext, report: &mut Report, settings: &Settings, game: ProjectType) -> Result<Self> {
        let folder = folder(settings, game);
        let root = existing(folder)?;
        let data = &settings.developer.DEVKIT_DataPath_DataFolder;
        if !data.trim().is_empty() {
            existing(data)?;
        }
        let options =
            OpenOptions { prefer_loose: true, dictionaries: asset(data, "UXM Dictionaries"), text: english() };
        let canonical = root.to_str().ok_or_else(|| AppError::invalid("Invalid game directory."))?;
        let (files, warnings) = open_game(game, canonical, &options, |_, _| cx.check())?;
        for warning in warnings {
            report.note(game.folder(), warning.message);
        }
        let filename = GameProfile::of(game).file_dictionary;
        let path = asset(data, "File Dictionaries").join(filename);
        let dictionary: Dictionary = read_json(&path)?;
        Ok(Self {
            game,
            folder: folder.to_owned(),
            data: data.to_owned(),
            root,
            files,
            options: read_options(containers_game(game)?, settings),
            dictionary,
        })
    }

    fn target(&self) -> &'static str {
        self.game.folder()
    }
}

/// The Developer Kit can point at an alternate Assets tree. When only one
/// set of dictionaries has been replaced, other data still comes from Smithbox.
fn asset(data: &str, folder: &str) -> PathBuf {
    let path = Path::new(data).join(folder);
    if !data.trim().is_empty() && path.is_dir() {
        path
    } else {
        Assets::path(folder)
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).in_file(path)?;
    json::from_str(&json::decode(&bytes)).in_file(path)
}

fn sources(app: &App, (): ()) -> Result<Status> {
    enabled(&app.shared)?;
    let settings = app.shared.get::<Settings>();
    let kit = app.shared.get::<Kit>();
    let data = kit.0.lock().unwrap_or_else(|e| e.into_inner());
    let sources = ProjectType::GAMES
        .into_iter()
        .map(|game| {
            let source = data.games.iter().find(|s| s.game == game);
            StatusRow {
                game,
                key: game.folder().to_owned(),
                entries: source.map(|s| s.dictionary.entries.len()),
                stale: source.is_some_and(|s| !s.current(&settings)),
            }
        })
        .collect();
    Ok(Status { revision: data.revision, sources })
}

fn open(cx: TaskContext, (): ()) -> Result<Report> {
    enabled(cx.shared())?;
    let settings = cx.shared().get::<Settings>();
    let kit = cx.shared().get::<Kit>();
    let revision = kit.0.lock().unwrap_or_else(|e| e.into_inner()).revision;
    let games = ProjectType::GAMES.into_iter().filter(|g| !folder(&settings, *g).trim().is_empty()).collect::<Vec<_>>();
    if games.is_empty() {
        return Err(AppError::invalid("Configure at least one game folder."));
    }
    let mut opened = Vec::new();
    let mut report = Report::default();
    for game in games.iter().copied() {
        report.checking(&cx, game.folder(), games.len())?;
        match Source::open(&cx, &mut report, &settings, game) {
            Ok(source) => opened.push(Arc::new(source)),
            Err(error) => {
                cx.check()?;
                report.failed(game.folder(), error);
            }
        }
    }
    cx.check()?;
    enabled(cx.shared())?;
    let now = cx.shared().get::<Settings>();
    let mut data = kit.0.lock().unwrap_or_else(|e| e.into_inner());
    if data.revision != revision || !same_folders(&settings, &now) {
        return Err(stale());
    }
    data.revision = data.revision.wrapping_add(1);
    let previous = std::mem::replace(&mut data.games, opened);
    drop(data);
    drop(previous);
    Ok(report)
}

fn close(app: &mut App, (): ()) -> Result<()> {
    // Also available after disabling Developer Tools to release archive handles.
    let kit = app.shared.get::<Kit>();
    let mut data = kit.0.lock().unwrap_or_else(|e| e.into_inner());
    data.revision = data.revision.wrapping_add(1);
    let previous = std::mem::take(&mut data.games);
    drop(data);
    drop(previous);
    Ok(())
}

fn stale() -> AppError {
    AppError::conflict("Developer Kit sources changed. Open them again.")
}

/// Protect game installations even when a dictionary failed to open or the
/// normal project list contains a different build of the same game.
pub(super) fn check_location(shared: &Shared, out: &Path, mirror: bool) -> Result<()> {
    let check = |root: &Path| -> Result<()> {
        if out.starts_with(root) || (mirror && root.starts_with(out)) {
            Err(AppError::invalid("Choose an output folder separate from every game folder."))
        } else {
            Ok(())
        }
    };
    let settings = shared.get::<Settings>();
    let projects = shared.get::<sb_core::app_host::Projects>();
    let configured = ProjectType::GAMES.into_iter().map(|game| folder(&settings, game));
    for path in configured.chain(projects.list.iter().map(|p| p.data_path.as_str())) {
        if path.is_empty() {
            continue;
        }
        if let Ok(root) = existing(path) {
            check(&root)?;
        }
    }
    let kit = shared.get::<Kit>();
    let data = kit.0.lock().unwrap_or_else(|e| e.into_inner());
    for game in &data.games {
        check(&game.root)?;
    }
    Ok(())
}

fn selected(shared: &Shared, game: ProjectType, revision: u32) -> Result<Arc<Source>> {
    enabled(shared)?;
    let settings = shared.get::<Settings>();
    let kit = shared.get::<Kit>();
    let data = kit.0.lock().unwrap_or_else(|e| e.into_inner());
    if data.revision != revision {
        return Err(stale());
    }
    let source = data.games.iter().find(|s| s.game == game && s.current(&settings)).ok_or_else(stale)?;
    Ok(source.clone())
}

fn export(cx: TaskContext, args: Export) -> Result<Report> {
    enabled(cx.shared())?;
    let source = selected(cx.shared(), args.game, args.revision)?;
    if args.kind == Kind::Havok {
        return descriptors::find(&cx, &source);
    }
    let to = Output::new(&cx, &args.destination)?;
    let mirror = matches!(args.kind, Kind::StripGrass | Kind::StripTrees);
    if mirror {
        check_location(cx.shared(), to.root(), true)?;
    }
    let settings = cx.shared().get::<Settings>();
    let check = || -> Result<()> {
        cx.check()?;
        if !same_folders(&settings, &cx.shared().get::<Settings>()) {
            return Err(stale());
        }
        selected(cx.shared(), args.game, args.revision)?;
        if mirror {
            check_location(cx.shared(), to.root(), true)?;
        }
        Ok(())
    };
    match args.kind {
        Kind::Validate => validate(&cx, &source, &to, &check),
        Kind::StripTrees | Kind::StripGrass => strip::maps(&cx, &source, &to, args.kind, &check),
        Kind::SpeedTree | Kind::Grass | Kind::Edge => assets::list(&cx, &source, &to, args.kind, &check),
        Kind::Havok => unreachable!(),
    }
}

fn validate(cx: &TaskContext, source: &Source, to: &Output, check: &impl Fn() -> Result<()>) -> Result<Report> {
    let mut report = Report::default();
    let mut verified = Vec::with_capacity(source.dictionary.entries.len());
    for entry in &source.dictionary.entries {
        report.checking(cx, &entry.path, source.dictionary.entries.len())?;
        let valid = match VfsPath::new(&entry.path) {
            Ok(path) => source.files.exists(&path),
            Err(error) => {
                report.failed(&entry.path, error);
                false
            }
        };
        report.changed += usize::from(valid != entry.validated);
        verified.push(valid);
    }
    check()?;
    let dictionary = source.dictionary.validated(&verified);
    to.json_checked(cx, &mut report, "validated_file_dictionary.json", &dictionary, check)?;
    Ok(report)
}
