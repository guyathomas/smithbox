use std::collections::{BTreeSet, HashSet};

use rayon::prelude::*;
use sb_contract::{Result, TaskContext};
use sb_project::project_model::{FileEntry, FileKind};
use sb_resources::animation_data::GameBinder;

use super::character::Source;
use super::{emit, AnimationBank};

/// The objects and assets that have clips. That can only be told from their containers, of which there are thousands and few have
/// any, so they are searched when the user wants to see them.
#[derive(Debug, Clone, Default)]
pub struct AssetsWithClips {
    /// In lower case.
    pub names: BTreeSet<String>,
    /// All were searched.
    pub is_done: bool,
}

/// How many containers are searched between two reports of the progress.
const CHUNK: usize = 64;

/// Searches all containers, unless that was done. What is found is in the bank at once, also when the task is cancelled.
pub fn scan_assets(cx: &TaskContext) -> Result<()> {
    let (source, is_done) =
        cx.read(|project| Ok((Source::of(project)?, project.parts.get::<AnimationBank>()?.assets().is_done)))?;
    if is_done {
        return Ok(());
    }
    // A project can have both the compressed and the plain copy of a file
    let mut names = HashSet::new();
    let entries = source.locator.list(FileKind::Assets).iter();
    let entries: Vec<_> = entries.filter(|entry| names.insert(entry.name.to_ascii_lowercase())).collect();

    // The other half of the cores is for the user
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().div_ceil(2));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    let pool = pool.map_err(|error| sb_contract::AppError::internal(error.to_string()))?;
    for (index, chunk) in entries.chunks(CHUNK).enumerate() {
        cx.progress(index * CHUNK, entries.len())?;
        let found: Vec<_> = pool.install(|| {
            let has_clips = |entry: &&&FileEntry| {
                has_clips(&source, entry).unwrap_or_else(|error| {
                    let message = source.format.words.format("ANIM_Assets_Scan_Failed", &[&entry.path.as_str()]);
                    tracing::error!(priority = "low", details = %error, "{message}");
                    false
                })
            };
            chunk.par_iter().filter(has_clips).map(|entry| entry.name.to_ascii_lowercase()).collect()
        });
        let is_last = (index + 1) * CHUNK >= entries.len();
        if !found.is_empty() || is_last {
            note(cx, found, is_last)?;
        }
    }
    if entries.is_empty() {
        note(cx, Vec::new(), true)?;
    }
    cx.progress(1, 1)
}

fn note(cx: &TaskContext, found: Vec<String>, is_done: bool) -> Result<()> {
    cx.edit(|project| {
        let assets = &mut project.parts.get_mut::<AnimationBank>()?.assets;
        assets.names.extend(found);
        assets.is_done |= is_done;
        emit(project, sb_contract::event::ViewChange::Filter);
        Ok(())
    })
}

fn has_clips(source: &Source, entry: &FileEntry) -> Result<bool> {
    let format = &source.format;
    let open = |data: &[u8]| -> Result<_> {
        let data = sb_containers::unwrap_dcx(data, &format.options)?.0.into_owned();
        Ok(GameBinder::open(format.game, data, &format.options)?)
    };
    let Some(data) = source.files.fs().try_read(&entry.path)? else { return Ok(false) };
    let container = open(&data)?;
    let Some(nested) = container.nested_anibnd(&entry.name) else { return Ok(false) };
    Ok(open(&container.read_file(nested)?)?.has_animations(format.game))
}
