//! Match by the complete relative container path, ignoring DCX. For a single picked file,
//! use its basename. Inside a binder the first entry of a given ESD name wins as in the editor.
use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::ReadOptions;
use sb_contract::{DocId, Result, TaskContext};
use sb_core::merge::editor::{Analyse, EditorAnalysis, Extra, Policy};
use sb_core::merge::source::{parts, Source};
use sb_fx::esd::binder::{entry_name, is_esd};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::Settings;

use crate::esd_core::bank::loading::{parse_model, AnyBinder};
use crate::esd_core::bank::{Contents, EsdBank};
use crate::esd_core::catalog::KindCatalog;
use crate::esd_core::{EsdModel, ScriptKind};
use crate::ui::EsdViews;

use super::{engine, Scripts, Target};

fn key(path: &VfsPath) -> &str {
    path.key().strip_suffix(".dcx").unwrap_or(path.key())
}

pub(super) fn container_name(path: &VfsPath) -> (String, bool) {
    let (name, ext) = parts(path.file_name());
    if ext.eq_ignore_ascii_case("esd") {
        (name.to_owned(), false)
    } else {
        (format!("{name}.{ext}"), true)
    }
}

enum Content {
    Stored(Arc<[u8]>),
    Open(Result<Arc<EsdModel>>),
}

struct Entry {
    name: String,
    content: Content,
}

impl Entry {
    fn same_bytes(&self, other: &Entry) -> bool {
        matches!((&self.content,&other.content),(Content::Stored(a),Content::Stored(b)) if a==b)
    }
    fn read(&self, options: &ReadOptions) -> Result<Arc<EsdModel>> {
        match &self.content {
            Content::Stored(data) => Ok(Arc::new(parse_model(data, options)?)),
            Content::Open(content) => content.clone(),
        }
    }
}

type Entries = IndexMap<String, Entry>;

fn entries(name: &str, binder: bool, bytes: Arc<[u8]>, options: &ReadOptions) -> Result<Entries> {
    let mut entries = Entries::new();
    if !binder {
        entries.insert(String::new(), Entry { name: name.into(), content: Content::Stored(bytes) });
    } else {
        let (mut container, _) = AnyBinder::read(&bytes, options)?;
        for entry in container.files_mut().drain(..).filter(is_esd) {
            let name = parts(entry_name(&entry)).0.to_owned();
            entries
                .entry(to_lower_invariant(&name))
                .or_insert_with(|| Entry { name, content: Content::Stored(entry.bytes.into()) });
        }
    }
    Ok(entries)
}

struct Stored {
    doc: DocId,
    path: VfsPath,
    name: String,
    binder: bool,
    catalog: Option<Arc<KindCatalog>>,
}

impl Stored {
    fn open(&self, cx: &TaskContext) -> Result<Option<Entries>> {
        cx.read(|p| {
            let bank = p.parts.get::<EsdBank>()?;
            let container = bank.container(self.doc)?;
            match &container.contents {
                Contents::NotRead => Ok(None),
                Contents::Failed(error) => Err(error.clone()),
                Contents::Read(_) => {
                    let mut entries = Entries::new();
                    for file in bank.files_of(container) {
                        let key = if self.binder { to_lower_invariant(&file.name) } else { String::new() };
                        entries.entry(key).or_insert_with(|| Entry {
                            name: file.name.clone(),
                            content: Content::Open(file.content.clone()),
                        });
                    }
                    Ok(Some(entries))
                }
            }
        })
    }
}

struct Targets {
    files: ProjectFiles,
    options: ReadOptions,
    lists: bool,
    paths: HashMap<String, Stored>,
    names: HashMap<String, String>,
}

impl Targets {
    fn of(cx: &TaskContext, view: u32) -> Result<Self> {
        cx.read(|project| {
            EsdViews::of(project, view)?;
            let bank = project.parts.get::<EsdBank>()?;
            let model = project.parts.get::<ProjectModel>()?;
            let settings = project.shared.get::<Settings>();
            let mut catalogs = HashMap::<ScriptKind, Option<Arc<KindCatalog>>>::new();
            let mut names = HashMap::new();
            let mut paths = HashMap::new();
            for c in bank.containers() {
                let catalog =
                    catalogs.entry(c.kind).or_insert_with(|| bank.catalog.as_ref()?.of(c.kind).cloned().map(Arc::new));
                names.entry(to_lower_invariant(&c.name)).or_insert_with(|| key(&c.path).to_owned());
                paths.entry(key(&c.path).to_owned()).or_insert_with(|| Stored {
                    doc: c.doc,
                    path: c.path.clone(),
                    name: c.name.clone(),
                    binder: c.is_binder,
                    catalog: catalog.clone(),
                });
            }
            Ok(Self {
                files: model.files.clone(),
                options: read_options(containers_game(model.descriptor.project_type)?, &settings),
                lists: settings.esd_editor.EsdEditor_Merge_Lists,
                paths,
                names,
            })
        })
    }
}

struct Work<'a> {
    cx: &'a TaskContext,
    targets: Targets,
    output: EditorAnalysis<Scripts>,
    policy: Policy,
}

