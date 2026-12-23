//! Loading, unloading, and the editor as the host knows it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;

use sb_containers::{read_file_with, Bnd4, ReadOptions};
use sb_contract::{
    AppError, Availability, Descriptor, DocId, Editor, Project, Result, SaveReport, SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, IdBlocks, UnsavedRule};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{self, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::FileSystem;
use sb_scripts::bhv::Bhv;
use sb_settings::{Assets, Localization, Settings};

use super::file::{BhvFile, Entry, Ids};
use super::saving::save;
use super::status::GameEntries;
use super::{BhvBank, BhvBinder, BhvEnums, BhvSelection, EDITOR};

/// Reads every binder with behaviors. What can't be read is in the log and left out. A second call replaces everything, also
/// what is unsaved and selected. It fails with `Conflict` when something was saved meanwhile, as it may have read the old file.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let (model, settings, words, saves) = cx.read(|project| {
        let shared = &project.shared;
        let model = project.parts.get::<ProjectModel>()?.clone();
        Ok((model, shared.get::<Settings>(), shared.get::<Localization>(), saves(project)))
    })?;
    let options = ReadOptions { ignore_asserts: settings.program.System_Ignore_Read_Asserts, dcx_fallback: None };

    let enums = BhvEnums::load(&Assets::path("PARAM/AC6/Tdfs"), |path, error| {
        let path = path.display().to_string();
        tracing::error!("{}: {error}", words.format("BHV_Data_Log_Failed_to_Read_Enum", &[&path]));
    });

    // Two archives of the game can have a file with the same path, and it can be open only once
    let mut seen = HashSet::new();
    let entries = model.locator.list(FileKind::HavokBehaviors).iter();
    let entries: Vec<_> = entries.filter(|entry| seen.insert(entry.path.clone())).collect();
    let read = in_parallel(cx, &entries, |entry| read_binder(entry, model.files.fs(), &options, &words))?;
    let mut binders = Vec::new();
    for (binder, problems) in read {
        for (message, error) in problems {
            match error {
                Some(error) => tracing::error!("{message}: {error}"),
                None => tracing::error!("{message}"),
            }
        }
        binders.extend(binder.filter(|binder| !binder.files.is_empty()));
    }
    // As `StringComparer.OrdinalIgnoreCase` does
    binders.sort_by_cached_key(|binder| binder.name.to_uppercase());

    let count = |binder: &BhvBinder| binder.files.iter().map(|file| Ids::count(&file.bhv)).sum::<usize>();
    let count = u32::try_from(binders.iter().map(count).sum::<usize>());
    let count = count.map_err(|error| AppError::internal(error.to_string()))?;
    let mut free = cx.read(|project| Ok(project.ids(count)))?;
    let mut blocks = Vec::new();
    for file in binders.iter_mut().flat_map(|binder| &mut binder.files) {
        let start = free.start;
        file.ids = Arc::new(Ids::new(&file.bhv, &mut free));
        blocks.push(start..free.start);
    }

    let count = binders.len();
    cx.edit(|project| {
        if project.is_saving() || self::saves(project) != saves {
            return Err(AppError::conflict("The project was saved while its behaviors were read"));
        }
        close(project)?;
        let bank = open(project, binders, blocks, enums)?;
        project.parts.insert(BhvBank { saves, ..bank });
        project.parts.insert(BhvSelection::default());
        Ok(())
    })?;
    tracing::info!("{}", words.format("BHV_Data_Setup_Primary_Bank_PASS", &[&count]));
    Ok(())
}

/// How often behaviors of the project were saved.
fn saves(project: &Project) -> u32 {
    project.parts.get::<BhvBank>().map_or(0, |bank| bank.saves)
}

/// Closes the files with all that is unsaved in them. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    close(project)
}

fn close(project: &mut Project) -> Result<()> {
    let open: Vec<_> = match project.parts.get::<BhvBank>() {
        Ok(bank) => bank.files().map(|file| file.id).collect(),
        Err(_) => return Ok(()),
    };
    // Takes back a live value, for which the bank must be there
    for doc in &open {
        project.drop_touching(*doc)?;
    }
    // Before they are closed: `sb-edit` announces the unsaved files after each one, and now there are none
    project.parts.remove::<BhvBank>();
    project.parts.remove::<BhvSelection>();
    for doc in open {
        project.close_doc(doc)?;
    }
    Ok(())
}

/// Makes each file a document, called as in the list of unsaved files.
fn open(project: &mut Project, mut binders: Vec<BhvBinder>, ids: Vec<Range<u32>>, enums: BhvEnums) -> Result<BhvBank> {
    let (mut places, mut blocks) = (HashMap::new(), IdBlocks::default());
    let mut ids = ids.into_iter();
    for (at, binder) in binders.iter_mut().enumerate() {
        for (index, file) in binder.files.iter_mut().enumerate() {
            let mut name = format!("{} : {}", binder.path, file.key());
            if file.entry.nth > 0 {
                name.push_str(&format!(" ({})", file.entry.nth + 1));
            }
            file.id = project.open_doc(DocKey::new(EDITOR, name), UnsavedRule::Differs)?;
            places.insert(file.id, (at, index));
            blocks.insert(ids.next().unwrap_or_default(), file.id);
        }
    }
    Ok(BhvBank { binders, enums: Arc::new(enums), places, blocks, saves: 0 })
}

