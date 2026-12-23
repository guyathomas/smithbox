//! The glow of the `[magma]` shaders.

use serde::{Deserialize, Serialize};

use super::{MaterialDefinition, ShaderTable};

/// Two scrolling samples of one texture, where the red of one bends the UVs of a third. The third's blue, the green of
/// the other and these values give the glow: `red * green * color * pow(blue * strength, (green + 0.5) * power)`, up to
/// `limit`. The texts are params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MagmaRecipe {
    /// The slot.
    pub texture: i32,
    /// Which of the two samples has the red. The other has the green.
    pub red_sample: i32,
    pub color: String,
    pub power: String,
    pub strength: String,
    pub distort: String,
    pub scroll0: String,
    pub scale0: String,
    pub scroll1: String,
    pub scale1: String,
    pub limit: f32,
}

/// A [`MagmaRecipe`] with the values of one material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedMagma {
    pub texture_type: String,
    pub red_sample: i32,
    pub color: [f32; 3],
    pub power: f32,
    pub strength: f32,
    pub distort: [f32; 2],
    pub scroll0: [f32; 2],
    pub scale0: [f32; 2],
    pub scroll1: [f32; 2],
    pub scale1: [f32; 2],
    pub limit: f32,
}

impl Default for MagmaRecipe {
    fn default() -> Self {
        Self {
            texture: 0,
            red_sample: 0,
            color: String::new(),
            power: String::new(),
            strength: String::new(),
            distort: String::new(),
            scroll0: String::new(),
            scale0: String::new(),
            scroll1: String::new(),
            scale1: String::new(),
            limit: 12.0,
        }
    }
}

impl MaterialDefinition {
    /// The glow is left out if the material doesn't give it a texture.
    pub(super) fn resolve_magma(&mut self, table: &ShaderTable, keys: &[String; 3]) {
        let Some(recipe) = ShaderTable::by_permutation(&table.magma, keys) else {
            return;
        };
        let Some(texture_type) = self.type_with_file(Some(recipe.texture)) else {
            return;
        };
        let params = &self.params;
        let pair = |name: &String, fallback: f32| params.vector(Some(name)).unwrap_or([fallback; 2]);
        self.magma = Some(ResolvedMagma {
            texture_type,
            red_sample: recipe.red_sample,
            color: params.vector(Some(&recipe.color)).unwrap_or([0.0; 3]),
            power: params.first(&recipe.power, 1.0),
            strength: params.first(&recipe.strength, 1.0),
            distort: pair(&recipe.distort, 0.0),
            scroll0: pair(&recipe.scroll0, 0.0),
            scale0: pair(&recipe.scale0, 1.0),
            scroll1: pair(&recipe.scroll1, 0.0),
            scale1: pair(&recipe.scale1, 1.0),
            limit: recipe.limit,
        });
    }
}
