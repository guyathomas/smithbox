//! The two-layer blend of the MulMask and DirtMask shaders of Bloodborne and DS3.

use serde::Serialize;

use super::names;
use super::{MaterialDefinition, Sampler, Source};

/// The `GXFlver_...MulMask` and `...DirtMask` shaders (`M[ARSN]_blend` materials), from the disassembly of DS3's.
///
/// With a the alpha of the vertex color and `k = mask.r * P.x + P.z`: `w = k > 0 ? sat(a(1 + k)) : sat(a + k(1 - a))`, made
/// smooth (`w²(3 - 2w)`), and the layers are `lerp(1, 2, w)`. P is `FC_BlendMaskParam`, from the GX01 of the FLVER's material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedMaskBlend {
    /// The FLVER's UV set the mask is sampled with, from 0.
    pub mask_uv_index: usize,
    /// DirtMask: only the albedo is blended, both on the first UV set. Normal and specular are those of the first layer.
    pub albedo_only: bool,
}

impl MaterialDefinition {
    /// For MTDs that give their blend mask a UV number and have no blend recipe.
    ///
    /// The UV set of a texture is the rank of its UV number among those of the MTD's textures (`M[ARSN]_l_blend` uses 1 to
    /// 4: four sets; `M[ARSN]_l_blend[A]` 1, 3 and 4: three, the mask's the third). So the second albedo is put on its own
    /// set: the second for MulMask, the first for DirtMask.
    pub(super) fn resolve_mask_blend(&mut self) {
        if self.blend.is_some() || self.source != Source::Mtd || !names::is_mask_blend(&self.shader_name) {
            return;
        }
        let mask = self.samplers.iter().find(|s| names::starts_with_ignore_case(&s.role, "g_BlendMask"));
        let Some(mask) = mask.filter(|mask| mask.uv_number >= 1) else {
            return;
        };
        let mut numbers: Vec<_> = self.samplers.iter().map(|s| s.uv_number).filter(|number| *number > 0).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let rank = |sampler: &Sampler| numbers.partition_point(|number| *number < sampler.uv_number);

        self.mask_blend =
            Some(ResolvedMaskBlend { mask_uv_index: rank(mask), albedo_only: self.shader_name.contains("DirtMask") });
        let second = self.samplers.iter_mut().find(|s| s.role.eq_ignore_ascii_case("g_DiffuseTexture2"));
        if let Some(second) = second.filter(|second| second.uv_number > 0) {
            // The shader reads layer 2 with the first or second UV set, which are the only ones the layers have
            second.uv_set = if rank(second) == 0 { 0 } else { 1 };
        }
    }
}
