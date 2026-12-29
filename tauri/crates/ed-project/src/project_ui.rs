//! Creating, importing, configuring and removing projects. Package `core-project-ui` (tauri/docs/wave-1.md). The list itself and
//! opening a project are commands of core-app-host.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::oodle;
use sb_contract::editor::EDITOR_IDS;
use sb_contract::{AppError, Descriptor, ErrorCode, InFile, ProjectType, Registry, Result, Shared, TaskContext};
use sb_core::app_host::{self, log_warning, text, Projects};
use sb_core::filter::{Candidate, Filter};
use sb_edit::wait_for_saves;
use sb_project::project_model::{
    delete_backup_files, delete_backup_folders, detect_games, effective_name, import_legacy, me3, new_descriptor,
    new_project_folder, scan_backup_files, scan_backup_folders, supports, validate, BackupFile, BackupFolder, Draft,
    Field, Problem,
};
use sb_settings::{AppData, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.app_task("project/games", |cx, (): ()| Ok(games(cx.shared())));
    r.app_query("project/search", |app, args: Search| Ok(search(&app.shared, &args)));
    r.app_task("project/check", |cx, form: ProjectForm| Ok(check(cx.shared(), &form)));
    r.app_task("project/create", |cx, new: NewProject| create(&cx, &new));
    r.app_task("project/import", |cx, path: String| import(&cx, Path::new(&path)));
    r.app_task("project/create-folder", |cx, name: String| create_folder(cx.shared(), &name));
    r.app_task("project/storage-folder", |_, (): ()| {
        let folder = AppData::projects();
        fs::create_dir_all(&folder).in_file(&folder)?;
        Ok(folder.display().to_string())
    });

    r.app_task("project/me3", |cx, guid: String| find_me3(cx.shared(), &guid));
    r.app_task("project/create-profile", |cx, guid: String| {
        let (descriptor, settings) = with_settings(cx.shared(), &guid)?;
        let profile = me3::create_profile(&descriptor, &settings.project, &text(cx.shared()))?;
        Ok(profile.display().to_string())
    });
    r.app_task("project/launch", |cx, guid: String| {
        let (descriptor, settings) = with_settings(cx.shared(), &guid)?;
        me3::launch(&descriptor, &settings.project, &text(cx.shared()))
    });

    r.app_task("project/find-backups", |cx, args: FindBackups| find_backups(&cx, &args));
    r.app_task("project/delete-backups", |cx, id: u32| delete_backups(&cx, id));
}

/// What a project can be made for. The games are in the order of the C# program.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Games {
    pub games: Vec<Game>,
    /// The editors that this version has. The switches of others keep their value, for the C# program.
    pub written: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub game: ProjectType,
    /// The short name: `ER`. The full name has the key `PROJECT_Enum_ProjectType_ER`.
    pub folder: &'static str,
    /// Its data folder, when Steam has installed it.
    pub installed: Option<String>,
    /// The editors that can work with it.
    pub editors: Vec<&'static str>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct Search {
    pub text: String,
    pub exact: bool,
}

