//! Run each semantic merge against the same inputs during analysis and build.
//! No merged binary needs to be kept in memory while reviewing the plan.
use std::{io::Write, sync::Arc};

use ed_param::{
    bank::ParamBanks,
    merge::{regulation, Resolution, Strategy},
};
use sb_contract::{AppError, DocId, InFile, Project, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use super::{
    binder,
    choices::{BinderSummary, Choice, Kind, Problem, Recorder},
    folders::{stale, Folders, Group, REPORT},
    publish::{Output, Verified},
    services::{loose_kind, Engine},
};

#[derive(Clone, Copy, Debug, Deserialize, TS)]
#[ts(rename = "FullModOptions")]
pub(super) struct Options {
    pub strategy: Strategy,
    pub merge_entries: bool,
    pub auto_upgrade: bool,
    pub ignore_metadata: bool,
}

#[derive(Clone, Copy, Debug, Serialize, TS, PartialEq, Eq)]
#[ts(rename = "FullModAction")]
pub(super) enum Action {
    Copy,
    Identical,
    Conflict,
    Regulation,
    Binder,
    Gparam,
    Esd,
    Emevd,
}

#[derive(Clone, Debug)]
pub(super) struct FilePlan {
    pub action: Action,
    pub choices: Vec<Choice>,
    pub notes: Vec<String>,
    pub binder: Option<BinderSummary>,
    pub params: Option<regulation::Analysis>,
    hash: Option<[u8; 32]>,
}

impl FilePlan {
    fn review(
        engine: &Engine<'_>,
        options: Options,
        group: &Group,
        saved: &[Choice],
    ) -> Result<(Self, Option<Vec<u8>>)> {
        let earlier = &group.inputs[0];
        let later = group.inputs.last().unwrap();
        let mut records = Recorder::new(options.strategy, saved);
        let mut params = None;
        let mut binder = None;
        let mut bytes = None;
        let relative = &group.relative;
        let reg = relative.eq_ignore_ascii_case("regulation.bin")
            || (engine.game == ProjectType::DS3 && relative.eq_ignore_ascii_case("Data0.bdt"));
        let action = if group.inputs.len() == 1 {
            Action::Copy
        } else if group.inputs.iter().all(|file| file.hash == earlier.hash) {
            Action::Identical
        } else if reg && regulation::supports_files(engine.game) {
            let sources = group
                .inputs
                .iter()
                .map(|file| regulation::Source::File { path: file.path.clone() })
                .collect::<Vec<_>>();
            let plan = regulation::analyse(engine.cx, &sources, false, options.auto_upgrade, options.strategy)?;
            records.notes.clone_from(&plan.warnings);
            params = Some(plan);
            Action::Regulation
        } else {
            let mut action = Action::Conflict;
            if !reg && options.merge_entries {
                if let Some(kind) = loose_kind(relative) {
                    if let Some(data) = records.attempt(relative, |r| engine.loose(group, kind, r)) {
                        bytes = Some(data);
                        action = match kind {
                            Kind::Gparam => Action::Gparam,
                            Kind::Emevd => Action::Emevd,
                            Kind::Esd => Action::Esd,
                            _ => unreachable!(),
                        };
                    }
                }
                engine.cx.check()?;
                if bytes.is_none() {
                    if let Some(Some((stats, data))) = records.attempt(relative, |r| binder::merge(engine, group, r)) {
                        binder = Some(stats);
                        bytes = Some(data);
                        action = Action::Binder;
                    }
                }
            }
            engine.cx.check()?;
            if action == Action::Conflict {
                let reason = if reg {
                    "This game does not support regulation merging"
                } else {
                    "Different files at the same path"
                };
                records.decide(Problem {
                    inputs: None,
                    kind: Kind::File,
                    path: String::new(),
                    source: later.path.clone(),
                    reason: reason.to_owned(),
                    existing: earlier.path.clone(),
                    incoming: later.path.clone(),
                    manual: None,
                });
            }
            action
        };
        Ok((
            Self {
                action,
                choices: records.choices,
                notes: records.notes,
                binder,
                params,
                hash: bytes.as_ref().map(|data| Sha256::digest(data).into()),
            },
            bytes,
        ))
    }

    pub fn unresolved(&self) -> usize {
        self.choices.iter().filter(|c| c.resolution == Resolution::Unresolved).count()
            + self.params.as_ref().map_or(0, |analysis| analysis.plan.unresolved())
    }

    pub fn changed(&self, engine: &Engine<'_>, options: Options, group: &Group) -> Result<Self> {
        let (plan, _) = Self::review(engine, options, group, &self.choices)?;
        if plan.action != self.action {
            return Err(stale(&group.relative));
        }
        Ok(plan)
    }

    fn write(&self, engine: &Engine<'_>, options: Options, group: &Group, sink: &mut impl Write) -> Result<()> {
        let bytes = match self.action {
            Action::Copy | Action::Identical => return group.inputs[0].copy(engine.cx, sink),
            Action::Conflict => {
                let source = if self.choices[0].resolution == Resolution::UseLater {
                    group.inputs.last().unwrap()
                } else {
                    &group.inputs[0]
                };
                return source.copy(engine.cx, sink);
            }
            Action::Regulation => {
                let patch = self.params.as_ref().unwrap().plan.resolved()?;
                regulation::build(engine.cx, &patch)?
            }
            _ => {
                let (plan, data) = Self::review(engine, options, group, &self.choices)?;
                if plan.action != self.action || plan.choices != self.choices || plan.hash != self.hash {
                    return Err(stale(&group.relative));
                }
                data.ok_or_else(|| stale(&group.relative))?
            }
        };
        sink.write_all(&bytes).in_file(&group.relative)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Analysis {
    pub options: Options,
    pub folders: Arc<Folders>,
    pub plans: Vec<Arc<FilePlan>>,
    docs: Vec<DocId>,
    version: u32,
}

impl Analysis {
    pub fn check(&self, project: &Project) -> Result<()> {
        for &doc in &self.docs {
            project.check_version(doc, self.version)?;
        }
        Ok(())
    }

    pub fn groups(&self) -> impl Iterator<Item = (&Group, &FilePlan)> {
        self.folders.files.values().zip(self.plans.iter().map(Arc::as_ref))
    }

    pub fn analyse(cx: &TaskContext, sources: &[String], options: Options) -> Result<Self> {
        let engine = Engine::new(cx)?;
        let folders = Arc::new(Folders::scan(cx, sources, options.ignore_metadata)?);
        let (version, mut docs) = cx.read(|project| {
            let docs = project
                .parts
                .get::<ParamBanks>()
                .ok()
                .map_or_else(Vec::new, |banks| banks.primary.docs().map(|doc| doc.id).collect());
            Ok((project.version(), docs))
        })?;
        let mut plans = Vec::new();
        for (i, group) in folders.files.values().enumerate() {
            cx.check()?;
            cx.progress(i, folders.files.len())?;
            let (plan, _) = FilePlan::review(&engine, options, group, &[])?;
            plans.push(Arc::new(plan));
        }
        if !plans.iter().any(|p| p.params.is_some()) {
            docs.clear();
        }
        Ok(Self { options, folders, plans, docs, version })
    }

    pub fn build(&self, cx: &TaskContext, folder: &str, report: bool) -> Result<Verified> {
        if self.plans.iter().any(|plan| plan.unresolved() > 0) {
            return Err(AppError::conflict("Resolve the outstanding conflicts before building"));
        }
        let mut output = Output::new(folder, &self.folders, report)?;
        let engine = Engine::new(cx)?;
        for (i, (group, plan)) in self.groups().enumerate() {
            cx.check()?;
            cx.progress(i, self.plans.len())?;
            output.write(&group.relative, |file| plan.write(&engine, self.options, group, file))?;
        }
        if report {
            output.write(REPORT, |file| super::review::report(self, file).in_file(REPORT))?;
        }
        let output = output.verify(|| cx.check())?;
        // Detect sources added, removed or changed while the user was reviewing,
        // including mods that lost a conflict or matched an identical file.
        if Folders::scan(cx, &self.folders.roots, self.options.ignore_metadata)? != *self.folders {
            return Err(stale("The source folders"));
        }
        cx.check()?;
        Ok(output)
    }
}
