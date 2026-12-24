use sb_contract::ProjectType;
use sb_settings::ViewportSettings;

use super::LightingProfile;

/// `Viewport_Render_Mode`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    /// Lit by the viewport's sun and the environment alone, whatever the settings of the lighting say
    Editor,
    /// Lit as those settings say
    Game,
}

impl RenderMode {
    pub fn of(settings: &ViewportSettings) -> Self {
        if settings.Viewport_Render_Mode == 1 {
            Self::Game
        } else {
            Self::Editor
        }
    }
}

/// What a frame is drawn with. All ask here, and not the settings on their own, so that Editor mode leaves everything out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    pub is_game: bool,
    /// Game mode with the lights of the map alone, see [`LightingProfile::map_lights_only`]: no lighting of the map, light
    /// volumes, shadows, fog or effects
    pub map_lights_only: bool,
    /// The effects over the whole picture
    pub post_effects: bool,
}

impl Features {
    /// `is_map_editor`: only its viewports are reduced to the lights of the map
    pub fn new(settings: &ViewportSettings, game: ProjectType, is_map_editor: bool) -> Self {
        let is_game = RenderMode::of(settings) == RenderMode::Game;
        let map_lights_only = is_game && is_map_editor && LightingProfile::of(game).map_lights_only;
        let post_effects = is_game && settings.Viewport_Post_Effects && !map_lights_only;
        Self { is_game, map_lights_only, post_effects }
    }

    /// Whether the light of the map, its volumes and shadows are there
    pub fn has_full_lighting(&self) -> bool {
        self.is_game && !self.map_lights_only
    }
}
