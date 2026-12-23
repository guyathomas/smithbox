use sb_contract::{DocId, Project, Registry, Result};
use sb_resources::material_definitions::Deformer;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use crate::bank::MaterialBank;
use crate::edit::OfFile;
use crate::material::{tiling_param, ShaderInfo, ShaderSlot};

pub(super) fn register(r: &mut Registry) {
    r.query("material/shader", shader);
}

/// What the Shader Information tool shows, but for the missing entries, which `material/file` has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MaterialShader {
    /// The short name of the shader. Empty without one.
    pub name: String,
    /// Whether the program knows what this shader does.
    pub is_known: bool,
    /// How it moves the vertices. Null when it doesn't.
    pub deformer: Option<String>,
    pub slots: Vec<MaterialSlot>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

/// A texture slot of the shader or of the material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MaterialSlot {
    pub slot: i32,
    /// The type of the material's sampler or texture. Null when the material has nothing for the slot.
    pub sampler: Option<String>,
    /// The UV group of the slot, and the material's param that tiles it.
    pub group: Option<String>,
    pub tiling_param: Option<String>,
    /// The value of that param. Null when the material doesn't have it.
    pub tiling: Option<String>,
    pub uv_set: Option<String>,
    pub uses: Vec<String>,
}

fn shader(project: &Project, args: OfFile) -> Result<MaterialShader> {
    let bank = project.parts.get::<MaterialBank>()?;
    let (binder, _, material) = bank.material(args.file)?;
    let info = ShaderInfo::of(material, bank.shaders());
    let slot = |slot: ShaderSlot| MaterialSlot {
        slot: slot.slot,
        sampler: slot.sampler.map(str::to_owned),
        group: slot.group.map(str::to_owned),
        tiling_param: slot.group.map(tiling_param),
        tiling: slot.tiling,
        uv_set: slot.uv_set.map(str::to_owned),
        uses: slot.uses,
    };
    Ok(MaterialShader {
        slots: info.slots(material, &project.shared.get::<Localization>()).into_iter().map(slot).collect(),
        is_known: info.is_known,
        deformer: (info.deformer != Deformer::None).then(|| format!("{:?}", info.deformer)),
        name: info.name,
        version: project.version(),
        docs: vec![binder.doc],
    })
}
