//! Reopen each contributing binder once. Never stage the contents of a file
//! that changed after review, or replace a pending import in an unrelated binder.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, ProjectModel};

use super::{
    engine::{Change, Import},
    side::digest,
    source::Context,
    Plan,
};
use crate::core::{binders::SfxReader, FxBank, ResourceKind, ResourceSample};
use crate::ui_list::FxViews;

pub(super) struct Loaded {
    bytes: Arc<[u8]>,
    sample: Option<Arc<ResourceSample>>,
}

pub(super) fn prepare(cx: &TaskContext, ctx: &Context, plan: &Plan) -> Result<()> {
    let mut binders = BTreeMap::<_, Vec<_>>::new();
    for group in plan.groups.iter().filter(|g| super::chosen(g)) {
        if let Change::Resource(import) = &group.items[0].of.change {
            if ctx.binders.contains_key(&import.resource.binder) {
                binders.entry(&import.resource.binder).or_default().push(import);
            }
        }
    }
    for (i, (key, imports)) in binders.iter().enumerate() {
        cx.progress(i, binders.len())?;
        let destination = &ctx.binders[*key];
        let path = &imports[0].path;
        let bytes = ctx.source.bytes(path)?;
        let reader = SfxReader::open(bytes.to_vec(), ctx.format.is_ffx(), &ctx.options)?;
        drop(bytes);
        let mut samples = HashMap::new();
        let mut lookup = HashMap::new();
        for entry in reader.files() {
            if let Some(name) = entry.name.as_deref() {
                lookup.entry(name).or_insert(entry);
            }
        }
        for import in imports {
            cx.check()?;
            let r = &import.resource;
            let changed =
                || AppError::conflict(ctx.words.format("FX_Merge_Problem_Resource_Not_Read", &[&r.name, &r.binder]));
            let data = reader.read(lookup.get(r.internal.as_str()).ok_or_else(changed)?)?;
            if digest(&data) != r.digest {
                return Err(changed());
            }
            let sample = samples.entry(r.kind).or_insert_with(|| {
                let (sample, files) = cx
                    .read(|project| {
                        Ok((
                            project.parts.get::<FxBank>()?.sample_source(r.kind, destination),
                            project.parts.get::<ProjectModel>()?.files.clone(),
                        ))
                    })
                    .ok()?;
                sample?.read(&files, &ctx.options).ok().flatten()
            });
            import.loaded.get_or_init(|| Loaded { bytes: data.as_ref().into(), sample: sample.clone() });
        }
    }
    Ok(())
}

struct Batch<'a> {
    import: &'a Import,
    loaded: &'a Loaded,
    destinations: Vec<FileEntry>,
}

#[derive(Default)]
pub(super) struct Imports<'a> {
    batches: IndexMap<(ResourceKind, String), Batch<'a>>,
    count: usize,
}

impl<'a> Imports<'a> {
    pub fn add(&mut self, bank: &FxBank, ctx: &Context, import: &'a Import, messages: &mut Vec<String>) -> Result<()> {
        let r = &import.resource;
        let Some(binder) = ctx.binders.get(&r.binder) else {
            messages.push(ctx.words.format("FX_Merge_Problem_Missing_Binder", &[&r.name, &r.binder]));
            return Ok(());
        };
        if bank.resource_version() != ctx.resource_version {
            return Err(AppError::conflict("Resources changed during the merge. Analyse again."));
        }
        let loaded = import.loaded.get().ok_or_else(|| AppError::internal("An FX resource was not loaded"))?;
        let key = (r.kind, r.name.to_ascii_lowercase());
        let batch = self.batches.entry(key).or_insert_with(|| Batch { import, loaded, destinations: vec![] });
        if batch.loaded.bytes != loaded.bytes {
            return Err(AppError::conflict(format!(
                "{} has different contents in the chosen binders. Merge one version at a time.",
                r.name
            )));
        }
        batch.destinations.push(binder.clone());
        self.count += 1;
        Ok(())
    }

    pub fn validate(&self, bank: &FxBank) -> Result<()> {
        for ((kind, name), batch) in &self.batches {
            if let Some(existing) = bank.pending_resource(*kind, name) {
                let other = existing.binders().any(|b| !batch.destinations.iter().any(|dest| dest.path == b.path));
                if other && existing.bytes != batch.loaded.bytes {
                    return Err(AppError::conflict(format!(
                        "{} is already pending in another binder. Save or remove that import first.",
                        existing.file_name
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn stage(self, project: &mut Project) -> Result<usize> {
        if self.count == 0 {
            return Ok(0);
        }
        let bank = project.parts.get_mut::<FxBank>()?;
        for batch in self.batches.into_values() {
            let r = &batch.import.resource;
            let name = r.internal.rsplit(['/', '\\']).next().unwrap_or(&r.internal);
            bank.stage_file(
                r.kind,
                &r.name,
                name,
                batch.loaded.bytes.to_vec(),
                &batch.destinations,
                batch.loaded.sample.as_deref(),
            )?;
        }
        project.update_unsaved();
        FxViews::announce(project);
        Ok(self.count)
    }
}
