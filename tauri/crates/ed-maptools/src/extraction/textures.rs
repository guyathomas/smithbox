//! Material slots from the live viewport, with FLVER and material-bank fallback.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{Result, TaskContext};
use sb_project::locators::resource_name::normalize;
use sb_render::flver_materials::MaterialTexture;
use sb_render::resources::{Container, Source, StoredFiles};
use sb_settings::Localization;

use super::{wavefront, Options, Output, Report};
use crate::obj_export::{Model, Part, TextureExport};

pub(super) type Bindings = [Option<(String, Option<Arc<Source>>)>; 4];

pub(super) fn bindings(part: &Part, model: &Model, index: usize) -> Bindings {
    use MaterialTexture::*;
    let resource = part.displayed.as_ref().and_then(|m| m.model.as_ref());
    let live = resource.and_then(|m| m.materials.get(m.meshes.get(index)?.material));
    let stored = model.materials.get(model.flver.meshes[index].material_index as usize);
    [Albedo(0), Normal(0), Specular(0), Emissive].map(|slot| {
        let source = live.and_then(|m| m.texture(slot)?.with_source().map(|(source, _)| source));
        let name = source.as_ref().map(|s| normalize(&s.name)).or_else(|| stored?.get(&slot).cloned())?;
        Some((name, source))
    })
}

pub(super) fn materials(
    cx: &TaskContext,
    files: &StoredFiles,
    options: &Options,
    models: &[Model],
    materials: IndexMap<String, Bindings>,
    output: &mut Output,
    report: &mut Report,
) -> Result<String> {
    let mut names = HashSet::new();
    let mut sources = HashMap::new();
    let slots = if !options.textures {
        0
    } else if options.maps {
        4
    } else {
        1
    };
    for bindings in materials.values() {
        for (name, source) in bindings.iter().take(slots).flatten() {
            names.insert(name.clone());
            if let Some(source) = source {
                sources.entry(name.clone()).or_insert_with(|| source.clone());
            }
        }
    }
    let words = cx.shared().get::<Localization>();
    let export = TextureExport { files, output, as_png: options.png, words: &words, warnings: &mut report.warnings };
    let mut containers = Vec::new();
    for model in models {
        if let Container::Project(file) = &model.file.container {
            containers.push(file.clone());
        }
        containers.extend_from_slice(&model.file.textures);
    }
    let written = export.write(cx, names, &containers, &sources)?;
    report.textures = written.len() as u32;
    let mut alpha = HashSet::new();
    let mut paths = IndexMap::new();
    for (name, bindings) in materials {
        let mut row = [None, None, None, None];
        for (i, slot) in bindings.iter().take(slots).enumerate() {
            if let Some(texture) = slot.as_ref().and_then(|(name, _)| written.get(name)) {
                if texture.has_alpha {
                    alpha.insert(texture.file.clone());
                }
                row[i] = Some(texture.file.clone());
            }
        }
        paths.insert(name, row);
    }
    wavefront::mtl(&paths, |v| Ok(v.clone()), |name| alpha.contains(name))
}
