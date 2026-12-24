use sb_contract::ProjectType;

/// Games that shade their models in the same way. Shaders know them by these numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenderFamily {
    /// Demon's Souls and Dark Souls: Phong
    Legacy,
    /// Dark Souls: Remastered and Dark Souls II: GGX, with the gloss in the specular texture
    Transitional,
    /// From Dark Souls 3 on
    Modern,
}

/// How the models of a game are drawn, and what their formats give. This is the one place that asks which game it is. How
/// its maps are lit is in [`LightingProfile`](super::LightingProfile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderProfile {
    pub game: ProjectType,
    pub family: RenderFamily,
    /// Its models are FLVER0
    pub is_flver0: bool,
    /// Its FLVERs can be read straight into buffers, without the model of a file in between
    pub has_optimized_flver_load: bool,
    /// Its materials are MATBINs, not MTDs
    pub has_matbins: bool,
    /// The path of a texture in a MATBIN goes before that in the FLVER
    pub has_matbin_texture_paths: bool,
    /// Materials with a metallic texture, or without a specular one, are shaded as metal
    pub is_metallic: bool,
    /// Its textures are in the containers of Demon's Souls, and its map pieces have a `g_Lightmap`
    pub has_des_materials: bool,
    /// `g_LightingType` of an MTD says that a model is lit by the model lights
    pub has_material_lighting_type: bool,
    /// SpeedTree models have a layout of their own
    pub has_speed_tree_vertices: bool,
    /// The alpha of the vertices of an opaque material with one layer is its opacity
    pub has_vertex_alpha_opacity: bool,
}

impl RenderProfile {
    /// An unknown game, or `Undefined` for no project, is drawn as a modern one with MTDs
    pub fn of(game: ProjectType) -> Self {
        use ProjectType::*;
        let has_matbins = matches!(game, ER | AC6 | NR | DB_NT | DB);
        Self {
            game,
            family: match game {
                DES | DS1 => RenderFamily::Legacy,
                DS1R | DS2 | DS2S => RenderFamily::Transitional,
                _ => RenderFamily::Modern,
            },
            is_flver0: game == DES,
            has_optimized_flver_load: !matches!(game, DS1 | DS1R | NR),
            has_matbins,
            has_matbin_texture_paths: matches!(game, DB_NT | DB),
            is_metallic: has_matbins,
            has_des_materials: game == DES,
            has_material_lighting_type: game == DES,
            has_speed_tree_vertices: matches!(game, ER | NR),
            has_vertex_alpha_opacity: game == DS3,
        }
    }

    /// The specular texture holds the gloss, which shaders then read as roughness
    pub fn has_gloss_in_specular(&self) -> bool {
        self.family == RenderFamily::Transitional
    }
}
