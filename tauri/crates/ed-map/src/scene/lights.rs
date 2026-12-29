//! Collect the visible lights near this particular camera. A render capture may use a
//! different eye from the live viewport. Selected BTL lights always take priority.
use crate::session::{EntityData, FileKind, OpenMap};
use sb_assets::{Light, LightType};
use sb_contract::ProjectType;
use sb_io::{Color, Matrix4x4, Vector3};
use sb_render::lighting::{MapLight, MapLightTable};
use sb_render::scene_pipeline::{Features, LightKind, MapLighting, SceneLight, TableRange};
use sb_settings::ViewportSettings;

#[derive(Clone, Copy)]
enum Source {
    Btl { distance: f32, primary: bool },
    Lantern,
}

#[derive(Clone, Copy)]
pub(super) struct Lamp {
    source: Source,
    pub light: MapLight,
    selected: bool,
}

fn linear(color: Color, power: f32) -> Vector3 {
    let apply = |c: u8| (c as f32 / 255.0).powf(power);
    Vector3::new(apply(color.r), apply(color.g), apply(color.b))
}

/// A map without a _0000 file uses all of its variants.
pub(super) fn primary(map: &OpenMap) -> Option<u32> {
    map.files()
        .iter()
        .filter(|f| f.kind == FileKind::BTL)
        .filter_map(|f| f.node)
        .find(|&id| matches!(map.entity(id).map(|e|e.data()),Ok(EntityData::File(name)) if name.ends_with("_0000")))
}

impl Lamp {
    pub fn btl(game: ProjectType, light: &Light, world: &Matrix4x4, primary: bool) -> Self {
        let kind = match light.r#type {
            LightType::Spot => LightKind::Spot,
            LightType::Directional => LightKind::Directional,
            _ => LightKind::Point,
        };
        let gamma = if game == ProjectType::BB { 2.0 } else { 2.2 };
        let vertical = if light.vertical_fov == 0.0 { light.horizontal_fov } else { light.vertical_fov };
        let horizontal = if light.horizontal_fov == 0.0 { vertical } else { light.horizontal_fov };
        let source = SceneLight {
            kind,
            position: world.translation(),
            direction: Vector3::UNIT_Z.transform_normal(world),
            color: linear(light.diffuse_color, gamma),
            intensity: light.diffuse_power,
            range: light.radius,
            fade_across_range: true,
            inner_cone_angle: vertical * 0.5 * 0.75,
            outer_cone_angle: vertical * 0.5,
            ..Default::default()
        };
        Self {
            source: Source::Btl { distance: light.view_distance, primary },
            light: MapLight {
                light: source,
                horizontal_axis: Vector3::UNIT_X.transform_normal(world),
                horizontal_cone_angle: Some(horizontal * 0.5),
                specular_color: Some(linear(light.specular_color, gamma)),
                specular_intensity: Some(light.specular_power),
            },
            selected: false,
        }
    }

    /// The wall lantern in Bloodborne carries a point light outside the BTL.
    pub fn lantern(world: &Matrix4x4) -> Self {
        let color = Vector3::new(0.57, 0.37, 0.21);
        Self {
            source: Source::Lantern,
            light: MapLight {
                specular_color: Some(color * 0.5),
                specular_intensity: Some(1.0),
                ..SceneLight { position: world.translation(), color, range: 6.0, ..Default::default() }.into()
            },
            selected: false,
        }
    }

    pub fn point(light: SceneLight, position: Vector3, selected: bool) -> Self {
        Self {
            source: Source::Btl { distance: 0., primary: true },
            light: SceneLight { position, ..light }.into(),
            selected,
        }
    }

    pub fn visible(mut self, primary_only: bool, selected: bool) -> Option<Self> {
        if let Source::Btl { primary, .. } = self.source {
            if primary_only && !primary {
                return None;
            }
            self.selected = selected;
        }
        Some(self)
    }

    fn rank(&self, eye: Vector3, settings: &ViewportSettings) -> Option<f32> {
        if self.selected {
            return Some(-1.0);
        }
        let d = (eye - self.light.light.position).length();
        let radius = settings.Viewport_BTL_Light_Radius.max(0.);
        let under_limit = match self.source {
            Source::Lantern => radius == 0. || d <= radius,
            Source::Btl { distance, .. } => {
                settings.Viewport_BTL_Lights_Near_Camera
                    && d <= radius
                    && (!settings.Viewport_BTL_Light_Use_Enable_Distance || distance <= 0.0 || d <= distance)
            }
        };
        under_limit.then_some(d)
    }
}

