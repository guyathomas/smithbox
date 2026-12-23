//! The snow and the water of the older games' materials, by the params they have. Both start from a height made of three
//! layers of one texture, `g_Bumpmap`.

use serde::Serialize;

use super::{MaterialDefinition, Surface};

/// Snow as DS1R's `FRPG_Snow` and `FRPG_Snow_Lit` draw it (from their disassembly and the constants in the exe).
///
/// The material's own diffuse, specular and normal (`g_Bumpmap_3`) are covered by a plain surface of `g_SnowColor` with a
/// finer normal (`g_Bumpmap_2`), by `sat((alpha * height - bottom) / (top - bottom))`: the vertex alpha, and
/// `g_SnowDiffuseBlendBottomHeight` and `...TopHeight`. The height is the average of g_Bumpmap's RGB at three tilings,
/// weighted and summed. In the game the snow fades out with distance (`gFC_WaterWaveParam.z`), which isn't drawn.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedSnow {
    /// The material's own normal, `g_Bumpmap_3`.
    pub normal_type: Option<String>,
    /// The snow's finer normal, `g_Bumpmap_2`, on the first UV set.
    pub detail_type: Option<String>,
    /// `g_Bumpmap`, the height the cover is found from.
    pub height_type: Option<String>,
    /// `g_SnowTileScale_0` to `_2`.
    pub height_tiling: [f32; 3],
    /// `g_SnowTileBlend_0` to `_2`.
    pub height_blend: [f32; 3],
    /// `g_TexScroll_0` to `_2`, the UV movement each second: u and v of each.
    pub height_scroll: [f32; 6],
    /// `g_SnowColor` as it is stored. The shader raises it to 2.2.
    pub color: [f32; 3],
    /// `g_SnowRoughness`, `g_SnowMetalMask` and `g_SnowDiffuseF0`. The older snow MTDs have none of them.
    pub roughness: f32,
    pub metal: f32,
    pub f0: f32,
    /// The vertex alpha where the cover starts, and what multiplies the alpha above it.
    pub cover_start: f32,
    pub cover_scale: f32,
    /// `g_SnowDetailBumpPower` and `g_SnowDetailBumpTileScale`.
    pub detail_strength: f32,
    pub detail_tiling: f32,
}

/// Water as DS1R's `FRPG_Water_Reflect` and `FRPG_Water_Env` draw it (from their disassembly).
///
/// The waves are the slope of the height, times `g_WaterWaveHeight`. The scene behind takes on `g_WaterColor` by vertex
/// alpha × its alpha, and the reflection (× `g_FresnelColor`, plus the sun's highlight at `g_SpecularPower`) covers it by
/// `g_FresnelScale * (p + g_FresnelBias * (1 - p))`, `p = (1 - N·V)^g_FresnelPow`. All of it is multiplied by the vertex
/// color, and fades in from the edge by `min(alpha, g_WaterFadeBegin) / g_WaterFadeBegin`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedReflectWater {
    /// `g_Bumpmap`, the height of the waves.
    pub height_type: Option<String>,
    /// `g_TileScale_0` to `_2`.
    pub height_tiling: [f32; 3],
    /// `g_TileBlend_0` to `_2`.
    pub height_blend: [f32; 3],
    /// As [`ResolvedSnow::height_scroll`].
    pub height_scroll: [f32; 6],
    /// `g_WaterColor` as it is stored. The shader raises its RGB to 2.2.
    pub color: [f32; 4],
    /// `g_FresnelColor` as it is stored.
    pub fresnel_color: [f32; 3],
    pub fresnel_power: f32,
    pub fresnel_bias: f32,
    pub fresnel_scale: f32,
    pub specular_power: f32,
    pub wave_height: f32,
    pub fade_begin: f32,
}

/// The three tilings (the first value of each), weights and movements of a height.
struct Height {
    tiling: [f32; 3],
    blend: [f32; 3],
    scroll: [f32; 6],
}

