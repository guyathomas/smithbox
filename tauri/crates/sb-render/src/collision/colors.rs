use sb_contract::ProjectType;
use sb_settings::{Vector3 as Color, ViewportSettings};

/// By what kind of collision it is, which the first letter of a file of a map says
pub(super) fn collision_color(
    settings: &ViewportSettings,
    file_name: &str,
    container: &str,
    connects_maps: bool,
) -> Color {
    if connects_maps {
        return settings.Viewport_Connect_Collision_Color;
    }
    // Of assets
    if container.to_ascii_lowercase().contains(".geomhkxbnd") {
        return settings.Viewport_Collision_Color;
    }
    match file_name.as_bytes().first() {
        Some(b'h' | b'H') => settings.Viewport_High_Collision_Color,
        Some(b'f' | b'F') => settings.Viewport_FallProtection_Collision_Color,
        _ => settings.Viewport_Collision_Color,
    }
}

/// Whether the player collides with a part of this hit filter
pub fn is_player_hit_filter(game: ProjectType, hit_filter: i32) -> bool {
    match game {
        // Theirs have names, and this is `Map`
        ProjectType::DS2 | ProjectType::DS2S => hit_filter == 100,
        _ => hit_filter == 8,
    }
}

/// The name of a hit filter in `Viewport_Collision_Hit_Filter_Colors`. The same number is something else in another game.
fn key(game: ProjectType, hit_filter: i32) -> String {
    format!("{game}_{hit_filter}")
}

/// The [`collision_color`](crate::mesh_proxies::MeshLook::collision_color) of a part of a map with this hit filter, `None` if
/// collision isn't coloured by that
pub fn hit_filter_color(settings: &ViewportSettings, game: ProjectType, hit_filter: i32) -> Option<[f32; 4]> {
    if !settings.Viewport_Collision_Color_By_Hit_Filter {
        return None;
    }
    let chosen = settings.Viewport_Collision_Hit_Filter_Colors.get(&key(game, hit_filter));
    let chosen = chosen.map(|color| [color.x, color.y, color.z, color.w]);
    Some(chosen.unwrap_or_else(|| default_hit_filter_color(settings, game, hit_filter)))
}

/// What a hit filter looks like until someone chooses a colour. What the player collides with looks as collision always does, and
/// the others go around the colour wheel by the golden angle, so that numbers next to each other look different.
pub fn default_hit_filter_color(settings: &ViewportSettings, game: ProjectType, hit_filter: i32) -> [f32; 4] {
    let [r, g, b] = if is_player_hit_filter(game, hit_filter) {
        let color = settings.Viewport_Collision_Color;
        [color.x, color.y, color.z].map(|v| v / 255.0)
    } else {
        bright_color((hit_filter as f32 * 137.508) % 360.0 / 360.0)
    };
    [r, g, b, 1.0]
}

/// A hue as a light colour
fn bright_color(hue: f32) -> [f32; 3] {
    const SATURATION: f32 = 0.65;
    let part = hue * 6.0 - (hue * 6.0).floor();
    let (low, down, up) = (1.0 - SATURATION, 1.0 - part * SATURATION, 1.0 - (1.0 - part) * SATURATION);
    match (hue * 6.0) as i32 % 6 {
        0 => [1.0, up, low],
        1 => [down, 1.0, low],
        2 => [low, 1.0, up],
        3 => [low, down, 1.0],
        4 => [up, low, 1.0],
        _ => [1.0, low, down],
    }
}

/// Whether collision has to be blended, for
/// [`MeshOptions::see_through_collision`](crate::mesh_proxies::MeshOptions::see_through_collision)
pub fn is_see_through(settings: &ViewportSettings, game: ProjectType) -> bool {
    let prefix = format!("{game}_");
    let mut chosen = settings.Viewport_Collision_Hit_Filter_Colors.iter();
    settings.Viewport_Collision_Opacity < 1.0
        || (settings.Viewport_Collision_Color_By_Hit_Filter
            && chosen.any(|(key, color)| color.w < 1.0 && key.starts_with(&prefix)))
}
