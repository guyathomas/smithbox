//! Project descriptors, the list of the game's files, aliases, and what each game has. Package `core-project-model`
//! (tauri/docs/wave-1.md).
//!
//! Nearly everything here reads files, so call it in a task.

mod aliases;
mod backups;
mod conditions;
mod containers;
mod descriptors;
mod draft;
mod locator;
pub mod me3;
pub mod names;
mod profile;
mod registry;
mod scan;
mod steam;

use std::path::Path;

use sb_contract::{AppError, Descriptor, Part, ProjectType, Registry, Result};
use sb_settings::{Assets, Settings};

use crate::vfs::{OpenOptions, ProjectFiles, Text, Warning};

pub use aliases::{animation_sets, AliasEntry, AliasType, Aliases, TextureOwner};
pub use backups::{
    delete_backup_files, delete_backup_folders, find_backup_files, find_backup_folders, scan_backup_files,
    scan_backup_folders, BackupFile, BackupFiles, BackupFolder,
};
pub use conditions::{
    available, behavior_registration_refusal, supports, supports_fx_playback, uses_bhv_behaviors, uses_wwise,
};
pub use containers::{
    compress_for_save, compression_override, containers_game, is_kraken, read_options, save_compression,
};
pub use descriptors::{import_legacy, Descriptors};
pub use draft::{
    apply_configuration, effective_name, enable_all_editors, has_same_configuration, new_descriptor,
    new_project_folder, validate, Draft, Field, Problem,
};
pub use locator::{is_bloodborne_behavior, FileData, FileEntry, FileKind, Locator};
pub use profile::{AssetLayout, GameProfile, MapCollision, MapNavmesh};
pub use steam::{detect_games, find_game};

/// The commands for all this are those of core-app-host and core-project-ui.
pub fn register(_r: &mut Registry) {}

/// What every editor needs to know about an open project. Cheap to clone, so a task can take a copy and use it without
/// holding a lock; files that are added to the project's own [`Locator`] later aren't in the copy.
#[derive(Clone)]
pub struct ProjectModel {
    pub descriptor: Descriptor,
    pub files: ProjectFiles,
    pub locator: Locator,
    pub aliases: Aliases,
    pub profile: &'static GameProfile,
}

impl Part for ProjectModel {}

/// Where opening a project is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Archives { done: usize, count: usize },
    Dictionary,
    Scan,
    Lists,
    Aliases,
}

impl Step {
    /// The localization key of what the user sees.
    pub fn key(self) -> &'static str {
        match self {
            Self::Archives { .. } => "PROJECT_Setup_Progress_Step_Setup_VFS",
            Self::Dictionary => "PROJECT_Setup_Locator_Compile_Root_Dir",
            Self::Scan => "PROJECT_Setup_Locator_Compile_Project_Dir",
            Self::Lists => "PROJECT_Setup_Locator_Compile_Editor_Dir",
            Self::Aliases => "PROJECT_Setup_Progress_Step_Load_Project_Data",
        }
    }

    /// Of opening the project with its editors, as in C#. The editors take the rest, from 0.4 on.
    pub fn fraction(self) -> f32 {
        match self {
            Self::Archives { done, count } => 0.05 + 0.15 * (done as f32 / count.max(1) as f32),
            Self::Dictionary => 0.25,
            Self::Scan => 0.3,
            Self::Lists => 0.35,
            Self::Aliases => 0.38,
        }
    }
}

impl ProjectModel {
    /// Opens the files of a project. `on_step` can stop it with an error. What isn't as it should be but doesn't stop the
    /// project from being used is a warning, for the log.
    pub fn open(
        descriptor: &Descriptor,
        settings: &Settings,
        text: &Text,
        mut on_step: impl FnMut(Step) -> Result<()>,
    ) -> Result<(Self, Vec<Warning>)> {
        Self::check(descriptor, text)?;
        let options = OpenOptions {
            prefer_loose: settings.project.Project_VFS_Prefer_Loose_Files,
            dictionaries: Assets::path("UXM Dictionaries"),
            text: text.clone(),
        };
        let (files, mut warnings) =
            ProjectFiles::open(descriptor, &options, |done, count| on_step(Step::Archives { done, count }))?;
        let (locator, more) = Locator::load(&files, descriptor, &settings.project, text, &mut on_step)?;
        warnings.extend(more);
        on_step(Step::Aliases)?;
        let (aliases, more) = Aliases::load(&files, descriptor.project_type, &settings.project, text);
        warnings.extend(more);

        let profile = GameProfile::of(descriptor.project_type);
        Ok((Self { descriptor: descriptor.clone(), files, locator, aliases, profile }, warnings))
    }

    /// Whether the project can be opened (`ProjectEntry.ValidateForInit`): without the game's folder every vanilla file
    /// would seem to be missing.
    pub fn check(descriptor: &Descriptor, text: &Text) -> Result<()> {
        if descriptor.project_type == ProjectType::Undefined {
            return Err(AppError::invalid(text("PROJECT_Setup_Failed_Init_Undefined_Type", &[])));
        }
        for (path, key) in [
            (&descriptor.project_path, "PROJECT_Setup_Failed_Init_Bad_Project_Path"),
            (&descriptor.data_path, "PROJECT_Setup_Failed_Init_Bad_Data_Path"),
        ] {
            if path.trim().is_empty() || !Path::new(path).is_dir() {
                let error = AppError::from(std::io::Error::from(std::io::ErrorKind::NotFound));
                return Err(AppError { message: text(key, &[path]), ..error.with_details(path) });
            }
        }
        Ok(())
    }
}
