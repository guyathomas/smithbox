//! The water of Bloodborne, Sekiro, Elden Ring and later. The older games' is in `snow.rs`.

use serde::{Deserialize, Serialize};

use super::names::{self, NORMAL};
use super::{MaterialDefinition, Params, Sampler, ShaderTable, Surface};

/// One texture a water shader samples, in the order it samples them. Its UVs are
/// `scroll * time * seconds + scale * uv`, and its offset from flat is multiplied by `strength`. The texts are params.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct WaterLayer {
    pub slot: i32,
    pub scroll: Option<String>,
    pub time: Option<String>,
    pub scale: Option<String>,
    pub strength: Option<String>,
}

/// What a water shader reads. Light through it falls off by `exp(-depth * (scatter + absorption))`, and the depth it takes
/// to fade in at the shore is `1 / edge_fade`, or `edge_distance` if that is what the shader has. The texts are params.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct WaterRecipe {
    pub scatter: Option<String>,
    pub absorption: Option<String>,
    pub gloss: Option<String>,
    /// How far the height in the first normal's blue bends the UVs of the second, times 0.4.
    pub bend: Option<String>,
    pub tint: Option<String>,
    /// Expressions.
    pub edge_fade: Option<String>,
    pub edge_distance: Option<String>,
    pub layers: Vec<WaterLayer>,
}

/// A [`WaterRecipe`] with the values of one material. The first ripples are the material's `surface_type`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedWater {
    /// The finer ripples, on top of the first.
    pub detail_type: Option<String>,
    pub detail_tiling: [f32; 2],
    pub detail_scroll: [f32; 2],
    pub detail_bend: [f32; 2],
    pub detail_strength: f32,
    pub gloss: f32,
    /// The color is worked out from the water itself, as the material has no albedo.
    pub has_volume: bool,
    pub scatter: [f32; 3],
    pub absorption: [f32; 3],
    pub tint: [f32; 3],
    /// What depth is multiplied by to fade in at the shore.
    pub edge_fade: f32,
}

// Not known from the shader. Clear water that loses red first, and a smooth surface
const DEFAULT_SCATTER: [f32; 3] = [0.01, 0.01, 0.01];
const DEFAULT_ABSORPTION: [f32; 3] = [0.4, 0.1, 0.06];
const DEFAULT_GLOSS: f32 = 0.9;

impl WaterLayer {
    /// A scale of 0 would stretch the texture without end.
    fn scale(&self, params: &Params) -> [f32; 2] {
        let scale = params.vector(self.scale.as_deref()).unwrap_or([1.0; 2]);
        scale.map(|x| if x != 0.0 { x } else { 1.0 })
    }

    /// The movement of the UVs before they are scaled, as [`Sampler::scroll`] is. The shader adds it to scaled ones.
    fn scroll(&self, params: &Params, scale: [f32; 2]) -> [f32; 2] {
        let time = params.first_of(self.time.as_deref(), 1.0);
        let [u, v] = params.vector(self.scroll.as_deref()).unwrap_or([0.0; 2]);
        [u * time / scale[0], v * time / scale[1]]
    }
}

impl MaterialDefinition {
    /// Works out the two sets of ripples and the color of water. Without a recipe the one texture goes the other way at
    /// another size, so that it doesn't look like a sliding picture.
    pub(super) fn resolve_water(&mut self, table: &ShaderTable) {
        if self.surface != Surface::Water {
            return;
        }
        let none = WaterRecipe::default();
        let recipe = table.water.get(&self.shader_name).unwrap_or(&none);
        let is_normal = |s: &Sampler, layer: &WaterLayer| s.slot == layer.slot && s.role == NORMAL;
        let has_file = |layer: &&WaterLayer| self.samplers.iter().any(|s| is_normal(s, layer) && !s.path.is_empty());
        let mut normals = recipe.layers.iter().filter(has_file);
        let (first, second) = (normals.next(), normals.next());

        let params = &self.params;
        if let Some(layer) = first {
            let scale = layer.scale(params);
            if let Some(main) = self.samplers.iter_mut().find(|s| is_normal(s, layer)) {
                main.tiling = [main.tiling[0] * scale[0], main.tiling[1] * scale[1]];
                main.scroll = layer.scroll(params, scale);
                self.surface_type = Some(main.r#type.clone());
            }
        }

        let product = |expression: &Option<String>| expression.as_ref().map_or(0.0, |text| params.product(text));
        let (fade, distance) = (product(&recipe.edge_fade), product(&recipe.edge_distance));
        let mut water = ResolvedWater {
            detail_type: None,
            detail_tiling: [1.0; 2],
            detail_scroll: [0.0; 2],
            detail_bend: [0.0; 2],
            detail_strength: 0.0,
            gloss: match &recipe.gloss {
                Some(gloss) => params.first(gloss, 1.0).clamp(0.0, 1.0).sqrt() * 0.95,
                None => DEFAULT_GLOSS,
            },
            has_volume: !self.samplers.iter().any(|s| names::is_albedo_role(&s.role) && self.has_texture(s)),
            scatter: match &recipe.scatter {
                Some(scatter) => params.vector(Some(scatter)).unwrap_or([0.0; 3]),
                None => DEFAULT_SCATTER,
            },
            absorption: match &recipe.absorption {
                Some(absorption) => params.vector(Some(absorption)).unwrap_or([0.0; 3]),
                None => DEFAULT_ABSORPTION,
            },
            tint: params.tint(recipe.tint.as_deref()),
            edge_fade: if fade > 0.0 {
                fade
            } else if distance > 0.0 {
                1.0 / distance
            } else {
                1.0
            },
        };

        if let Some(layer) = second {
            if let Some(detail) = self.samplers.iter().find(|s| is_normal(s, layer)) {
                let scale = layer.scale(params);
                let bend: [f32; 2] = params.vector(recipe.bend.as_deref()).unwrap_or([0.0; 2]);
                water.detail_type = Some(detail.r#type.clone());
                water.detail_tiling = [detail.tiling[0] * scale[0], detail.tiling[1] * scale[1]];
                water.detail_scroll = layer.scroll(params, scale);
                water.detail_bend = [bend[0] * 0.4 / scale[0], bend[1] * 0.4 / scale[1]];
                water.detail_strength = params.first_of(layer.strength.as_deref(), 1.0);
            }
        } else if let Some(single) = self.surface_type.as_ref().and_then(|name| self.sampler(name)) {
            water.detail_type = Some(single.r#type.clone());
            water.detail_tiling = single.tiling.map(|x| x * 1.37);
            water.detail_scroll = single.scroll.map(|x| x * -0.7 / 1.37);
            water.detail_strength = 0.5;
        }
        self.water = Some(water);
    }
}
