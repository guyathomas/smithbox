//! Find in Binders: which binders under a folder have an entry or a texture with a name (`FileBinderSearchTool.cs`).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, Part, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::container::{file_name, is_tpf, may_be_container, name_of, Container, Kind, Reader, KEY_SEPARATOR};
use crate::tree::FileTree;
use crate::views::FileViews;

const MOST_RESULTS: usize = 2000;
/// Binders inside of others are searched down to here.
const DEEPEST: usize = 3;
const THREADS: usize = 4;

/// The last search of each view.
#[derive(Debug, Default)]
pub struct Searches(BTreeMap<u32, Arc<Search>>);

impl Part for Searches {}

#[derive(Debug, Default)]
struct Search {
    folder: String,
    /// The results of a container are together, with the number of the container. They are sorted when they are asked for.
    found: Mutex<Vec<(usize, Found)>>,
    done: AtomicUsize,
    count: usize,
}

/// An entry with the name, or a texture. One in a loose TPF has no key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FoundInBinder")]
pub struct Found {
    pub path: String,
    /// Of the entry, or of the TPF that the texture is in.
    pub key: Option<String>,
    pub texture: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "BinderSearch")]
pub struct Request {
    pub view: u32,
    pub text: String,
    pub exact: bool,
    pub textures: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "BinderSearchState")]
pub struct State {
    pub folder: String,
    pub results: Vec<Found>,
    /// Not everything was found: there is more than is kept.
    pub is_full: bool,
    pub done: usize,
    pub count: usize,
}

struct Wanted {
    filter: Filter,
    textures: bool,
}

/// Searches the folder that the view has selected. What was found stays when the user stops it.
fn run(cx: &TaskContext, request: &Request) -> Result<()> {
    let (reader, folder, paths) = cx.read(|project| {
        let reader = Reader::new(project)?;
        if request.text.trim().is_empty() {
            return Err(AppError::refused(reader.words.get("FILE_BinderSearch_No_Query")));
        }
        let tree = project.parts.get::<FileTree>()?;
        let folder = project.parts.get::<FileViews>()?.get(request.view)?.folder.and_then(|id| tree.folder(id));
        let nothing = || AppError::refused(reader.words.get("FILE_BinderSearch_No_Folder_Selected"));
        let folder = folder.ok_or_else(nothing)?;
        let files = tree.files_in(folder.id).into_iter().map(|file| file.entry.path.clone());
        let paths: Vec<VfsPath> = files.filter(|path| may_be_container(path.as_str())).collect();
        Ok((reader, folder.path.clone(), paths))
    })?;
    cx.title(reader.words.get("FILE_Tools_Binder_Search_Header"));
    let search = Arc::new(Search { folder, count: paths.len(), ..Search::default() });
    cx.edit(|project| {
        project.parts.get_or_default::<Searches>().0.insert(request.view, search.clone());
        Ok(())
    })?;

    let wanted = Wanted { filter: Filter::parse(&request.text, request.exact), textures: request.textures };
    let (next, is_over) = (AtomicUsize::new(0), AtomicBool::new(false));
    let worker = || {
        while !is_over.load(Relaxed) {
            let number = next.fetch_add(1, Relaxed);
            let Some(path) = paths.get(number) else { break };
            // The panel says what is wrong with one that can't be read when it is selected
            let mut found = Vec::new();
            if let Ok(Some(container)) = reader.open(path) {
                look_in(cx, &reader, &container, None, 1, &wanted, &mut |key, texture| {
                    found.push(Found { path: path.as_str().to_owned(), key: key.map(str::to_owned), texture });
                });
            }
            {
                let mut all = search.found.lock();
                let room = MOST_RESULTS - all.len();
                all.extend(found.into_iter().take(room).map(|found| (number, found)));
                if all.len() == MOST_RESULTS {
                    is_over.store(true, Relaxed);
                }
            }
            let done = search.done.fetch_add(1, Relaxed) + 1;
            let words = &reader.words;
            cx.message(words.format("FILE_BinderSearch_Progress", &[&done, &paths.len()]));
            if cx.progress(done, paths.len()).is_err() {
                is_over.store(true, Relaxed);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..THREADS.min(paths.len()) {
            scope.spawn(worker);
        }
    });
    cx.check()
}

fn look_in(
    cx: &TaskContext,
    reader: &Reader,
    container: &Container,
    above: Option<&str>,
    depth: usize,
    wanted: &Wanted,
    add: &mut dyn FnMut(Option<&str>, Option<String>),
) {
    let has = |name: &str| wanted.filter.matches(&Candidate::new(name));
    let binder = match &container.kind {
        Kind::Tpf(tpf) => {
            let names = tpf.textures.iter().filter(|texture| wanted.textures && has(&texture.name));
            names.for_each(|texture| add(above, Some(texture.name.clone())));
            return;
        }
        Kind::Binder(binder) => binder,
    };
    for entry in binder.entries() {
        if cx.check().is_err() {
            return;
        }
        let name = to_lower_invariant(name_of(entry));
        let key = above.map_or_else(|| name.clone(), |above| format!("{above}{KEY_SEPARATOR}{name}"));
        if has(file_name(&name)) {
            add(Some(&key), None);
        }
        let is_tpf = is_tpf(&name);
        if is_tpf && wanted.textures || !is_tpf && depth < DEEPEST && may_be_container(&name) {
            // One that can't be read is only searched by its name
            if let Ok(Some(inner)) = reader.open_entry(binder, entry) {
                look_in(cx, reader, &inner, Some(&key), depth + 1, wanted, add);
            }
        }
    }
}

pub fn register(r: &mut Registry) {
    r.task("file/search", |cx, request: Request| run(&cx, &request));
    r.query("file/search/state", |project, args: crate::views::OfView| {
        let Some(search) = project.parts.get::<Searches>()?.0.get(&args.view) else { return Ok(None) };
        let mut found = search.found.lock().clone();
        // Those of one container keep their order
        found.sort_by_key(|(number, _)| *number);
        Ok(Some(State {
            folder: search.folder.clone(),
            is_full: found.len() == MOST_RESULTS,
            results: found.into_iter().map(|(_, found)| found).collect(),
            done: search.done.load(Relaxed),
            count: search.count,
        }))
    });
}
