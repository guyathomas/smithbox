//! Match sources by relative path (ignoring the compression suffix). A picked binder is matched
//! by its unique file name, and a picked .tae only against the selected, open source.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_core::merge::editor::{Analyse, Analysis, Difference, EditorAnalysis, Extra, Policy, Row};
use sb_core::merge::source::{parts, Source};
use sb_core::merge::MergeFrom;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{FileSystem, ProjectFiles, VfsPath};

use super::{clips, engine, Change, Merger, Snapshot};
use crate::tae_data::{
    character_binders, read_time_acts, PendingAnimationFile, Reading, SourceRules, TimeActBanks, TimeActEntry,
    TimeActFile,
};
use crate::tae_edit::TimeActViews;

struct Target {
    uid: u32,
    name: String,
    path: VfsPath,
    rules: SourceRules,
    entries: Option<Vec<TimeActEntry>>,
    pending: BTreeMap<i64, Arc<PendingAnimationFile>>,
}

struct Targets {
    files: ProjectFiles,
    reading: Reading,
    game: ProjectType,
    selected: Option<u32>,
    sources: Vec<Target>,
}

impl Targets {
    fn read(cx: &TaskContext, view: u32) -> Result<Self> {
        cx.read(|project| {
            let model = project.parts.get::<ProjectModel>()?;
            let banks = project.parts.get::<TimeActBanks>()?;
            let views = project.parts.get::<TimeActViews>()?;
            let selected = views.get(view)?.source();
            let sources = banks
                .all_sources()
                .map(|source| Target {
                    uid: source.uid,
                    name: source.name.clone(),
                    path: source.path.clone(),
                    rules: source.rules,
                    entries: source.open().map(|_| source.entries().to_vec()),
                    pending: source.pending().clone(),
                })
                .collect();
            Ok(Self {
                files: model.files.clone(),
                reading: Reading::of(project)?,
                game: model.descriptor.project_type,
                selected,
                sources,
            })
        })
    }
}

fn key(path: &VfsPath) -> &str {
    path.key().strip_suffix(".dcx").unwrap_or(path.key())
}

pub(super) fn character(path: &VfsPath) -> bool {
    path.parts().next().is_some_and(|dir| dir.eq_ignore_ascii_case("chr"))
        && key(path).ends_with(".anibnd")
        && !path.file_name().contains('_')
}

fn entries(files: Vec<TimeActFile>, side: &str, out: &mut EditorAnalysis<Merger>) -> BTreeMap<i32, TimeActFile> {
    let mut indexed = BTreeMap::new();
    for file in files {
        let item = indexed.entry(file.file_id);
        match item {
            std::collections::btree_map::Entry::Vacant(item) => {
                item.insert(file);
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                out.notice(format!("{}: Duplicate_TimeAct", file.name), side)
            }
        }
    }
    indexed
}

fn compare(
    reading: &Reading,
    files: [Option<&TimeActFile>; 3],
    policy: Policy,
    out: &mut EditorAnalysis<Merger>,
) -> Result<Vec<Difference<Change>>> {
    let [base, mine, other] = files;
    let file = mine.or(other).expect("union of the two sides");
    if other.is_some_and(|o| [base, mine].iter().flatten().any(|f| f.bytes == o.bytes)) {
        return Ok(vec![]);
    }
    let parse = |file: &TimeActFile| {
        reading.parse(file).ok_or_else(|| AppError::invalid(format!("{}: Read_Failed", file.name)))
    };
    let vanilla = base.map(parse).transpose().unwrap_or_else(|error| {
        out.problem("Vanilla", error);
        None
    });
    let mine = mine.map(parse).transpose()?;
    let other = other.map(parse).transpose()?;
    let snapshot = Arc::new(Snapshot { file: file.clone(), mine, other });
    let v = vanilla.as_ref().map(|entry| &entry.data);
    let m = snapshot.mine.as_ref().map(|entry| &entry.data);
    let o = snapshot.other.as_ref().map(|entry| &entry.data);
    match (m, o) {
        (Some(m), Some(o)) => {
            let review = engine::compare(&file.name, v, m, o, policy)?;
            for problem in review.problems {
                out.notice(problem, "")
            }
            Ok(review
                .rows
                .into_iter()
                .map(|(kind, choice, row)| {
                    let row =
                        Row::new(row.name, row.detail, row.values, Change::Item(snapshot.clone(), Some(row.change)));
                    (kind, choice, row)
                })
                .collect())
        }
        _ => {
            let Some((kind, choice)) = policy.classify(v, m, o, engine::same) else { return Ok(vec![]) };
            let values = [v, m, o].map(|file| file.map(|data| format!("{} animations", data.animations.len())));
            let detail = if o.is_none() && v.zip(m).is_some_and(|(v, m)| !engine::same(v, m)) {
                "Changed_By_Me"
            } else {
                engine::reason(kind, v.is_some(), m.is_some())
            };
            let row = Row::new(&file.name, detail, values, Change::Item(snapshot, None));
            Ok(vec![(kind, choice, row)])
        }
    }
}

struct Session<'a> {
    cx: &'a TaskContext,
    targets: &'a Targets,
    source: &'a dyn FileSystem,
    policy: Policy,
    clips: bool,
    out: EditorAnalysis<Merger>,
}

