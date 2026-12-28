//! Snapshot open scripts with their unsaved edits. Read unopened ones, incoming mods and game
//! copies outside the project lock. A folder/project contributes only its own files.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::{read_file_with, ReadOptions};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_core::merge::editor::{Analyse, EditorAnalysis, Extra, Policy};
use sb_core::merge::source::{parts, Source};
use sb_core::merge::{mod_folder, other_project, MergeFrom};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_scripts::emevd::{Emevd, EmevdCatalog};
use sb_settings::{Localization, Settings};

use super::{engine, links, Events, Target};
use crate::emevd_core::{loading, text_of, Content, EmevdData};
use crate::ui::EmevdViews;

struct Targets {
    game: ProjectType,
    catalog: Arc<EmevdCatalog>,
    files: ProjectFiles,
    inputs: HashMap<u32, loading::Input>,
    names: HashMap<String, u32>,
    options: ReadOptions,
    merge_lines: bool,
}

pub(super) fn snapshot(content: &Content) -> Emevd {
    let mut file = content.head().clone();
    file.events = content.events().iter().map(|doc| doc.event().clone()).collect();
    file
}

impl Targets {
    fn of(cx: &TaskContext, view: u32) -> Result<Self> {
        cx.read(|project| {
            EmevdViews::of(project, view)?;
            let model = project.parts.get::<ProjectModel>()?;
            let game = model.descriptor.project_type;
            let settings = project.shared.get::<Settings>();
            let data = EmevdData::of(project)?;
            Ok(Self {
                game,
                catalog: data.catalog.clone(),
                files: model.files.clone(),
                inputs: data.files().iter().map(|f| (f.id, loading::Input::of(f))).collect(),
                names: data.files().iter().map(|f| (to_lower_invariant(&f.name), f.id)).collect(),
                options: read_options(containers_game(game)?, &settings),
                merge_lines: settings.emevd_editor.EmevdEditor_Merge_Lines,
            })
        })
    }

    fn parse(&self, bytes: &[u8]) -> Result<Emevd> {
        Ok(read_file_with::<Emevd>(bytes, &self.options)?.0)
    }

    fn mine(&self, cx: &TaskContext, id: u32) -> Result<Emevd> {
        match cx.read(|p| Ok(EmevdData::of(p)?.file(id)?.content().map(snapshot)))? {
            Some(live) => Ok(live),
            None => self.parse(&self.inputs[&id].stored(&self.files)?),
        }
    }

    fn vanilla(&self, id: u32) -> Result<Option<Emevd>> {
        self.inputs[&id].vanilla(&self.files)?.map(|bytes| self.parse(&bytes)).transpose()
    }

    fn regulated(&self) -> bool {
        matches!(self.game, ProjectType::DS2 | ProjectType::DS2S)
    }
}

enum Incoming {
    Folder(Source),
    Regulation(String, IndexMap<VfsPath, Arc<[u8]>>),
}

impl Incoming {
    fn read(cx: &TaskContext, targets: &Targets, from: &MergeFrom) -> Result<Self> {
        if !targets.regulated() || matches!(from, MergeFrom::File { .. }) {
            let source =
                Source::read(cx, from, &["event"], |path| parts(path.file_name()).1.eq_ignore_ascii_case("emevd"))?;
            return Ok(Self::Folder(source));
        }
        let text = text_of(cx.shared().get::<Localization>());
        let (name, files) = match from {
            MergeFrom::Project { guid } => {
                let model = other_project(cx, guid)?;
                (model.descriptor.project_name.clone(), model.files)
            }
            MergeFrom::Folder { path } => {
                let path = Path::new(path.trim().trim_matches('"'));
                let reg = VfsPath::new(loading::REGULATION)?;
                let (root, files) =
                    mod_folder(path, &text, |files| files.project().exists(&reg))?.ok_or_else(|| {
                        AppError::not_found(text("EMEVD_Merge_Problem_No_Regulation", &[&path.display().to_string()]))
                    })?;
                (root.display().to_string(), files)
            }
            MergeFrom::File { .. } => unreachable!(),
        };
        let files = loading::read_regulation(files.project(), targets.game, &targets.options, &text)?;
        let entries =
            files.into_iter().map(|(name, bytes)| Ok((VfsPath::new(&name)?, bytes))).collect::<Result<_>>()?;
        Ok(Self::Regulation(name, entries))
    }

    fn entries(&self) -> (&str, Vec<&VfsPath>) {
        match self {
            Self::Folder(source) => {
                let mut entries = IndexMap::new();
                for path in &source.paths {
                    let key = to_lower_invariant(parts(path.file_name()).0);
                    if path.has_extension(".dcx") || !entries.contains_key(&key) {
                        entries.insert(key, path);
                    }
                }
                (&source.name, entries.into_values().collect())
            }
            Self::Regulation(name, entries) => (name, entries.keys().collect()),
        }
    }

