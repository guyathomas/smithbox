//! Goes through models (`ModelQueryRunner.cs`). It holds the project only to see what is open.

use std::collections::HashSet;
use std::sync::Arc;
use std::thread;

use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, ErrorCode, Project, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;

use super::found::{candidates, Found, Kind, Match, Model};
use super::query::{Filter, Scope};
use super::refused;
use crate::model_core::{model_names, read_flvers, ModelBank, ModelContainer, ModelDoc, ModelList, ModelViews, Source};
use crate::ui_lists::alias_type;

/// The lists that are searched, in this order. Collisions have no FLVER.
const LISTS: [ModelList; 4] = [ModelList::Characters, ModelList::Assets, ModelList::Parts, ModelList::MapPieces];

/// A file to go through.
pub(super) struct Target {
    container: ModelContainer,
    alias: String,
    /// Its models that are open, which are searched as they are in the editor.
    open: Vec<OpenModel>,
    /// Whether only the open ones are asked for.
    only_open: bool,
}

/// The state of a model when the search began.
struct OpenModel {
    name: String,
    flver: Arc<Flver2>,
    /// By [`Kind`].
    ids: [Vec<u32>; 5],
}

impl OpenModel {
    fn new(doc: &ModelDoc) -> Self {
        let ids = |kind: Kind| kind.object_kind().map_or_else(|| vec![doc.id.0], |kind| doc.objects(kind).to_vec());
        Self { name: doc.name.clone(), flver: doc.flver().clone(), ids: Kind::ALL.map(ids) }
    }
}

/// What a scope covers. Anything but all models needs a model that is shown.
pub(super) fn targets(project: &Project, view: u32, scope: Scope, list: Option<ModelList>) -> Result<Vec<Target>> {
    let bank = project.parts.get::<ModelBank>()?;
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let alias = |list: ModelList, name: &str| {
        alias_type(list).and_then(|of| aliases.name(of, name)).unwrap_or_default().to_owned()
    };
    if scope < Scope::AllModels {
        let shown = project.parts.get::<ModelViews>()?.get(view)?.model().and_then(|model| bank.doc(model));
        let shown = shown.ok_or_else(|| refused(project, "MODEL_MassEditTool_No_Model"))?;
        let container = bank.container(shown.container)?.clone();
        let list = LISTS.into_iter().find(|list| bank.list(*list).any(|file| file.id == container.id));
        let alias = list.map(|list| alias(list, &container.name)).unwrap_or_default();
        let only_open = scope < Scope::CurrentFile;
        let is_asked = |doc: &&ModelDoc| if only_open { doc.id == shown.id } else { doc.container == container.id };
        let open = bank.docs().filter(is_asked).map(OpenModel::new).collect();
        return Ok(vec![Target { container, alias, open, only_open }]);
    }
    let mut targets = Vec::new();
    let mut seen = HashSet::new();
    for list in LISTS.into_iter().filter(|other| list.is_none_or(|only| only == *other)) {
        let mut files: Vec<_> = bank.list(list).filter(|file| seen.insert(file.id)).collect();
        files.sort_by_cached_key(|file| file.name.to_uppercase());
        targets.extend(files.into_iter().map(|file| {
            let open = bank.docs().filter(|doc| doc.container == file.id).map(OpenModel::new).collect();
            Target { container: file.clone(), alias: alias(list, &file.name), open, only_open: false }
        }));
    }
    Ok(targets)
}

/// `most` is the number of matches to stop at. What was found until an error or a cancellation is in `found`. A model that can't
/// be read is left out, with a line in the log.
pub(super) fn run(
    cx: &TaskContext,
    filter: &Filter,
    targets: &[Target],
    most: Option<usize>,
    keeps_objects: bool,
    found: &mut Found,
) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let source = cx.read(Source::of)?;
    let finder = Finder { cx, filter, words: &words, source: &source, keeps_objects };
    let threads = thread::available_parallelism().map_or(1, usize::from).min(8);
    let mut done = 0;
    for batch in targets.chunks(threads) {
        cx.progress(done, targets.len())?;
        cx.message(&batch[0].container.name);
        let results: Vec<_> = thread::scope(|scope| {
            let started: Vec<_> = batch.iter().map(|target| scope.spawn(|| finder.look_in(target))).collect();
            started
                .into_iter()
                .map(|thread| thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
                .collect()
        });
        for result in results {
            for (model, matches) in result? {
                add(found, most, model, matches);
            }
        }
        if found.is_cut {
            break;
        }
        done += batch.len();
    }
    cx.check()
}

