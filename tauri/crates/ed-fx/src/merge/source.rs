//! Snapshot the local documents without holding the project lock during binder I/O.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_core::merge::{
    editor::{Analyse, EditorAnalysis, Extra, Policy},
    source::{parts, Source},
    MergeFrom,
};
use sb_project::project_model::{containers_game, read_options, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::{Localization, Settings};

use super::side::{binder_key, Resource, Side, Version};
use super::{engine, Effects};
use crate::core::{self, binders, EffectSource, FxBank, GameFormat, PendingResource};
use crate::ui_list::FxViews;

pub(super) struct Context {
    pub source: Arc<Source>,
    pub words: Arc<Localization>,
    pub format: Arc<GameFormat>,
    pub options: ReadOptions,
    pub binders: BTreeMap<String, FileEntry>,
    pub taken: BTreeSet<i32>,
    pub deleted: BTreeMap<i32, (DocId, u32)>,
    pub resource_version: u32,
    pub bring_resources: bool,
}

impl Context {
    fn of(project: &Project, view: u32, source: Arc<Source>) -> Result<(ProjectFiles, Self)> {
        project.parts.get::<FxViews>()?.get(view)?;
        let bank = project.parts.get::<FxBank>()?;
        bank.check_indexed()?;
        let model = project.parts.get::<ProjectModel>()?;
        let settings = project.shared.get::<Settings>();
        let entries = binders::read_order(model.locator.list(FileKind::Effects), bank.format().is_ffx());
        let mut binders = BTreeMap::new();
        for entry in entries {
            binders.entry(binder_key(&entry.path)).or_insert(entry);
        }
        Ok((
            model.files.clone(),
            Self {
                source,
                words: project.shared.get::<Localization>(),
                format: bank.format().clone(),
                options: read_options(containers_game(model.descriptor.project_type)?, &settings),
                binders,
                taken: bank.effects().chain(bank.deleted()).map(|e| e.effect_id()).collect(),
                deleted: bank.deleted().map(|e| (e.effect_id(), (e.id(), e.revision()))).collect(),
                resource_version: bank.resource_version(),
                bring_resources: settings.fx_editor.FxEditor_Merge_Bring_Resources,
            },
        ))
    }

    fn loose(&self, path: &VfsPath, side: &mut Side) -> Result<()> {
        let name = path.file_name();
        let plain = name.get(..name.len().saturating_sub(4)).filter(|_| path.has_extension(".dcx")).unwrap_or(name);
        let id = binders::effect_id(plain, self.format.extension())
            .ok_or_else(|| AppError::invalid(format!("No effect id in {name}")))?;
        let bytes = self.source.bytes(path)?;
        let data = sb_containers::unwrap_dcx(&bytes, &self.options)?.0;
        self.format.read(&data, false)?;
        side.add(id, Version::loose(data.to_vec()));
        Ok(())
    }

    fn path(&self, path: &VfsPath) -> Result<VfsPath> {
        if !self.source.relative() {
            let name = binder_key(path);
            if let Some(found) = self.binders.values().find(|b| binder_key(&b.path).rsplit('/').next() == Some(&name)) {
                return Ok(found.path.clone());
            }
            return VfsPath::new("/sfx")?.join(path.file_name());
        }
        // Some mod folders carry the console installation prefix.
        let relative = path.parts().skip_while(|part| !part.eq_ignore_ascii_case("sfx")).collect::<Vec<_>>();
        VfsPath::new(&relative.join("/"))
    }

    fn incoming(&self, cx: &TaskContext, side: &mut Side, out: &mut EditorAnalysis<Effects>) -> Result<bool> {
        let mut binders = BTreeMap::new();
        for path in &self.source.paths {
            if parts(path.file_name()).1.eq_ignore_ascii_case("ffxbnd") {
                let destination = self.path(path)?;
                let key = binder_key(&destination);
                if !binders.contains_key(&key) || path.has_extension(".dcx") {
                    binders.insert(key, (path, destination));
                }
            } else {
                cx.check()?;
                if let Err(e) = self.loose(path, side) {
                    out.problem(path.as_str(), e);
                }
            }
        }
        for (i, (key, (path, destination))) in binders.iter().enumerate() {
            cx.progress(i, binders.len())?;
            let incoming = self.source.bytes(path).and_then(|bytes| {
                side.read(key, path, bytes.to_vec(), &self.format, &self.options, false)?;
                if !self.binders.contains_key(key) {
                    out.extras.push(Extra { path: destination.clone(), bytes });
                }
                Ok(())
            });
            if let Err(error) = incoming {
                out.problem(path.as_str(), error);
            }
        }
        Ok(!binders.is_empty() && self.source.relative())
    }
}

struct Live {
    id: i32,
    doc: DocId,
    revision: u32,
    source: EffectSource,
    binders: BTreeSet<String>,
    list: Option<Arc<[u8]>>,
}

struct Snapshot {
    versions: Vec<Live>,
    pending: Vec<Arc<PendingResource>>,
}

impl Snapshot {
    fn of(project: &Project, ctx: &Context, other: &Side, whole: bool) -> Result<Self> {
        let bank = project.parts.get::<FxBank>()?;
        if !Arc::ptr_eq(bank.format(), &ctx.format) || bank.resource_version() != ctx.resource_version {
            return Err(AppError::conflict("Effects changed during analysis"));
        }
        let mut ids: BTreeSet<_> = other.effects.keys().copied().collect();
        if whole {
            for entry in bank.all() {
                if entry.binders().iter().any(|b| other.binders.contains_key(&binder_key(b.path()))) {
                    ids.insert(entry.effect_id());
                }
            }
        }
        let mut versions = Vec::new();
        for entry in bank.all().filter(|e| ids.contains(&e.effect_id())) {
            versions.push(Live {
                id: entry.effect_id(),
                doc: entry.id(),
                revision: entry.revision(),
                source: bank.source(entry.id())?,
                binders: entry.binders().iter().map(|b| binder_key(b.path())).collect(),
                list: entry.resource_list().content.clone(),
            });
        }
        Ok(Self { versions, pending: bank.pending_resources().cloned().collect() })
    }

    fn compare(
        self,
        cx: &TaskContext,
        ctx: &Context,
        files: &ProjectFiles,
        other: &Side,
        out: &mut EditorAnalysis<Effects>,
    ) -> Result<(Side, Side)> {
        let mut mine = Side::default();
        let mut vanilla = Side::default();
        let mut keys: BTreeSet<_> = other.binders.keys().cloned().collect();
        for v in self.versions {
            cx.check()?;
            keys.extend(v.binders.iter().cloned());
            mine.add(
                v.id,
                Version {
                    local: Some((v.doc, v.revision)),
                    bytes: v.source.to_bytes()?.into(),
                    list: v.list,
                    binders: v.binders,
                },
            );
        }
        let mut local = BTreeSet::new();
        for (i, key) in keys.iter().enumerate() {
            cx.progress(i, keys.len())?;
            let Some(entry) = ctx.binders.get(key) else { continue };
            let path = &entry.path;
            if let Some(data) = files.vanilla().try_read(path)? {
                if let Err(error) = vanilla.read(key, path, data.to_vec(), &ctx.format, &ctx.options, false) {
                    out.problem(path.as_str(), error);
                }
            }
            if other.binders.contains_key(key) {
                if let Some(data) = files.project().try_read(path)? {
                    mine.read(key, path, data.to_vec(), &ctx.format, &ctx.options, true)?;
                    local.insert(key.clone());
                }
            }
        }
        for (key, r) in &vanilla.resources {
            if !local.contains(&r.binder) {
                mine.resources.insert(key.clone(), r.clone());
            }
        }
        for pending in self.pending {
            for binder in pending.binders() {
                let r = Resource::new(
                    pending.kind,
                    pending.name.to_string(),
                    &binder_key(&binder.path),
                    &pending.file_name,
                    &pending.bytes,
                );
                mine.resources.insert(r.key(), r);
            }
        }
        Ok((vanilla, mine))
    }
}

fn input(cx: &TaskContext, from: &MergeFrom) -> Result<Source> {
    let loose = |path: &VfsPath| matches!(parts(path.file_name()).1.to_ascii_lowercase().as_str(), "fxr" | "ffx");
    if let MergeFrom::File { path } = from {
        let path = Path::new(path.trim().trim_matches('"'));
        if path.is_dir() {
            return Source::loose_folder(cx, path, loose);
        }
    }
    Source::read(cx, from, &["sfx", "Loose/dvdroot_ps4/sfx", "dvdroot_ps4/sfx"], |path| {
        parts(path.file_name()).1.eq_ignore_ascii_case("ffxbnd")
            || (matches!(from, MergeFrom::File { .. }) && loose(path))
    })
}

pub(super) fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Effects>> {
    core::index(cx)?;
    let source = Arc::new(input(cx, &args.from)?);
    let mut out = EditorAnalysis::<Effects>::new(source.name.clone());
    let (files, ctx) = cx.read(|project| Context::of(project, args.view, source.clone()))?;
    let mut other = Side::default();
    let whole = ctx.incoming(cx, &mut other, &mut out)?;
    let snapshot = cx.read(|project| Snapshot::of(project, &ctx, &other, whole))?;
    let (vanilla, mine) = snapshot.compare(cx, &ctx, &files, &other, &mut out)?;
    for warning in vanilla.warnings.iter().chain(&other.warnings) {
        out.notice(warning, "");
    }
    engine::compare(cx, &Arc::new(ctx), [&vanilla, &mine, &other], Policy::of(args, whole), &mut out)?;
    Ok(out)
}
