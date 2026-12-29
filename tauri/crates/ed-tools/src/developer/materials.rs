//! Exports of the resolved, edited materials and UV groups from the game.
use super::{output::Output, report::Report};
use ed_material::{
    bank::MaterialBank,
    material::{short_name, Material},
};
use indexmap::IndexMap;
use sb_containers::{read_file_with, Bnd4};
use sb_contract::{Result, TaskContext};
use sb_project::{
    project_model::{containers_game, read_options, ProjectModel},
    vfs::VfsPath,
};
use sb_resources::material_definitions::{read_texture_groups, MaterialDefinition};
use sb_settings::{settings::stage_file, Settings};
use std::{cmp::Reverse, fmt::Write};

fn summary(entries: &[MaterialDefinition]) -> String {
    let mut shaders = IndexMap::new();
    for material in entries {
        let (_, count) = shaders.entry(&material.shader_name).or_insert((material, 0usize));
        *count += 1;
    }
    let mut groups = shaders.into_values().collect::<Vec<_>>();
    groups.sort_by_key(|(_, count)| Reverse(*count));
    let mut summary = "Materials\tShader\tKnown\tDeformer\tBlendLayers\tBlendWeight\n".to_owned();
    for (material, count) in groups {
        let known = if material.is_known_shader { "True" } else { "False" };
        writeln!(
            summary,
            "{count}\t{}\t{known}\t{:?}\t{}\t{:?}",
            material.shader_name, material.deformer, material.blend_layer_count, material.blend_weight
        )
        .unwrap();
    }
    summary
}

pub(super) fn dump(cx: &TaskContext, to: &Output, filter: &str) -> Result<Report> {
    // Capture each unmodified or edited Arc under one read lock. Resolution
    // and writing take place outside it, as this can mean many thousands.
    let (game, shaders, materials) = cx.read(|p| {
        let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
        let bank = p.parts.get::<MaterialBank>()?;
        let mut matbins = IndexMap::new();
        let mut others = IndexMap::new();
        for file in bank.binders().iter().flat_map(|b| b.files()) {
            let Some(material) = file.material() else { continue };
            let name = short_name(&file.key).to_owned();
            match &**material {
                Material::Matbin(_) => matbins.insert(name, material.clone()),
                Material::Mtd(_) => others.insert(name, material.clone()),
            };
        }
        for (name, mat) in others {
            matbins.entry(name).or_insert(mat);
        }
        Ok((game, bank.shaders(), matbins))
    })?;
    let mut report = Report::default();
    let filter = filter.to_lowercase();
    let mut definitions = Vec::new();
    let total = materials.len();
    for (name, material) in materials {
        report.checking(cx, &name, total)?;
        let definition = match &*material {
            Material::Matbin(bin) => MaterialDefinition::from_matbin(&name, bin, shaders),
            Material::Mtd(mtd) => MaterialDefinition::from_mtd(&name, mtd, shaders, game),
        };
        if filter.is_empty()
            || name.to_lowercase().contains(&filter)
            || definition.shader_name.to_lowercase().contains(&filter)
        {
            definitions.push(definition);
        }
    }
    definitions.sort_by_cached_key(|d| d.name.to_lowercase());
    let shader = to.path(&format!("{}_MaterialShaders.tsv", game.folder()))?;
    let table = stage_file(&shader, summary(&definitions).as_bytes())?;
    to.json(cx, &mut report, &format!("{}_MaterialDefinitions.json", game.folder()), &definitions)?;
    to.publish(cx, &mut report, table, &shader)?;
    report.changed = definitions.len();
    Ok(report)
}

pub(super) fn groups(cx: &TaskContext, to: &Output) -> Result<Report> {
    let model = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone()))?;
    let fs = model.files.fs();
    let game = model.descriptor.project_type;
    let options = read_options(containers_game(game)?, &cx.shared().get::<Settings>());
    let mut paths = Vec::new();
    for folder in ["/shader", "/shader_d3d12"] {
        let root = VfsPath::new(folder)?;
        for file in fs.list(&root)? {
            if !file.is_folder && file.name.ends_with(".shaderbdlebnd.dcx") && !file.name.contains("[rt]") {
                paths.push(root.join(&file.name)?);
            }
        }
    }
    let mut report = Report::default();
    let mut groups = IndexMap::new();
    for path in &paths {
        report.checking(cx, path.as_str(), paths.len())?;
        let (container, _) = read_file_with::<Bnd4>(&fs.read(path)?, &options)?;
        for bundle in &container.files {
            if !bundle.name.as_deref().is_some_and(|n| n.ends_with(".shaderbdle")) {
                continue;
            }
            cx.check()?;
            let (inner, _) = read_file_with::<Bnd4>(&bundle.bytes, &options)?;
            for file in &inner.files {
                let Some(name) = file.name.as_deref().filter(|n| n.ends_with(".metaparam")) else { continue };
                let map = read_texture_groups(&file.bytes);
                if !map.is_empty() {
                    groups.insert(short_name(name).to_owned(), map);
                }
            }
        }
    }
    report.changed = groups.len();
    to.json(cx, &mut report, &format!("{}_TextureGroups.json", game.folder()), &groups)?;
    Ok(report)
}
