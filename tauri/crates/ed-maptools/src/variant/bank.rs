//! The borrowed material is never changed. An explicit fork creates an
//! ordinary copy in the Material Editor, beside its original, in one step.
use super::fork::Names;
use super::names::{self, Layout};
use ed_material::bank::MaterialBank;
use ed_material::edit::{duplicate_with_textures, history, MaterialViews};
use ed_material::material::MaterialSource;
use ed_material::scans::MaterialUsage;
use sb_contract::{AppError, Description, DocId, Project, Result};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
pub(super) struct Material {
    pub name: String,
    pub shader: Option<String>,
    pub target: Option<String>,
    pub other_users: Option<usize>,
    // For objects these are the texture names in the FLVER. For AEGs they
    // are AETs of the MATBIN. An MTD can name additional textures.
    pub containers: Vec<String>,
    pub material_textures: Vec<String>,
    file: Option<(u32, DocId, u32)>,
}

pub(super) fn kind(layout: Layout) -> MaterialSource {
    if layout == Layout::Object {
        MaterialSource::Mtd
    } else {
        MaterialSource::Matbin
    }
}

pub(super) struct Read<'a> {
    project: &'a Project,
    source: &'a str,
    target: &'a str,
    layout: Layout,
    used: HashSet<String>,
}

impl<'a> Read<'a> {
    pub fn new(project: &'a Project, layout: Layout, source: &'a str, target: &'a str) -> Self {
        Self { project, source, target, layout, used: HashSet::new() }
    }
    pub fn material(
        &mut self,
        name: String,
        mut containers: Vec<String>,
        mut texture: impl FnMut(&str) -> Option<String>,
    ) -> Material {
        let project = self.project;
        let source = kind(self.layout);
        let other_users = project.parts.get::<MaterialUsage>().ok().filter(|u| u.has_scan()).map(|u| {
            u.uses(&name)
                .iter()
                .map(|item| item.container_name.to_ascii_lowercase())
                .filter(|user| user != self.source)
                .collect::<HashSet<_>>()
                .len()
        });
        let mut shader = None;
        let mut target = None;
        let mut file = None;
        let mut material_textures = Vec::new();
        let available = || {
            let _ = project.parts.get::<MaterialViews>().ok()?;
            let bank = project.parts.get::<MaterialBank>().ok()?;
            let id = bank.file_named(source, &name)?;
            let (binder, _, m) = bank.material(id).ok()?;
            let version = project.documents().version(binder.doc)?;
            Some((id, binder.doc, version, m, bank))
        };
        if let Some((id, doc, version, material, bank)) = available() {
            shader = Some(material.shader_path().to_owned());
            file = Some((id, doc, version));
            for path in material.list(material.texture_list()).filter_map(|e| e.path()) {
                if self.layout == Layout::Object {
                    if let Some(name) = texture(path) {
                        if !material_textures.contains(&name) {
                            material_textures.push(name);
                        }
                    }
                } else if let Some(c) = names::container(path) {
                    if !containers.contains(&c) {
                        containers.push(c);
                    }
                }
            }
            let base = if name.to_ascii_lowercase().contains(self.source) {
                names::replace(&name, self.source, self.target)
            } else {
                format!("{}_{}", name, self.layout.display(self.target))
            };
            let mut candidate = base.clone();
            let mut n = 2;
            while self.used.contains(&candidate.to_ascii_lowercase()) || bank.is_name_taken(source, &candidate) {
                candidate = format!("{base}_{n}");
                n += 1;
            }
            self.used.insert(candidate.to_ascii_lowercase());
            target = Some(candidate);
        }
        Material { name, shader, target, other_users, containers, material_textures, file }
    }
}

pub(super) fn apply(
    project: &mut Project,
    layout: Layout,
    target: &str,
    materials: &[Material],
    forks: &Names,
    textures: &Names,
) -> Result<()> {
    if forks.is_empty() {
        return Ok(());
    }
    let view = project.parts.get::<MaterialViews>()?.active();
    let history = history(view);
    project.group(history, Description::new(format!("Duplicate materials for {}", layout.display(target))), |p| {
        // Inserting beside the source in reverse also preserves the original
        // order of the other references within each binder.
        for material in materials.iter().rev() {
            let Some(new) = forks.get(&material.name.to_ascii_lowercase()) else { continue };
            let (id, doc, _) = material.file.ok_or_else(|| AppError::invalid("Material is not available"))?;
            let bank = p.parts.get::<MaterialBank>()?;
            if bank.file_named(kind(layout), &material.name) != Some(id) || bank.material(id)?.0.doc != doc {
                return Err(AppError::conflict("Source material has changed"));
            }
            let duplicate = duplicate_with_textures(p, view, id, new, |path| {
                if layout == Layout::Object {
                    let key = names::stem(path).to_ascii_lowercase();
                    textures.get(&key).map(|new| names::object_path(path, new, target))
                } else {
                    let old = names::container(path)?;
                    textures.get(&old).map(|new| names::retarget(path, &old, new))
                }
            })?;
            p.execute(history, Box::new(duplicate))?;
        }
        Ok(())
    })?;
    Ok(())
}

pub(super) fn check(project: &Project, materials: &[Material]) -> Result<()> {
    for material in materials {
        if let Some((_, doc, version)) = material.file {
            project.check_version(doc, version)?;
        }
    }
    Ok(())
}
