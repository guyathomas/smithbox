//! Which files have an EDGE or GRASS file beside a model, for the filters `edge:` and `grass:` (`ModelSidecarIndex.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;

use parking_lot::Mutex;
use sb_containers::{BinderFileHeader, Bnd3Reader, Bnd4Reader};
use sb_contract::{Part, ProjectType, Result, TaskContext};
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::binder::{name_of, ModelBinder};
use super::reading::Source;
use super::{ModelBank, ModelContainer, ModelList};

const WORKERS: usize = 4;

/// A file beside a model that lists can be filtered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SidecarKind {
    Edge,
    Grass,
}

/// What was found for each list, from the first time it was asked for until the editor is unloaded.
#[derive(Debug, Default)]
pub struct SidecarIndex(HashMap<ModelList, Arc<ListIndex>>);

impl Part for SidecarIndex {}

/// It fills while the files are read.
#[derive(Debug, Default)]
pub struct ListIndex {
    found: Mutex<HashSet<(u32, SidecarKind)>>,
    total: usize,
    done: AtomicUsize,
    finished: AtomicBool,
}

impl ListIndex {
    pub fn total(&self) -> usize {
        self.total
    }

    /// How many files were read.
    pub fn done(&self) -> usize {
        self.done.load(Relaxed)
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Relaxed)
    }

    /// Grows with every file that has one, so that a list knows to filter again.
    pub fn version(&self) -> usize {
        self.found.lock().len() + usize::from(self.is_finished())
    }

    fn add(&self, container: u32, kind: SidecarKind) {
        self.found.lock().insert((container, kind));
    }
}

impl SidecarIndex {
    /// `None` before [`index_sidecars`] began for the list.
    pub fn list(&self, list: ModelList) -> Option<&Arc<ListIndex>> {
        self.0.get(&list)
    }

    /// A file that was made here is in the binder now.
    pub(super) fn add(&self, container: u32, kind: SidecarKind) {
        self.0.values().for_each(|index| index.add(container, kind));
    }

    /// Whether a file has one beside a model: what its open models have now, or else what was found in it.
    pub fn has(&self, bank: &ModelBank, list: ModelList, container: u32, kind: SidecarKind) -> bool {
        let mut open = bank.docs().filter(|doc| doc.container == container).peekable();
        if open.peek().is_some() {
            return open.any(|doc| match kind {
                SidecarKind::Edge => doc.edge().is_some(),
                SidecarKind::Grass => doc.grass().is_some(),
            });
        }
        self.list(list).is_some_and(|index| index.found.lock().contains(&(container, kind)))
    }
}

/// Looks into all files of a list, unless that was done or is being done. Only the headers of binders are read, but they are
/// often compressed with the rest.
pub fn index_sidecars(cx: &TaskContext, list: ModelList) -> Result<()> {
    let begun = cx.edit(|project| {
        let source = Source::of(project)?;
        let files: Vec<_> = project.parts.get::<ModelBank>()?.list(list).cloned().collect();
        let lists = &mut project.parts.get_or_default::<SidecarIndex>().0;
        if lists.contains_key(&list) {
            return Ok(None);
        }
        let index = Arc::new(ListIndex { total: files.len(), ..ListIndex::default() });
        lists.insert(list, index.clone());
        Ok(Some((source, files, index)))
    })?;
    let Some((source, files, index)) = begun else { return Ok(()) };

    let maps = Mutex::default();
    let next = AtomicUsize::new(0);
    let is_over = AtomicBool::new(false);
    let work = || {
        while let Some(file) = files.get(next.fetch_add(1, Relaxed)).filter(|_| !is_over.load(Relaxed)) {
            if let Err(error) = look_into(&source, file, list, &maps, &index) {
                let message = (source.text)("MODEL_SourceList_Sidecar_Index_Failed", &[file.path.as_str()]);
                tracing::error!("{message}: {error}");
            }
            let done = index.done.fetch_add(1, Relaxed) + 1;
            if cx.progress(done, files.len()).is_err() {
                is_over.store(true, Relaxed);
            }
        }
    };
    thread::scope(|scope| (0..WORKERS).for_each(|_| drop(scope.spawn(work))));
    if is_over.into_inner() {
        // The next time begins again
        let _ = cx.uncancellable().edit(|project| {
            let lists = &mut project.parts.get_or_default::<SidecarIndex>().0;
            if lists.get(&list).is_some_and(|known| Arc::ptr_eq(known, &index)) {
                lists.remove(&list);
            }
            Ok(())
        });
        return cx.check();
    }
    index.finished.store(true, Relaxed);
    Ok(())
}

/// The names in the EDGE binder of each map, in lower case.
type MapEdges = Mutex<HashMap<String, Arc<HashSet<String>>>>;

fn look_into(
    source: &Source,
    file: &ModelContainer,
    list: ModelList,
    maps: &MapEdges,
    index: &ListIndex,
) -> Result<()> {
    if list == ModelList::MapPieces && source.game() == ProjectType::SDT {
        let folder = file.path.parent();
        let map = folder.file_name();
        let known = maps.lock().get(map).cloned();
        let names = known.unwrap_or_else(|| {
            let names = map_edges(source, map).unwrap_or_else(|error| {
                tracing::error!("{error}");
                HashSet::new()
            });
            maps.lock().entry(map.to_owned()).or_insert(Arc::new(names)).clone()
        });
        if names.contains(&file.name.to_lowercase()) {
            index.add(file.id, SidecarKind::Edge);
        }
    }
    // Others are a model and nothing else
    if !file.path.key().contains("bnd") {
        return Ok(());
    }
    let Some(data) = source.model.files.fs().try_read(&file.path)? else { return Ok(()) };
    for name in names_in(source, &data)? {
        let name = name.to_lowercase();
        for (extension, kind) in [(".edge", SidecarKind::Edge), (".grass", SidecarKind::Grass)] {
            if name.ends_with(extension) || name.contains(&format!("{extension}.")) {
                index.add(file.id, kind);
            }
        }
    }
    Ok(())
}

/// None when it is no binder.
fn names_in(source: &Source, data: &[u8]) -> Result<Vec<String>> {
    let reading = source.reading()?;
    let data = reading.plain(data)?.into_owned();
    let names = |files: &[BinderFileHeader]| files.iter().filter_map(|file| file.name.clone()).collect();
    if data.starts_with(b"BND4") {
        return Ok(Bnd4Reader::new(data, &reading.options()).map(|binder| names(&binder.files)).unwrap_or_default());
    }
    Ok(Bnd3Reader::new(data, &reading.options()).map(|binder| names(&binder.files)).unwrap_or_default())
}

/// The names in the EDGE binder of a map: `m11_00_00_00_000200` of `m11_00_00_00_000200.edge.dcx`.
fn map_edges(source: &Source, map: &str) -> Result<HashSet<String>> {
    let path = |extension| VfsPath::new(&format!("/map/{map}/{map}.{extension}"));
    let (header, data) = (path("edgebhd")?, path("edgebdt")?);
    let binder = ModelBinder::read_pair(source.model.files.fs(), &header, &data, &source.reading()?)
        .map_err(|error| source.failed("MODEL_SourceList_Sidecar_Index_Failed", header.as_str(), error))?;
    let files = binder.iter().flat_map(|binder| binder.files());
    let stem = |name: &str| name.rsplit('\\').next()?.split('.').next().map(str::to_lowercase);
    Ok(files.filter_map(|file| stem(name_of(file))).collect())
}