impl Session<'_> {
    fn extra(&mut self, path: &VfsPath) -> Result<()> {
        let rules = SourceRules::new(self.targets.game, path);
        if read_time_acts(self.source, path, rules, &self.targets.reading.format)?.is_empty() {
            return Err(AppError::invalid("No_Time_Acts"));
        }
        let name = parts(path.file_name()).0;
        for companion in character_binders(self.source, path, name)? {
            if !self.targets.files.fs().exists(&companion)
                && !self.out.extras.iter().any(|extra| extra.path == companion)
            {
                self.out.extras.push(Extra { bytes: self.source.read(&companion)?, path: companion });
            }
        }
        Ok(())
    }

    fn loose(&mut self, path: &VfsPath) -> Result<()> {
        let target = self
            .targets
            .sources
            .iter()
            .find(|s| Some(s.uid) == self.targets.selected)
            .ok_or_else(|| AppError::invalid("No_Selected_Source"))?;
        let entries = target.entries.as_deref().ok_or_else(|| AppError::invalid("Selected_Source_Not_Open"))?;
        let mut matching = entries.iter().filter(|e| e.file.name.eq_ignore_ascii_case(parts(path.file_name()).0));
        let entry = matching.next().ok_or_else(|| AppError::not_found("No_Matching_Time_Act"))?;
        if matching.next().is_some() {
            return Err(AppError::invalid("Ambiguous_Time_Act"));
        }
        let file = TimeActFile { bytes: self.source.read(path)?, ..entry.file.clone() };
        self.out.notice(format!("{} → {}", target.name, file.name), path.as_str());
        self.review(target, path, vec![file], Some(entry.file.file_id))
    }

    fn binder(&mut self, path: &VfsPath, relative: bool) -> Result<()> {
        let mut matching = self.targets.sources.iter().filter(|s| {
            if relative {
                key(&s.path) == key(path)
            } else {
                key(&s.path).rsplit('/').next() == key(path).rsplit('/').next()
            }
        });
        let Some(target) = matching.next() else {
            if relative && character(path) {
                return self.extra(path);
            }
            return Err(AppError::not_found("No_Matching_Source"));
        };
        if matching.next().is_some() {
            return Err(AppError::invalid("Ambiguous_Source"));
        }
        let other = read_time_acts(self.source, path, target.rules, &self.targets.reading.format)?;
        if other.is_empty() {
            return Err(AppError::invalid("No_Time_Acts"));
        }
        self.review(target, path, other, None)
    }

    fn review(&mut self, target: &Target, path: &VfsPath, other: Vec<TimeActFile>, only: Option<i32>) -> Result<()> {
        let reading = &self.targets.reading;
        let files = &self.targets.files;
        let read = |fs: &dyn FileSystem| read_time_acts(fs, &target.path, target.rules, &reading.format);
        let mine = match &target.entries {
            Some(entries) => entries
                .iter()
                .filter(|e| only.is_none_or(|id| id == e.file.file_id))
                .map(|entry| Ok(TimeActFile { bytes: entry.bytes()?, ..entry.file.clone() }))
                .collect::<Result<_>>()?,
            None => read(files.fs())?,
        };
        let base = read(files.vanilla()).unwrap_or_else(|error| {
            self.out.problem(&target.name, error);
            vec![]
        });
        let v = entries(base, "vanilla", &mut self.out);
        let m = entries(mine, "mine", &mut self.out);
        let o = entries(other, "theirs", &mut self.out);
        let ids: BTreeSet<_> = m.keys().chain(o.keys()).copied().collect();
        let mut items = vec![];
        for id in ids {
            self.cx.check()?;
            if only.is_some_and(|only| only != id) {
                continue;
            }
            match compare(reading, [v.get(&id), m.get(&id), o.get(&id)], self.policy, &mut self.out) {
                Ok(mut rows) => items.append(&mut rows),
                Err(error) => self.out.problem(&target.name, error),
            }
        }
        if self.clips && only.is_none() {
            let input = clips::Inputs {
                files: [files.vanilla(), files.fs(), self.source],
                target: &target.path,
                source: path,
                name: &target.name,
                rules: target.rules,
                format: &reading.format,
                pending: &target.pending,
            };
            match clips::compare(self.cx, input, self.policy) {
                Ok(mut rows) => items.append(&mut rows),
                Err(error) => self.out.problem(&format!("{} · clips", target.name), error),
            }
        }
        self.out.add(&target.name, target.uid, items);
        Ok(())
    }
}

pub(super) fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Merger>> {
    let targets = Targets::read(cx, args.view)?;
    let direct = matches!(args.from, MergeFrom::File { .. });
    let paths: HashSet<_> = targets.sources.iter().map(|s| key(&s.path)).collect();
    let mut roots: BTreeSet<_> = targets.sources.iter().filter_map(|s| s.path.parts().next()).collect();
    roots.insert("chr");
    let source = Source::read(cx, &args.from, &roots.into_iter().collect::<Vec<_>>(), |path| {
        direct || paths.contains(key(path)) || character(path)
    })?;
    let files = source.folder_files(cx)?;
    let mut session = Session {
        cx,
        targets: &targets,
        source: files.project(),
        policy: Policy::of(args, true),
        clips: args.clips,
        out: Analysis::new(&source.name),
    };
    let mut seen = HashSet::new();
    let matches: HashSet<_> = source.paths.iter().map(VfsPath::key).collect();
    for (index, path) in source.paths.iter().enumerate() {
        cx.progress(index, source.paths.len())?;
        if !direct {
            let original = targets.sources.iter().find(|s| key(&s.path) == key(path)).map(|s| s.path.key());
            if original.is_some_and(|p| p != path.key() && matches.contains(p)) || !seen.insert(key(path)) {
                continue;
            }
        }
        let review =
            if direct && key(path).ends_with(".tae") { session.loose(path) } else { session.binder(path, !direct) };
        if let Err(error) = review {
            session.out.problem(path.as_str(), error)
        }
    }
    cx.check()?;
    Ok(session.out)
}