impl MaterialDefinition {
    /// For materials with the snow values. The material's own textures are tiled by `g_SnowDiffuseTileScale`, as the
    /// shader's vertex stage scales their UVs.
    pub(super) fn resolve_snow(&mut self) {
        let params = &self.params;
        let Some([r, g, b, ..]) = params.get("g_SnowColor") else {
            return;
        };
        if self.surface != Surface::Standard || !params.contains("g_SnowDiffuseBlendTopHeight") {
            return;
        }
        let start = params.first("g_SnowDiffuseBlendBottomHeight", 0.0);
        let height = params.first("g_SnowDiffuseBlendTopHeight", 1.0) - start;
        let Height { tiling, blend, scroll } = self.layered_height("g_SnowTileScale_", "g_SnowTileBlend_");
        let snow = ResolvedSnow {
            normal_type: self.type_named("g_Bumpmap_3"),
            detail_type: self.type_named("g_Bumpmap_2"),
            height_type: self.type_named("g_Bumpmap"),
            height_tiling: tiling,
            height_blend: blend,
            height_scroll: scroll,
            color: [*r, *g, *b],
            roughness: params.first("g_SnowRoughness", 0.7),
            metal: params.first("g_SnowMetalMask", 0.0),
            f0: params.first("g_SnowDiffuseF0", 0.04),
            cover_start: start,
            // As the exe works it out
            cover_scale: 1.0 / if height < 0.0001 { 0.0001 } else { height },
            detail_strength: params.first("g_SnowDetailBumpPower", 1.0),
            detail_tiling: params.first("g_SnowDetailBumpTileScale", 1.0),
        };

        let tiling = params.first("g_SnowDiffuseTileScale", 1.0);
        if tiling > 0.0 && tiling != 1.0 {
            for sampler in &mut self.samplers {
                let name = Some(&sampler.r#type);
                if name != snow.detail_type.as_ref() && name != snow.height_type.as_ref() {
                    sampler.tiling = sampler.tiling.map(|x| x * tiling);
                }
            }
        }
        self.snow = Some(snow);
        self.surface = Surface::Snow;
    }

    /// For materials with the older games' water values.
    pub(super) fn resolve_reflect_water(&mut self) {
        let params = &self.params;
        let (Some([r, g, b, a, ..]), Some([fresnel_r, fresnel_g, fresnel_b, ..])) =
            (params.get("g_WaterColor"), params.get("g_FresnelColor"))
        else {
            return;
        };
        if self.surface != Surface::Standard || !params.contains("g_WaterWaveHeight") {
            return;
        }
        let Height { tiling, blend, scroll } = self.layered_height("g_TileScale_", "g_TileBlend_");
        self.reflect_water = Some(ResolvedReflectWater {
            height_type: self.type_named("g_Bumpmap"),
            height_tiling: tiling,
            height_blend: blend,
            height_scroll: scroll,
            color: [*r, *g, *b, *a],
            fresnel_color: [*fresnel_r, *fresnel_g, *fresnel_b],
            fresnel_power: params.first("g_FresnelPow", 5.0),
            fresnel_bias: params.first("g_FresnelBias", 0.0),
            fresnel_scale: params.first("g_FresnelScale", 1.0),
            specular_power: params.first("g_SpecularPower", 100.0),
            wave_height: params.first("g_WaterWaveHeight", 1.0),
            fade_begin: params.first("g_WaterFadeBegin", 1.0),
        });
        self.surface = Surface::ReflectWater;
    }

    fn type_named(&self, name: &str) -> Option<String> {
        let mut types = self.samplers.iter().map(|sampler| &sampler.r#type);
        types.find(|r#type| r#type.eq_ignore_ascii_case(name)).cloned()
    }

    fn layered_height(&self, tiling: &str, blend: &str) -> Height {
        let mut height = Height { tiling: [1.0; 3], blend: [0.0; 3], scroll: [0.0; 6] };
        for i in 0..3 {
            height.tiling[i] = self.params.first(&format!("{tiling}{i}"), 1.0);
            height.blend[i] = self.params.first(&format!("{blend}{i}"), 0.0);
            if let Some([u, v, ..]) = self.params.get(&format!("g_TexScroll_{i}")) {
                height.scroll[i * 2] = *u;
                height.scroll[i * 2 + 1] = *v;
            }
        }
        height
    }
}