fn add(found: &mut Found, most: Option<usize>, model: Model, mut matches: Vec<Match>) {
    if let Some(room) = most.map(|most| most - found.matches.len()) {
        found.is_cut |= matches.len() > room;
        matches.truncate(room);
    }
    if matches.is_empty() {
        return;
    }
    let index = found.models.len() as u32;
    found.models.push(model);
    found.matches.extend(matches.into_iter().map(|found| Match { model: index, ..found }));
}

struct Finder<'a> {
    cx: &'a TaskContext,
    filter: &'a Filter,
    words: &'a Localization,
    source: &'a Source,
    /// For Mass Edit.
    keeps_objects: bool,
}

/// A model with what was found in it.
type FoundIn = (Model, Vec<Match>);

impl Finder<'_> {
    /// Fails only when it is cancelled.
    fn look_in(&self, target: &Target) -> Result<Vec<FoundIn>> {
        self.cx.check()?;
        let Target { container, alias, open, only_open } = target;
        let is_asked = |name: &str| self.filter.model.matches(&[name, &container.name, alias]);
        let model = |name: &str| Model {
            container: container.id,
            file: container.name.clone(),
            alias: alias.clone(),
            name: name.to_owned(),
        };
        let mut found = Vec::new();
        for open in open.iter().filter(|open| is_asked(&open.name)) {
            let matches =
                if self.filter.finds_models { vec![Match::of_model()] } else { self.objects(&open.flver, Some(open)) };
            found.push((model(&open.name), matches));
        }
        if *only_open {
            return Ok(found);
        }
        let is_wanted = |name: &str| is_asked(name) && !open.iter().any(|open| open.name.eq_ignore_ascii_case(name));
        let read = if self.filter.finds_models {
            model_names(self.source, container).map(|names| {
                let names = names.iter().filter(|name| is_wanted(name));
                found.extend(names.map(|name| (model(name), vec![Match::of_model()])));
            })
        } else {
            read_flvers(self.source, container, is_wanted, |name, flver| {
                self.cx.check()?;
                match flver {
                    Ok(flver) => found.push((model(name), self.objects(&flver, None))),
                    Err(error) => self.log(container, name, &error),
                }
                Ok(())
            })
        };
        match read {
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => self.log(container, &container.name, &error),
            Ok(()) => {}
        }
        Ok(found)
    }

    fn log(&self, container: &ModelContainer, name: &str, error: &AppError) {
        tracing::error!("{} {error}", self.words.format("MODEL_SearchTool_Model_Failed", &[&container.name, &name]));
    }

    fn objects(&self, flver: &Flver2, open: Option<&OpenModel>) -> Vec<Match> {
        let mut found = Vec::new();
        for (kind, index, object) in candidates(flver) {
            let id = open.and_then(|open| open.ids[kind as usize].get(index).copied());
            let is_asked = self.filter.only.as_ref().is_none_or(|only| id.is_some_and(|id| only.contains(&id)));
            let (shown, name) = (kind.shown(self.words), object.name(index));
            if !is_asked || !self.filter.matches_object(kind, shown, &name) {
                continue;
            }
            let Some(by) = self.filter.matching_fields(|| object.fields()) else { continue };
            found.push(Match {
                model: 0,
                kind: Some(kind),
                index,
                id,
                object: if name.is_empty() { shown.to_owned() } else { format!("{shown} {name}") },
                by: by.join(", "),
                copy: self.keeps_objects.then(|| object.copy()),
            });
        }
        found
    }
}

impl Match {
    fn of_model() -> Self {
        Self { model: 0, kind: None, index: 0, id: None, object: String::new(), by: String::new(), copy: None }
    }
}