fn collect(lights: &[Lamp], eye: Vector3, settings: &ViewportSettings, intensity: f32) -> (usize, Vec<MapLight>) {
    let mut found: Vec<_> = lights.iter().filter_map(|lamp| Some((lamp.rank(eye, settings)?, lamp.light))).collect();
    let count = found.len();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let limit = settings.Viewport_BTL_Light_Max_Count.clamp(0, MapLightTable::CAPACITY as i32);
    let result = found
        .into_iter()
        .take(limit as usize)
        .map(|(_, mut light)| {
            light.light.intensity *= intensity;
            light.specular_intensity = light.specular_intensity.map(|i| i * intensity);
            light
        })
        .collect();
    (count, result)
}

pub(super) fn upload(
    table: &MapLightTable,
    lights: &[Lamp],
    eye: Vector3,
    features: Features,
    settings: &ViewportSettings,
    lighting: Option<&MapLighting>,
) -> (usize, TableRange) {
    if !features.is_game {
        return (0, TableRange::default());
    }
    let scale = lighting.filter(|_| !features.map_lights_only).map_or(settings.Viewport_Light_Intensity_Scale, |m| {
        m.exposure * settings.Viewport_Map_Lighting_Exposure_Scale
    });
    let (count, selected) = collect(lights, eye, settings, scale);
    table.write(&selected.iter().map(MapLight::record).collect::<Vec<_>>());
    (count, table.range())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(x: f32, max: f32, primary: bool) -> Lamp {
        let light = Light {
            r#type: LightType::Spot,
            horizontal_fov: 90.0,
            vertical_fov: 45.0,
            view_distance: max,
            diffuse_color: Color::from_argb(255, 128, 255, 0),
            diffuse_power: 1.5,
            specular_power: 0.25,
            ..Default::default()
        };
        let mut source = Lamp::btl(ProjectType::BB, &light, &Matrix4x4::IDENTITY, primary);
        source.light.light.position.x = x;
        source
    }

    #[test]
    fn bloodborne_spots_square_the_btl_color_and_have_two_half_angles() {
        let lamp = sample(0., 0., true).light;
        assert_eq!(lamp.light.color, Vector3::new((128f32 / 255.).powf(2.0), 1., 0.));
        assert_eq!(lamp.horizontal_cone_angle, Some(45.));
        assert_eq!(lamp.light.outer_cone_angle, 22.5);
        assert_eq!(lamp.light.inner_cone_angle, 16.875);
        assert_eq!(lamp.light.full_strength_range, 0.);
    }

    #[test]
    fn selection_beats_distance_and_the_btl_cutoff_but_not_a_hidden_variant() {
        let mut settings = ViewportSettings { Viewport_BTL_Light_Max_Count: 2, ..Default::default() };
        let hidden = sample(20., 0., false);
        assert!(hidden.visible(true, true).is_none());
        let lights = [
            sample(5., 0., true),
            sample(2., 1., true),
            sample(4., 0., true),
            sample(300., 1., true).visible(true, true).unwrap(),
        ];
        let (count, result) = collect(&lights, Vector3::ZERO, &settings, 2.);
        assert_eq!(count, 3);
        assert_eq!(result.iter().map(|m| m.light.position.x).collect::<Vec<_>>(), vec![300., 4.]);
        assert_eq!(result[0].light.intensity, 3.);
        assert_eq!(result[0].specular_intensity, Some(0.5));
        settings.Viewport_BTL_Lights_Near_Camera = false;
        assert_eq!(collect(&lights, Vector3::ZERO, &settings, 2.).0, 1);
    }
}
