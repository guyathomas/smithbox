//! All outputs are staged under free, verified paths before publication.
//! Material, Param and Map edits remain in their respective undo histories.
use super::{
    bank,
    fork::{self, Names},
    lineage::{Lineage, Record},
    names::{self, Layout},
    object, params,
    plan::{self, Data, Plan},
    sources, swap,
};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{FileData, FileEntry, ProjectModel};
use sb_project::vfs::{NewProjectFile, VfsPath};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct Create {
    plan: Plan,
    materials: Vec<String>,
    textures: Vec<String>,
    copy_rows: bool,
    swap_parts: bool,
}
#[derive(Serialize, TS)]
pub(super) struct Report {
    variant: String,
    written: Vec<String>,
    materials: usize,
    textures: usize,
}

struct Prepared {
    entries: Vec<FileEntry>,
    files: Vec<NewProjectFile>,
    record: Record,
}
impl Prepared {
    fn stage(&mut self, data: &Data, path: &str, bytes: &[u8]) -> Result<()> {
        let path = VfsPath::new(path)?;
        let mut parts = path.file_name().split('.');
        let name = parts.next().unwrap_or_default().to_owned();
        let extension = parts.next().unwrap_or_default().to_ascii_lowercase().into();
        let file = data.model.files.stage_new(&path, bytes)?;
        self.entries.push(
            FileData {
                name,
                path,
                extension,
                archive: data.model.files.root().file_name().unwrap_or_default().to_string_lossy().as_ref().into(),
                is_added: true,
            }
            .into(),
        );
        self.files.push(file);
        Ok(())
    }
}

struct Forks {
    materials: Names,
    textures: Names,
}

fn selected(picked: &[String]) -> HashSet<String> {
    picked.iter().map(|s| s.to_ascii_lowercase()).collect()
}

impl Create {
    fn forks(&self) -> Result<Forks> {
        let mut materials = Names::new();
        let mut textures = Names::new();
        let mut requested = selected(&self.materials);
        let mut refs = HashSet::new();
        for m in &self.plan.materials {
            let name = m.name.to_ascii_lowercase();
            if requested.remove(&name) {
                let new = m.target.clone().ok_or_else(|| AppError::refused(format!("Cannot duplicate {}", m.name)))?;
                materials.insert(name, new);
                let uses = if self.plan.layout == Layout::Object { &m.material_textures } else { &m.containers };
                refs.extend(uses.iter().map(|s| s.to_ascii_lowercase()));
            }
        }
        if !requested.is_empty() {
            return Err(AppError::invalid("Unknown materials"));
        }
        let mut requested = selected(&self.textures);
        for t in &self.plan.textures {
            let name = t.name.to_ascii_lowercase();
            if requested.remove(&name) || (t.own && t.in_model) {
                if !t.in_model && !refs.contains(&name) {
                    return Err(AppError::invalid(format!("No copied material uses {}", t.name)));
                }
                let new = t.target.clone().ok_or_else(|| AppError::conflict(format!("No free name for {}", t.name)))?;
                textures.insert(name, new);
            }
        }
        if !requested.is_empty() {
            return Err(AppError::invalid("Unknown textures"));
        }
        Ok(Forks { materials, textures })
    }
    fn object(&self, cx: &TaskContext, data: &Data, forks: &Forks, prepared: &mut Prepared) -> Result<()> {
        let plan = &self.plan;
        let outside = plan
            .textures
            .iter()
            .filter(|t| !t.own && forks.textures.contains_key(&t.name.to_ascii_lowercase()))
            .map(|t| (t.name.to_ascii_lowercase(), t.sources.clone()))
            .collect::<BTreeMap<_, _>>();
        let mut found = sources::read(cx, data, &outside)?;
        let shared = plan
            .materials
            .iter()
            .filter(|m| !forks.materials.contains_key(&m.name.to_ascii_lowercase()))
            .flat_map(|m| m.material_textures.iter().map(|t| t.to_ascii_lowercase()))
            .collect::<HashSet<_>>();
        let mut copies = Vec::new();
        let source = plan.layout.model(&plan.request.source);
        for t in &plan.textures {
            let key = t.name.to_ascii_lowercase();
            if let Some(new) = forks.textures.get(&key) {
                let (path, texture) = if t.own {
                    (source.clone(), None)
                } else {
                    let item = found.remove(&key).ok_or_else(|| AppError::not_found(&t.name))?;
                    (item.path, Some(item.texture))
                };
                prepared.record.texture_sources.insert(new.clone(), path);
                copies.push(object::TextureCopy {
                    old: t.name.clone(),
                    new: new.clone(),
                    data: texture,
                    keep: t.own && shared.contains(&key),
                });
            }
        }
        let bytes = object::fork(
            &data.read(&source)?,
            &plan.request.source,
            &plan.target,
            &forks.materials,
            &copies,
            &data.options,
        )?;
        prepared.stage(data, &plan.layout.model(&plan.target), &bytes)
    }
    fn prepare(&self, cx: &TaskContext, data: &Data, forks: &Forks) -> Result<Prepared> {
        let plan = &self.plan;
        let mut out = Prepared {
            entries: Vec::new(),
            files: Vec::new(),
            record: Record {
                variant: plan.target.clone(),
                source: plan.request.source.clone(),
                created: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
                materials: plan
                    .materials
                    .iter()
                    .filter_map(|m| {
                        forks.materials.get(&m.name.to_ascii_lowercase()).map(|t| (m.name.clone(), t.clone()))
                    })
                    .collect(),
                textures: plan
                    .textures
                    .iter()
                    .filter_map(|m| {
                        forks.textures.get(&m.name.to_ascii_lowercase()).map(|t| (m.name.clone(), t.clone()))
                    })
                    .collect(),
                ..Record::default()
            },
        };
        if plan.layout == Layout::Object {
            self.object(cx, data, forks, &mut out)?;
        } else {
            for (old, new) in &forks.textures {
                for low in [false, true] {
                    let path = plan.layout.tpf(old, low);
                    if low && !data.exists(&path) {
                        continue;
                    }
                    cx.check()?;
                    let bytes = fork::tpf(&data.read(&path)?, old, new, &data.options)?;
                    out.stage(data, &plan.layout.tpf(new, low), &bytes)?;
                }
            }
            // Publish collision before the FLVER that uses it.
            for (source, target) in plan.files.iter().rev() {
                cx.check()?;
                let raw = data.read(source)?;
                let bytes = if source == &plan.layout.model(&plan.request.source) {
                    fork::geometry(
                        &raw,
                        &plan.request.source,
                        &plan.target,
                        &forks.materials,
                        &forks.textures,
                        &data.options,
                    )?
                } else {
                    fork::rename_inner(&raw, &plan.request.source, &plan.target, &data.options, 0)?
                };
                out.stage(data, target, &bytes)?;
            }
        }
        Ok(out)
    }