    fn bytes(&self, path: &VfsPath) -> Result<Arc<[u8]>> {
        match self {
            Self::Folder(source) => source.bytes(path),
            Self::Regulation(_, entries) => Ok(entries[path].clone()),
        }
    }
}

struct Pending {
    name: String,
    id: u32,
    compared: engine::Compared,
}

struct AnalyseFiles<'a> {
    cx: &'a TaskContext,
    targets: Targets,
    output: EditorAnalysis<Events>,
    context: links::Context,
    pending: Vec<Pending>,
    policy: Policy,
}

impl AnalyseFiles<'_> {
    fn compare(&mut self, path: &VfsPath, bytes: Arc<[u8]>) -> Result<()> {
        let other = self.targets.parse(&bytes)?;
        let name = parts(path.file_name()).0;
        let Some(&id) = self.targets.names.get(&to_lower_invariant(name)) else {
            if self.targets.regulated() {
                let words = self.cx.shared().get::<Localization>();
                self.output.notice(words.format("EMEVD_Merge_Problem_Cannot_Add_Regulation", &[&name]), path.as_str());
            } else {
                let path = VfsPath::new("event")?.join(path.file_name())?;
                self.output.extras.push(Extra { path, bytes });
            }
            return Ok(());
        };
        let mine = self.targets.mine(self.cx, id)?;
        let base = self.targets.vanilla(id).unwrap_or_else(|error| {
            let words = self.cx.shared().get::<Localization>();
            self.output.notice(
                words.format("EMEVD_Merge_Problem_Vanilla_Unreadable", &[&name, &error.message]),
                path.as_str(),
            );
            None
        });
        let compared = engine::compare(
            base.as_ref(),
            &mine,
            &other,
            &self.targets.catalog,
            self.policy,
            self.targets.merge_lines,
        )?;
        self.context.mine.insert(id, event_ids(&mine));
        self.context.theirs.insert(id, event_ids(&other));
        for warning in &compared.warnings {
            self.output.notice(format!("{name}: {warning}"), path.as_str());
        }
        if !compared.items.is_empty() {
            self.pending.push(Pending { name: name.to_owned(), id, compared });
        }
        Ok(())
    }

    fn finish(mut self) -> Result<EditorAnalysis<Events>> {
        // A shared file can be reached from every map. Only this case ever needs the full set
        // of local IDs. Files consulted for collision checking stay closed.
        let mut scope = HashSet::new();
        for file in &self.pending {
            if file.compared.items.iter().any(|(_, _, row)| row.new_id.is_some()) {
                scope.extend(self.context.scope(file.id));
            }
        }
        for id in scope {
            self.cx.check()?;
            if !self.context.mine.contains_key(&id) {
                match self.targets.mine(self.cx, id) {
                    Ok(file) => {
                        self.context.mine.insert(id, event_ids(&file));
                    }
                    Err(error) => self.output.problem("Could not check event IDs", error),
                }
            }
        }
        let context = Arc::new(self.context);
        let mut suggestions = vec![];
        for mut file in self.pending {
            let target = Target { id: file.id, order: file.compared.order.into(), context: context.clone() };
            for (_, _, row) in &mut file.compared.items {
                if row.new_id.is_some() {
                    if let Some(id) = row.change.dependency().and_then(|id| target.suggest(id, &suggestions)) {
                        suggestions.push((file.id, id));
                        row.detail.push_str(&format!(" · New ID: {id}"));
                    }
                }
            }
            self.output.add(file.name, target, file.compared.items);
        }
        Ok(self.output)
    }
}

fn event_ids(file: &Emevd) -> HashSet<i64> {
    file.events.iter().map(|e| e.id).collect()
}

pub(super) fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Events>> {
    let targets = Targets::of(cx, args.view)?;
    let incoming = Incoming::read(cx, &targets, &args.from)?;
    let (name, paths) = incoming.entries();
    let present: HashSet<_> =
        targets.inputs.iter().filter_map(|(&id, input)| input.exists(&targets.files).then_some(id)).collect();
    let shared = EmevdData::shared_files(targets.game)
        .iter()
        .filter_map(|name| targets.names.get(&to_lower_invariant(name)).copied())
        .filter(|id| present.contains(id))
        .collect();
    let context = links::Context::new(shared, present.into_iter().collect());
    let mut work = AnalyseFiles {
        cx,
        targets,
        output: EditorAnalysis::<Events>::new(name),
        pending: vec![],
        context,
        policy: Policy::of(args, true),
    };
    if paths.is_empty() {
        let words = cx.shared().get::<Localization>();
        work.output.notice(words.format("EMEVD_Merge_Problem_No_Files", &[&name]), "");
    }
    for (i, path) in paths.iter().enumerate() {
        cx.progress(i, paths.len())?;
        if let Err(error) = incoming.bytes(path).and_then(|bytes| work.compare(path, bytes)) {
            work.output.problem(path.as_str(), error);
        }
    }
    work.finish()
}
