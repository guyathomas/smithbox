//! Reads the time acts of a binder. None of it needs a lock.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;
use std::thread;

use sb_contract::{AppError, Project, ProjectType, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::names::pure_file_name;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{FileSystem, Text, VfsPath};
use sb_scripts::tae::Tae;
use sb_settings::{Localization, Settings};

use super::binders::{BinderFormat, Reader};
use super::model::{Ids, TimeAct, TimeActEntry, TimeActFile};
use super::rules::SourceRules;
use super::text_of;

/// What a project's files are read with.
#[derive(Clone)]
pub struct Reading {
    pub format: BinderFormat,
    pub text: Text,
}

/// A binder with this file has its time acts at other IDs.
const VERSION_MARKER: i32 = 9_999_999;

/// Some binders have empty files for categories that aren't used.
pub(super) const SHORTEST: usize = 4;

pub(super) fn is_time_act(name: Option<&str>) -> bool {
    name.is_some_and(|name| to_lower_invariant(name).contains(".tae"))
}

/// Whether a binder is there and has any time acts.
pub(super) fn has_time_acts(files: &dyn FileSystem, path: &VfsPath, format: &BinderFormat) -> Result<bool> {
    let Some(binder) = Reader::open(files, path, format)? else { return Ok(false) };
    let binder = binder.into_anibnd(format)?;
    for file in binder.files().iter().filter(|file| is_time_act(file.name.as_deref())) {
        if binder.read(file)?.len() >= SHORTEST {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The time acts of a binder, in the order of their binder IDs. None when there is no such binder.
///
/// It can be one of another folder or project than the one that is open.
pub fn read_time_acts(
    files: &dyn FileSystem,
    path: &VfsPath,
    rules: SourceRules,
    format: &BinderFormat,
) -> Result<Vec<TimeActFile>> {
    let Some(binder) = Reader::open(files, path, format)? else { return Ok(Vec::new()) };
    let binder = binder.into_anibnd(format)?;
    let is_marked = binder.files().iter().any(|file| file.id == VERSION_MARKER);
    let first = if is_marked && rules.game != ProjectType::DES { 5_000_000 } else { 3_000_000 };

    let mut found = Vec::new();
    for file in binder.files().iter().filter(|file| is_time_act(file.name.as_deref())) {
        let bytes = binder.read(file)?;
        if bytes.len() < SHORTEST {
            continue;
        }
        found.push(TimeActFile {
            name: pure_file_name(file.name.as_deref().unwrap_or_default()).to_owned(),
            file_id: file.id,
            category: rules.category_of_file(file.id, first),
            path: file.name.clone(),
            flags: file.flags,
            compression: file.compression_type,
            bytes: bytes.into(),
        });
    }
    found.sort_by_key(|file| file.file_id);
    Ok(found)
}

impl Reading {
    pub fn of(project: &Project) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let format = BinderFormat::new(game, &project.shared.get::<Settings>());
        Ok(Self { format, text: text_of(project.shared.get::<Localization>()) })
    }

    /// `None` when it can't be read, which is in the log.
    pub fn parse(&self, file: &TimeActFile) -> Option<ParsedTimeAct> {
        match sb_containers::read_file_with::<Tae>(&file.bytes, self.format.options()) {
            Ok((data, compression)) => Some(ParsedTimeAct { data, compression }),
            Err(error) => {
                tracing::error!("{}: {error}", (self.text)("TAE_Data_Failed_To_Read_TimeAct", &[&file.name]));
                None
            }
        }
    }
}

/// A time act whose objects have no ids yet.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedTimeAct {
    pub data: Tae,
    /// Of the file itself. The games' have none beside that of the binder.
    pub compression: sb_containers::DcxType,
}

/// The time acts of a source before they have ids.
pub(super) struct ReadSource(Vec<(TimeActFile, Option<ParsedTimeAct>)>);

impl ReadSource {
    pub fn read(
        files: &dyn FileSystem,
        path: &VfsPath,
        rules: SourceRules,
        reading: &Reading,
        check: &(dyn Fn() -> Result<()> + Sync),
    ) -> Result<Self> {
        let files = read_time_acts(files, path, rules, &reading.format)?;
        // The player has hundreds of them
        let count = thread::available_parallelism().map_or(1, usize::from).min(files.len());
        let next = AtomicUsize::new(0);
        let parsed: Vec<OnceLock<_>> = files.iter().map(|_| OnceLock::new()).collect();
        let work = || -> Result<()> {
            while let Some((file, parsed)) =
                Some(next.fetch_add(1, Relaxed)).and_then(|at| files.get(at).zip(parsed.get(at)))
            {
                check()?;
                parsed.get_or_init(|| reading.parse(file));
            }
            Ok(())
        };
        thread::scope(|scope| {
            let workers: Vec<_> = (0..count).map(|_| scope.spawn(work)).collect();
            let broke = |_| Err(AppError::internal("Reading the time acts broke off"));
            workers.into_iter().try_for_each(|worker| worker.join().unwrap_or_else(broke))
        })?;
        let parsed = parsed.into_iter().map(|parsed| parsed.into_inner().flatten());
        Ok(Self(files.into_iter().zip(parsed).collect()))
    }

    /// As they are in the binder.
    pub fn files(&self) -> Vec<TimeActFile> {
        self.0.iter().map(|(file, _)| file.clone()).collect()
    }

    pub fn id_count(&self) -> usize {
        self.0.iter().map(|(_, parsed)| TimeActEntry::id_count(parsed.as_ref())).sum()
    }

    pub fn into_entries(self, ids: &mut Ids) -> Vec<TimeActEntry> {
        let entry = |(file, parsed): (TimeActFile, Option<ParsedTimeAct>)| {
            TimeActEntry::new(ids.take(), file, parsed.map(|parsed| TimeAct::new(parsed, ids)))
        };
        self.0.into_iter().map(entry).collect()
    }
}

impl TimeActEntry {
    /// How many ids a time act needs with everything in it.
    pub fn id_count(parsed: Option<&ParsedTimeAct>) -> usize {
        1 + parsed.map_or(0, |parsed| TimeAct::id_count(&parsed.data))
    }
}