    fn apply(&self, p: &mut Project, forks: &Forks) -> Result<()> {
        let plan = &self.plan;
        let display = plan.layout.display(&plan.target);
        bank::apply(p, plan.layout, &plan.target, &plan.materials, &forks.materials, &forks.textures)?;
        if self.copy_rows {
            params::Copies::plan(p, plan.layout, &plan.request.source, &plan.target)?.apply(p, &display)?;
        }
        if self.swap_parts {
            swap::apply(p, &plan.parts, &display)?;
        }
        Ok(())
    }
}

pub(super) fn create(cx: TaskContext, args: Create) -> Result<Report> {
    let data = Data::new(&cx)?;
    let plan = &args.plan;
    if plan::survey(&cx, &data, plan.request.clone())? != *plan {
        return Err(AppError::conflict("The variant plan has changed"));
    }
    let forks = args.forks()?;
    let mut records = Lineage::load(&data.model)?;
    let Prepared { entries, files, record } = args.prepare(&cx, &data, &forks)?;
    records.add(record);
    let lineage = records.prepare()?;
    let report = Report {
        variant: plan.layout.display(&plan.target),
        written: entries.iter().map(|e| e.path.as_str().to_owned()).collect(),
        materials: forks.materials.len(),
        textures: forks.textures.len(),
    };
    cx.check()?;
    cx.edit(|p| {
        p.take_back()?;
        if data.model.files.writes_redirected() {
            return Err(AppError::conflict("Cannot create a variant during project recovery"));
        }
        if p.is_saving()
            || plan::taken(p, plan.layout)?.contains(&names::row(&plan.target))
            || (args.swap_parts && swap::selection(p, plan.request.view, &plan.request.source)? != plan.parts)
            || (args.copy_rows
                && params::Copies::plan(p, plan.layout, &plan.request.source, &plan.target)?.list != plan.rows)
        {
            return Err(AppError::conflict("The project changed while making a variant"));
        }
        bank::check(p, &plan.materials)?;
        if !forks.materials.is_empty() || args.copy_rows || args.swap_parts {
            p.trial(|p| args.apply(p, &forks))?;
        }
        let held = data
            .model
            .files
            .try_reserve(&[Lineage::file()?])
            .ok_or_else(|| AppError::conflict("The variant list is being saved"))?;
        held.run(|| {
            lineage.check()?;
            NewProjectFile::commit_group(files, || lineage.commit())
        })?;
        drop(held);
        if let Some(mut bank) = p.parts.remove::<ed_model::model_core::ModelBank>() {
            let path = plan.layout.model(&plan.target);
            if let Some(model) = entries.iter().find(|e| e.path.as_str() == path) {
                bank.add_file(p, ed_model::model_core::ModelList::Assets, model, data.model.descriptor.project_type);
            }
            p.parts.insert(bank);
        }
        p.parts.get_mut::<ProjectModel>()?.locator.add(entries);
        args.apply(p, &forks)?;
        p.update_unsaved();
        Ok(report)
    })
}
