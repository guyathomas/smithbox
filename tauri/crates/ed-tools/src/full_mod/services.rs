//! Each editor contributes its own semantic merger through the shared service.
//! The archive layer alone handles DCX, even for a compressed inner member.
use std::{cell::OnceCell, sync::Arc};

use ed_fx::core::{FxBank, GameFormat};
use sb_containers::{compress, unwrap_dcx, DcxType, ReadOptions};
use sb_contract::services::full_mod_merger::{FullModMerger, MergeInput, ModFile};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_project::{
    project_model::{containers_game, read_options, ProjectModel},
    vfs::{ProjectFiles, VfsPath},
};
use sb_settings::Settings;
use sha2::{Digest, Sha256};

use super::{
    choices::{Kind, Problem, Recorder},
    folders::Group,
};

pub(super) struct Engine<'a> {
    pub cx: &'a TaskContext,
    pub options: ReadOptions,
    pub game: ProjectType,
    files: ProjectFiles,
    mergers: Vec<Arc<dyn FullModMerger>>,
    fx: OnceCell<Option<Arc<GameFormat>>>,
}

pub(super) fn plain(name: &str) -> &str {
    name.get(name.len().saturating_sub(4)..)
        .filter(|s| s.eq_ignore_ascii_case(".dcx"))
        .map_or(name, |_| &name[..name.len() - 4])
}

pub(super) fn loose_kind(path: &str) -> Option<Kind> {
    let key = plain(path).to_ascii_lowercase();
    if key.ends_with(".esd") {
        Some(Kind::Esd)
    } else if key.ends_with(".emevd") && key.starts_with("event/") {
        Some(Kind::Emevd)
    } else if key.ends_with(".gparam") || key.ends_with(".fltparam") {
        Some(Kind::Gparam)
    } else {
        None
    }
}

pub(super) struct Member<'a> {
    pub kind: Kind,
    pub path: &'a str,
    pub internal: &'a str,
    pub vanilla: Option<&'a [u8]>,
}

impl<'a> Engine<'a> {
    pub fn new(cx: &'a TaskContext) -> Result<Self> {
        let (game, files) = cx.read(|p| {
            let model = p.parts.get::<ProjectModel>()?;
            Ok((model.descriptor.project_type, model.files.clone()))
        })?;
        Ok(Self {
            cx,
            game,
            files,
            options: read_options(containers_game(game)?, &cx.shared().get::<Settings>()),
            mergers: cx.shared().services::<dyn FullModMerger>(),
            fx: OnceCell::new(),
        })
    }

    pub fn effects(&self) -> Option<&GameFormat> {
        self.fx
            .get_or_init(|| {
                self.cx
                    .read(|p| Ok(p.parts.get::<FxBank>()?.format().clone()))
                    .ok()
                    .or_else(|| GameFormat::load(self.game).ok().map(Arc::new))
            })
            .as_deref()
    }

    pub fn vanilla(&self, name: &str, twin: bool) -> Result<Option<Arc<[u8]>>> {
        let fs = self.files.vanilla();
        let path = VfsPath::new(name)?;
        if fs.exists(&path) {
            return fs.read(&path).map(Some);
        }
        if twin {
            let path = if plain(name) == name { format!("{name}.dcx") } else { plain(name).to_owned() };
            let path = VfsPath::new(&path)?;
            if fs.exists(&path) {
                return fs.read(&path).map(Some);
            }
        }
        Ok(None)
    }

    pub fn loose(&self, group: &Group, kind: Kind, choices: &mut Recorder) -> Result<Vec<u8>> {
        let vanilla = self.vanilla(&group.relative, kind == Kind::Emevd)?;
        let member = Member { kind, path: &group.relative, internal: "", vanilla: vanilla.as_deref() };
        let bytes = group.inputs.iter().map(|f| f.read(self.cx)).collect::<Result<Vec<_>>>()?;
        let sources =
            group.inputs.iter().zip(&bytes).map(|(f, data)| ModFile { name: &f.path, bytes: data }).collect::<Vec<_>>();
        self.semantic(member, &sources, choices)
    }

    pub fn semantic(&self, member: Member<'_>, sources: &[ModFile<'_>], choices: &mut Recorder) -> Result<Vec<u8>> {
        let Member { kind, path, internal, vanilla } = member;
        let path = plain(path);
        let merger = self
            .mergers
            .iter()
            .find(|merger| merger.takes(path))
            .ok_or_else(|| AppError::unsupported(format!("No semantic merger for {path}")))?;
        let vanilla = vanilla.map(|bytes| unwrap_dcx(bytes, &self.options)).transpose()?;
        let inputs =
            sources.iter().map(|f| unwrap_dcx(f.bytes, &self.options)).collect::<std::result::Result<Vec<_>, _>>()?;
        let mods =
            sources.iter().zip(&inputs).map(|(f, (data, _))| ModFile { name: f.name, bytes: data }).collect::<Vec<_>>();
        let file = MergeInput { path, vanilla: vanilla.as_ref().map(|(data, _)| data.as_ref()), mods: &mods };
        let describe = |field: &str| {
            if internal.is_empty() {
                field.to_owned()
            } else if field.is_empty() || field == path {
                internal.to_owned()
            } else {
                format!("{internal} :: {field}")
            }
        };
        // The binder layer passes accumulated bytes as its first input. Loose files
        // instead pass all sources at once, so include the choices from earlier
        // sources. Decisions inside one source share a snapshot and remain independent.
        let mut history = None;
        let mut source = None;
        let mut snapshot = None;
        let merged = merger.merge_with(self.cx, file, &mut |problem| {
            let history = history.get_or_insert_with(|| {
                let mut hash = Sha256::new();
                for bytes in file.vanilla.into_iter().chain(file.mods.iter().map(|m| m.bytes)) {
                    hash.update(Sha256::digest(bytes));
                }
                hash
            });
            if source.as_deref() != Some(problem.source) {
                snapshot = Some(history.clone().finalize().into());
                source = Some(problem.source.to_owned());
            }
            let later = choices.later(Problem {
                inputs: snapshot,
                kind,
                path: describe(problem.path),
                source: problem.source.to_owned(),
                reason: problem.reason.to_owned(),
                existing: problem.existing.to_owned(),
                incoming: problem.incoming.to_owned(),
                manual: None,
            });
            history.update([u8::from(later)]);
            later
        })?;
        choices.notes.extend(merged.notes.iter().map(|note| describe(note)));
        if merged.bytes == inputs[0].0.as_ref() {
            return Ok(sources[0].bytes.to_vec());
        }
        Ok(match inputs[0].1 {
            DcxType::None => merged.bytes,
            mode => compress(&merged.bytes, mode)?,
        })
    }
}