impl Work<'_> {
    fn container(&mut self, input: &Source, path: &VfsPath) -> Result<()> {
        let (name, binder) = container_name(path);
        let key = if input.relative() {
            Some(key(path))
        } else {
            self.targets.names.get(&to_lower_invariant(&name)).map(String::as_str)
        };
        let data = input.bytes(path)?;
        let Some(target) = key.and_then(|key| self.targets.paths.get(key)) else {
            // Validate that the candidate really is the indicated type before offering Add Files.
            let parsed = entries(&name, binder, data.clone(), &self.targets.options)?;
            if !binder {
                parsed[""].read(&self.targets.options)?;
            }
            self.output.extras.push(Extra { path: path.clone(), bytes: data });
            return Ok(());
        };
        let options = &self.targets.options;
        let mut theirs = entries(&name, binder, data, options)?;
        let mut mine = match target.open(self.cx)? {
            Some(entries) => entries,
            None => entries(&target.name, binder, self.targets.files.fs().read(&target.path)?, options)?,
        };
        let mut vanilla = match self.targets.files.vanilla().try_read(&target.path)? {
            Some(data) => entries(&target.name, binder, data, options).unwrap_or_else(|error| {
                self.output.problem(&format!("{} · vanilla", target.name), error);
                Entries::new()
            }),
            None => Entries::new(),
        };
        let removed: Vec<_> =
            vanilla.keys().filter(|key| mine.contains_key(*key) && !theirs.contains_key(*key)).cloned().collect();
        let keys: Vec<_> = theirs.keys().cloned().chain(removed).collect();
        for key in keys {
            self.cx.check()?;
            let (base, mine, other) = (vanilla.swap_remove(&key), mine.swap_remove(&key), theirs.swap_remove(&key));
            let name = mine.as_ref().or(other.as_ref()).map_or(&target.name, |file| &file.name);
            let label = if target.binder { format!("{} → {name}", target.name) } else { target.name.clone() };
            if other
                .as_ref()
                .is_some_and(|other| [mine.as_ref(), base.as_ref()].into_iter().flatten().any(|e| other.same_bytes(e)))
            {
                continue;
            }
            let base = base.map(|entry| entry.read(options)).transpose().unwrap_or_else(|error| {
                self.output.problem(&format!("{label} · vanilla"), error);
                None
            });
            let compare = || {
                engine::compare(
                    name.clone(),
                    base,
                    mine.as_ref().map(|entry| entry.read(options)).transpose()?,
                    other.as_ref().map(|entry| entry.read(options)).transpose()?,
                    target.catalog.clone(),
                    self.policy,
                    self.targets.lists,
                )
            };
            match compare() {
                Ok(compared) => {
                    for warning in compared.warnings {
                        self.output.notice(format!("{label}: {warning}"), path.as_str());
                    }
                    let target = Target { doc: target.doc, binder: target.binder, script: compared.script };
                    self.output.add(label, target, compared.items);
                }
                Err(error) => self.output.problem(&label, error),
            }
        }
        Ok(())
    }
}

pub(super) fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Scripts>> {
    let targets = Targets::of(cx, args.view)?;
    let input = Source::read(cx, &args.from, &["script", "chr", "menu", "ezstate"], |path| {
        matches!(
            parts(path.file_name()).1.to_ascii_lowercase().as_str(),
            "esd" | "talkesdbnd" | "chresdbnd" | "menuesdbnd"
        )
    })?;
    let mut files = IndexMap::new();
    for path in &input.paths {
        if path.has_extension(".dcx") || !files.contains_key(key(path)) {
            files.insert(key(path), path);
        }
    }
    let mut work = Work {
        cx,
        targets,
        output: EditorAnalysis::<Scripts>::new(input.name.clone()),
        policy: Policy::of(args, true),
    };
    for (i, path) in files.values().enumerate() {
        cx.progress(i, files.len())?;
        if let Err(error) = work.container(&input, path) {
            work.output.problem(path.as_str(), error);
        }
    }
    Ok(work.output)
}

/// Entries of a game binder in its original order. Preserve the name of
/// an unreadable entry so that compare can distinguish it from a removal.
pub type GameScripts = IndexMap<String, Result<Arc<EsdModel>>>;

pub fn game_scripts(cx: &TaskContext, doc: DocId) -> Result<Option<GameScripts>> {
    let (files, options, path, name, binder) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let c = project.parts.get::<EsdBank>()?.container(doc)?;
        let options = read_options(containers_game(model.descriptor.project_type)?, &project.shared.get::<Settings>());
        Ok((model.files.clone(), options, c.path.clone(), c.name.clone(), c.is_binder))
    })?;
    let Some(bytes) = files.vanilla().try_read(&path)? else { return Ok(None) };
    let entries = entries(&name, binder, bytes, &options)?;
    let mut scripts = GameScripts::new();
    for e in entries.into_values() {
        cx.check()?;
        let result = e.read(&options);
        scripts.insert(e.name, result);
    }
    Ok(Some(scripts))
}
