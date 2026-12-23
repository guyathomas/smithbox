use crate::{NULL_AREA, WALKABLE_AREA};
use sb_io::Vector3;

/// The settings of a mesh in metres and degrees: the arguments of `RcConfig`'s constructor, less the detail mesh's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub cell_size: f32,
    pub cell_height: f32,
    pub agent_max_slope: f32,
    pub agent_height: f32,
    pub agent_radius: f32,
    pub agent_max_climb: f32,
    /// The side of the smallest region that is kept, in cells.
    pub region_min_size: i32,
    /// The side of the largest region that is merged into others, in cells.
    pub region_merge_size: i32,
    pub edge_max_len: f32,
    pub edge_max_error: f32,
    pub verts_per_poly: i32,
}

/// `RcConfig`: the settings in cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub cs: f32,
    pub ch: f32,
    pub walkable_slope_angle: f32,
    pub walkable_height: i32,
    pub walkable_climb: i32,
    pub walkable_radius: i32,
    pub max_edge_len: i32,
    pub max_simplification_error: f32,
    pub min_region_area: i32,
    pub merge_region_area: i32,
    pub max_verts_per_poly: i32,
    pub walkable_area_mod: AreaModification,
    pub filter_low_hanging_obstacles: bool,
    pub filter_ledge_spans: bool,
    pub filter_walkable_low_height_spans: bool,
}

impl Config {
    pub fn new(settings: &Settings) -> Self {
        let Settings { cell_size: cs, cell_height: ch, .. } = *settings;
        // The C# turns the sizes into square metres and back, which can lose a cell to rounding
        let area = |size: i32| {
            let world = size.wrapping_mul(size) as f32 * cs * cs;
            (world / (cs * cs)).round_ties_even() as i32
        };
        Self {
            cs,
            ch,
            walkable_slope_angle: settings.agent_max_slope,
            walkable_height: (settings.agent_height / ch).ceil() as i32,
            walkable_climb: (settings.agent_max_climb / ch).floor() as i32,
            walkable_radius: (settings.agent_radius / cs).ceil() as i32,
            max_edge_len: (settings.edge_max_len / cs) as i32,
            max_simplification_error: settings.edge_max_error,
            min_region_area: area(settings.region_min_size),
            merge_region_area: area(settings.region_merge_size),
            max_verts_per_poly: settings.verts_per_poly,
            walkable_area_mod: AreaModification::WALKABLE,
            filter_low_hanging_obstacles: true,
            filter_ledge_spans: true,
            filter_walkable_low_height_spans: true,
        }
    }
}

/// Sets the bits of `mask` in an area to those of `value`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaModification {
    pub value: i32,
    pub mask: i32,
}

impl AreaModification {
    pub const NULL: Self = Self::new(NULL_AREA);
    pub const WALKABLE: Self = Self::new(WALKABLE_AREA);

    pub const fn new(value: i32) -> Self {
        Self { value, mask: 63 }
    }

    pub const fn apply(self, area: i32) -> i32 {
        (self.value & self.mask) | (area & !self.mask)
    }
}

/// An upright prism whose inside gets another area. Only X and Z of its outline count.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvexVolume {
    pub verts: Vec<Vector3>,
    pub hmin: f32,
    pub hmax: f32,
    pub area_mod: AreaModification,
}