/// What the user has entered so far.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectForm {
    /// Of a project in the list. null: a new one.
    pub guid: Option<String>,
    pub game: ProjectType,
    pub name: String,
    pub project_path: String,
    pub data_path: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FormCheck {
    /// In the order of the form, errors before warnings.
    pub problems: Vec<FormProblem>,
    /// The name the project gets: the one of its folder when none was entered.
    pub name: String,
    pub has_project_folder: bool,
    pub has_data_folder: bool,
    /// What `project/create-folder` would make. null without a name or a default mod folder in the settings.
    pub new_folder: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FormProblem {
    pub field: Field,
    /// Worth a look, but allowed.
    pub is_warning: bool,
    /// The localization key and what goes into it.
    pub key: &'static str,
    pub arguments: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewProject {
    pub game: ProjectType,
    pub name: String,
    pub project_path: String,
    pub data_path: String,
    pub folder_tag: String,
    /// The ids of the editors that are switched off. New projects have all others.
    pub editors_off: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Me3 {
    /// ME3 can start the game.
    pub is_supported: bool,
    pub profile: Option<String>,
    /// The folder for profiles is set and there.
    pub has_folder: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum BackupKind {
    /// `.prev` and `.bak`
    Files,
    /// The folders in `.backup`
    Folders,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct FindBackups {
    pub guid: String,
    pub kind: BackupKind,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FoundBackups {
    /// For `project/delete-backups`, which deletes these and no others. Only the last search can be used.
    pub id: u32,
    pub count: u32,
    /// How many of them are `.bak` files.
    pub bak_count: u32,
    /// `12.5 MB`
    pub size: String,
    /// The first ones, by their names.
    pub names: Vec<String>,
    /// Of the last one.
    pub last: Option<String>,
    /// There are `.bak` files that stay, because they are the game's original files.
    pub kept_originals: bool,
}

fn games(shared: &Shared) -> Games {
    let installed = detect_games();
    let games = ProjectType::GAMES.into_iter().map(|game| Game {
        game,
        folder: game.folder(),
        installed: installed.iter().find(|(found, _)| *found == game).map(|(_, folder)| folder.display().to_string()),
        editors: EDITOR_IDS.into_iter().filter(|editor| supports(editor, game)).collect(),
    });
    Games { games: games.collect(), written: shared.editors().iter().map(|editor| editor.id()).collect() }
}

/// The guids of the projects whose names match.
fn search(shared: &Shared, args: &Search) -> Vec<String> {
    let filter = Filter::parse(&args.text, args.exact);
    let projects = shared.get::<Projects>();
    let found = projects.list.iter().filter(|project| filter.matches(&Candidate::new(&project.project_name)));
    found.map(|project| project.project_guid.clone()).collect()
}

fn others(shared: &Shared) -> Vec<Descriptor> {
    shared.get::<Projects>().list.iter().map(|descriptor| Descriptor::clone(descriptor)).collect()
}

fn check(shared: &Shared, form: &ProjectForm) -> FormCheck {
    let mut descriptor = Descriptor {
        project_type: form.game,
        project_name: form.name.clone(),
        project_path: form.project_path.clone(),
        data_path: form.data_path.clone(),
        ..Descriptor::default()
    };
    if let Some(guid) = &form.guid {
        descriptor.project_guid.clone_from(guid);
    }
    let found = validate(&Draft { descriptor: &descriptor, is_new: form.guid.is_none(), others: &others(shared) });
    let is_there = |field| !found.iter().any(|problem| problem.field == field && !problem.is_warning);
    let (has_project_folder, has_data_folder) = (is_there(Field::ProjectPath), is_there(Field::DataPath));
    let mut problems: Vec<_> = found.into_iter().map(FormProblem::from).collect();
    if has_data_folder {
        problems.extend(missing_oodle(form.game, &form.data_path));
    }
    let folder = new_project_folder(&form.name, &shared.get::<Settings>().project);
    FormCheck {
        problems,
        name: effective_name(&descriptor),
        has_project_folder,
        has_data_folder,
        new_folder: folder.map(|folder| folder.display().to_string()),
    }
}

impl From<Problem> for FormProblem {
    fn from(Problem { field, is_warning, key, arguments }: Problem) -> Self {
        Self { field, is_warning, key, arguments }
    }
}

/// Without Oodle nothing of these games can be read. It comes with them, so it is missing only when the folder is another one or
/// not complete.
fn missing_oodle(game: ProjectType, data_path: &str) -> Option<FormProblem> {
    use ProjectType::*;
    const VERSIONS: [u32; 3] = [6, 8, 9];
    let has = |name: String| Path::new(data_path).join(name).is_file();
    let is_needed = matches!(game, SDT | ER | AC6 | NR);
    if !is_needed || VERSIONS.map(oodle::library_file_name).into_iter().any(has) || oodle::is_available() {
        return None;
    }
    let is_for_windows = !cfg!(windows) && VERSIONS.map(|n| format!("oo2core_{n}_win64.dll")).into_iter().any(has);
    let (key, arguments) = match is_for_windows {
        true => {
            let system = if cfg!(target_os = "macos") { "macOS" } else { "Linux" };
            ("PLATFORM_Oodle_Missing", vec![system.to_owned(), data_path.to_owned()])
        }
        false => ("PROJECT_Warning_No_Oodle", vec![data_path.to_owned()]),
    };
    Some(FormProblem { field: Field::DataPath, is_warning: true, key, arguments })
}

/// Adds a project to the list and gives its guid. `project/open` opens it.
fn create(cx: &TaskContext, new: &NewProject) -> Result<String> {
    let shared = cx.shared();
    let mut descriptor = Descriptor {
        project_type: new.game,
        project_name: new.name.clone(),
        project_path: new.project_path.clone(),
        data_path: new.data_path.clone(),
        folder_tag: new.folder_tag.clone(),
        ..new_descriptor()
    };
    for editor in &new.editors_off {
        let switch = descriptor.switch(editor);
        *switch.ok_or_else(|| AppError::invalid(format!("There is no editor \"{editor}\"")))? = false;
    }
    let problems = validate(&Draft { descriptor: &descriptor, is_new: true, others: &others(shared) });
    if let Some(problem) = problems.into_iter().find(|problem| !problem.is_warning) {
        let arguments: Vec<_> = problem.arguments.iter().map(String::as_str).collect();
        return Err(AppError::invalid(text(shared)(problem.key, &arguments)));
    }
    descriptor.project_name = effective_name(&descriptor);
    Ok(app_host::create(cx, &descriptor)?.project_guid.clone())
}

/// Adds the project that a `project.json` describes, also when its folders aren't there: the user can correct them. Only the game
/// can't be changed later.
fn import(cx: &TaskContext, path: &Path) -> Result<String> {
    let text = text(cx.shared());
    let file = path.display().to_string();
    let mut descriptor = import_legacy(path).map_err(|error| AppError {
        message: format!("{}\n{}", text("PROJECT_Setup_Read_Legacy_Project_FAIL", &[&file]), error.message),
        ..error
    })?;
    if descriptor.project_type == ProjectType::Undefined {
        return Err(AppError::invalid(text("PROJECT_Import_No_Game", &[&file])));
    }
    descriptor.project_name = effective_name(&descriptor);
    Ok(app_host::create(cx, &descriptor)?.project_guid.clone())
}

/// Makes a folder with the project's name in the default mod folder. One that is there already is taken as it is.
fn create_folder(shared: &Shared, name: &str) -> Result<String> {
    let refused = || AppError::new(ErrorCode::Refused, text(shared)("PROJECT_Create_New_Folder_Failed", &[name]));
    let folder = new_project_folder(name, &shared.get::<Settings>().project).ok_or_else(refused)?;
    let shown = folder.display().to_string();
    fs::create_dir_all(&folder).in_file(&folder).map_err(|error| AppError {
        message: format!("{}\n{}", text(shared)("PROJECT_Create_New_Folder_Failed", &[&shown]), error.message),
        ..error
    })?;
    Ok(shown)
}

fn with_settings(shared: &Shared, guid: &str) -> Result<(Arc<Descriptor>, Arc<Settings>)> {
    Ok((shared.get::<Projects>().descriptor(guid)?.clone(), shared.get::<Settings>()))
}

fn find_me3(shared: &Shared, guid: &str) -> Result<Me3> {
    let (descriptor, settings) = with_settings(shared, guid)?;
    let folder = PathBuf::from(&settings.project.Project_ME3_Profile_Directory);
    Ok(Me3 {
        is_supported: me3::is_supported(descriptor.project_type),
        profile: me3::find_profile(&descriptor, &settings.project).map(|profile| profile.display().to_string()),
        has_folder: !folder.as_os_str().is_empty() && folder.is_dir(),
    })
}

/// What the user was asked about, so that nothing else is deleted when he agrees.
#[derive(Clone, Default)]
struct Found(Arc<Mutex<BackupSearch>>);

#[derive(Default)]
struct BackupSearch {
    id: u32,
    reviewed: Option<(Arc<Descriptor>, Backups)>,
}

enum Backups {
    Files(Vec<BackupFile>),
    Folders(Vec<BackupFolder>),
}

// A project keeps its GUID when its folders are edited. The game path also determines which .bak files are originals.
fn check_backup_paths(shared: &Shared, reviewed: &Descriptor) -> Result<()> {
    let projects = shared.get::<Projects>();
    let current = projects.descriptor(&reviewed.project_guid)?;
    if current.project_path != reviewed.project_path || current.data_path != reviewed.data_path {
        return Err(AppError::conflict("The project or game folder changed. Search for backups again."));
    }
    Ok(())
}

/// How many names the question shows, as in C#.
const SHOWN: usize = 26;

fn find_backups(cx: &TaskContext, args: &FindBackups) -> Result<FoundBackups> {
    let shared = cx.shared();
    let projects = shared.get::<Projects>();
    let descriptor = projects.descriptor(&args.guid)?;
    if let Some(id) = projects.id_of(&args.guid) {
        // The folder of a save that runs isn't complete. When the project was closed meanwhile there is none
        let _ = wait_for_saves(&cx.for_project(id));
    }
    let text = text(shared);
    let mut kept_originals = false;
    let cancelled = || cx.check().is_err();
    let (backups, names, bak_count, size) = match args.kind {
        BackupKind::Files => {
            let found = scan_backup_files(descriptor, &text, &cancelled)?;
            kept_originals = found.kept_originals;
            let names: Vec<_> = found.files.iter().map(|file| file.name.clone()).collect();
            let bak_count = found.files.iter().filter(|file| file.is_bak).count();
            let size = found.files.iter().map(|file| file.size).sum();
            (Backups::Files(found.files), names, bak_count, size)
        }
        BackupKind::Folders => {
            let found = scan_backup_folders(descriptor, &text, &cancelled)?;
            let names = found.iter().map(|folder| folder.name.clone()).collect();
            let size = found.iter().map(|folder| folder.size).sum();
            (Backups::Folders(found), names, 0, size)
        }
    };
    cx.check()?;
    let store = shared.get::<Found>();
    let mut store = store.0.lock();
    check_backup_paths(shared, descriptor)?;
    store.id = store.id.wrapping_add(1);
    store.reviewed = Some((descriptor.clone(), backups));
    Ok(FoundBackups {
        id: store.id,
        count: names.len() as u32,
        bak_count: bak_count as u32,
        size: format_size(size),
        last: names.last().cloned(),
        names: names.into_iter().take(SHOWN).collect(),
        kept_originals,
    })
}

/// Gives what couldn't be deleted.
fn delete_backups(cx: &TaskContext, id: u32) -> Result<Vec<String>> {
    let shared = cx.shared();
    let (descriptor, backups) = {
        let store = shared.get::<Found>();
        let mut store = store.0.lock();
        if store.id == id {
            store.reviewed.take()
        } else {
            None
        }
    }
    .ok_or_else(|| AppError::conflict("Another search came in between"))?;
    check_backup_paths(shared, &descriptor)?;
    let text = text(shared);
    let warnings = match backups {
        Backups::Files(files) => delete_backup_files(&files, &text),
        Backups::Folders(folders) => delete_backup_folders(&folders, &text),
    };
    warnings.iter().for_each(log_warning);
    Ok(warnings.into_iter().map(|warning| warning.message).collect())
}

/// `FormatSize`: one decimal, left out when it is 0.
fn format_size(bytes: u64) -> String {
    let mut size = bytes as f64;
    let mut units = ["B", "KB", "MB", "GB"].into_iter();
    let mut unit = units.next().unwrap_or_default();
    for next in units {
        if size < 1024.0 {
            break;
        }
        (size, unit) = (size / 1024.0, next);
    }
    let number = format!("{:.1}", (size * 10.0).round() / 10.0);
    format!("{} {unit}", number.strip_suffix(".0").unwrap_or(&number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        let sizes = [0, 1023, 1024, 1536, 1_310_720, 5 << 40];
        assert_eq!(sizes.map(format_size), ["0 B", "1023 B", "1 KB", "1.5 KB", "1.3 MB", "5120 GB"]);
    }
}