pub(super) fn is_bhv(name: &str) -> bool {
    name.len().checked_sub(4).and_then(|start| name.get(start..)).is_some_and(|end| end.eq_ignore_ascii_case(".bhv"))
}

type Problem = (String, Option<AppError>);

/// The files have no ids yet. `None` when the binder can't be read.
fn read_binder(
    entry: &FileEntry,
    fs: &dyn FileSystem,
    options: &ReadOptions,
    words: &Localization,
) -> (Option<BhvBinder>, Vec<Problem>) {
    let path = entry.path.as_str();
    let binder = match fs.try_read(&entry.path) {
        Ok(Some(data)) => read_file_with::<Bnd4>(&data, options).map_err(AppError::from),
        Ok(None) => return (None, vec![(words.format("BHV_Data_Log_Failed_to_Find_File", &[&path]), None)]),
        Err(error) => Err(error),
    };
    let entries = match binder {
        Ok((binder, _)) => binder.files,
        Err(error) => {
            return (None, vec![(words.format("BHV_Data_Log_Failed_to_Read_File", &[&path]), Some(error))]);
        }
    };
    let mut binder = BhvBinder {
        name: entry.name.clone(),
        path: entry.path.clone(),
        files: Vec::new(),
        unreadable: Vec::new(),
        other_entries: 0,
        game: Arc::new(GameEntries::new(*options)),
    };
    let mut problems = Vec::new();
    let mut names: HashMap<_, usize> = HashMap::new();
    for item in entries {
        let Some(name) = item.name.filter(|name| is_bhv(name)) else {
            binder.other_entries += 1;
            continue;
        };
        let same = names.entry(to_lower_invariant(&name)).or_default();
        let nth = *same;
        *same += 1;
        match read_file_with::<Bhv>(&item.bytes, options) {
            Ok((bhv, compression)) => binder.files.push(BhvFile {
                id: DocId(0),
                entry: Entry { name, id: item.id, nth, compression },
                bhv: Arc::new(bhv),
                ids: Arc::default(),
                saved: item.bytes.into(),
            }),
            Err(error) => {
                let message = words.format("BHV_Data_Log_Failed_to_Read_BHV", &[&name, &entry.name]);
                problems.push((message, Some(error.into())));
                binder.unreadable.push(name);
            }
        }
    }
    (Some(binder), problems)
}

/// The results in the order of the items.
fn in_parallel<T: Sync, R: Send>(cx: &TaskContext, items: &[T], work: impl Fn(&T) -> R + Sync) -> Result<Vec<R>> {
    let threads = thread::available_parallelism().map_or(1, usize::from).min(8).min(items.len());
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let run = || {
        let mut results = Vec::new();
        while let Some((index, item)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, items.get(i)?))) {
            cx.check()?;
            results.push((index, work(item)));
            cx.progress(done.fetch_add(1, Relaxed) + 1, items.len())?;
        }
        Ok::<_, AppError>(results)
    };
    let mut results = thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
        let mut results = run()?;
        for other in others {
            results.extend(other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))?);
        }
        Ok::<_, AppError>(results)
    })?;
    results.sort_unstable_by_key(|(index, _)| *index);
    Ok(results.into_iter().map(|(_, result)| result).collect())
}

/// The behaviors of Armored Core VI, as the host knows an editor.
pub struct BhvEditor;

impl Editor for BhvEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        match project_model::uses_bhv_behaviors(descriptor.project_type) {
            true => project_model::available(EDITOR, descriptor),
            false => Availability::Unsupported,
        }
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = unload(project) {
            tracing::error!("The behaviors weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<BhvBank>() else { return Vec::new() };
        let documents = project.documents();
        let unsaved = bank.files().filter(|file| documents.is_unsaved(file.id));
        unsaved
            .map(|file| UnsavedFile {
                editor: EDITOR.to_owned(),
                name: documents.key(file.id).map_or("", DocKey::name).to_owned(),
                doc: Some(file.id),
            })
            .collect()
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        save(cx, scope)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        // While the bank is away there is nothing unsaved to announce. `sb-edit` would do that for each of the thousands of
        // files, every time with the whole list
        let Some(bank) = project.parts.remove::<BhvBank>() else { return };
        let mark = || bank.files().for_each(|file| project.mark_unsaved(file.id));
        // Another editor can panic when it is asked for its files. The bank has to come back all the same
        let result = catch_unwind(AssertUnwindSafe(mark));
        project.parts.insert(bank);
        if let Err(panic) = result {
            resume_unwind(panic);
        }
        project.update_unsaved();
    }

    fn reveal(&self, project: &mut Project, _view: u32, objects: &[u32]) {
        BhvSelection::reveal(project, objects);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        BhvSelection::navigate(project, command)
    }
}
