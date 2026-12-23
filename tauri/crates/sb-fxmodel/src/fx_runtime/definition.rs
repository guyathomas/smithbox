use super::{
    FxBillboardDef, FxForceDef, FxGpuParticleDef, FxLensFlareDef, FxLightDef, FxLightShaftDef, FxLineDef, FxModelDef,
    FxStateLogic, FxTracerDef, FxValue,
};
use crate::fx_model::ItemId;
use crate::numerics::Vector3;
use indexmap::IndexMap;
use std::sync::Arc;

/// An effect reduced to what the simulation and the renderers need. It is made once and never changed.
#[derive(Debug, Clone)]
pub struct FxEffectDef {
    pub id: i32,
    pub states: FxStateLogic,
    pub root: Arc<FxNodeDef>,
    /// How many actions were left out because they don't fit the schema's layout. Those of a node count for each config.
    pub untyped_actions: usize,
    /// What an effect of an older format has that can't be shown, and how often.
    pub unmapped: IndexMap<String, usize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxNodeKind {
    Root,
    Proxy,
    LevelsOfDetail,
    Basic,
    NodeEmitter,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Default)]
pub struct FxNodeDef {
    /// The node of the file it comes from.
    pub source: Option<ItemId>,
    pub kind: FxNodeKind,
    pub children: Vec<Arc<FxNodeDef>>,
    pub configs: Vec<FxConfigDef>,
    /// The index of the config for each state. Without it, all states use the first.
    pub state_map: Option<Vec<i32>>,
    /// What a proxy starts.
    pub proxy: Option<FxProxyTarget>,
}

#[derive(Debug, Clone)]
pub enum FxProxyTarget {
    /// Another file's effect. None if it is negative.
    Effect(i32),
    /// An effect that is part of this one, such as a root of an FXR1 effect with several.
    Inline(Arc<FxEffectDef>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxEmitterKind {
    #[default]
    None,
    OneTime,
    Periodic,
    EqualDistance,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxShapeKind {
    #[default]
    Point,
    Disk,
    Rectangle,
    Sphere,
    Box,
    Cylinder,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxSpreadKind {
    #[default]
    None,
    Circular,
    Elliptical,
    Rectangular,
}

/// How a node or its particles move by themselves or with the forces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxMoveKind {
    #[default]
    None,
    Speed,
    Acceleration,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxTerminationKind {
    /// Particles live on to their end.
    #[default]
    Simulate,
    Fade,
    Instant,
}

/// Degrees per second around an axis.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FxAxisSpeed {
    pub speed: Option<FxValue>,
    pub multiplier: Option<FxValue>,
}

/// How a node behaves in a state. A value that is None has the default that its use has.
#[derive(Debug, Clone)]
pub struct FxConfigDef {
    /// The config of the file it comes from.
    pub source: Option<ItemId>,

    /// Seconds, or negative if it doesn't end by itself.
    pub duration: Option<FxValue>,
    pub delay: f32,
    /// 0 stays where the parent was at first, 3 and 4 only follow its position, others follow it.
    pub attachment: i32,
    /// The distances at which each child but the first starts to be shown.
    pub lod_thresholds: Option<[i32; 5]>,

    pub offset: Vector3,
    /// Degrees.
    pub rotation: Vector3,
    pub offset_variance: Vector3,
    pub rotation_variance: Vector3,

    pub node_move: FxMoveKind,
    pub node_speed_z: Option<FxValue>,
    pub node_speed_multiplier_z: Option<FxValue>,
    pub node_acceleration_z: Option<FxValue>,
    pub node_acceleration_multiplier_z: Option<FxValue>,
    pub node_acceleration_y: Option<FxValue>,
    pub node_translation: Option<FxValue>,
    pub node_spin: [FxAxisSpeed; 3],

    pub emitter: FxEmitterKind,
    pub interval: Option<FxValue>,
    pub per_emission: Option<FxValue>,
    pub total_emissions: Option<FxValue>,
    pub max_concurrent: Option<FxValue>,
    pub threshold: Option<FxValue>,
    /// When a periodic emitter stops, unless it is negative. Only the older formats have it.
    pub emission_time: Option<FxValue>,
    /// How likely each child is to be the one that is emitted. Without it, all are.
    pub select_weights: Option<Vec<i32>>,

    pub shape: FxShapeKind,
    pub shape_radius: Option<FxValue>,
    pub shape_size_x: Option<FxValue>,
    pub shape_size_y: Option<FxValue>,
    pub shape_size_z: Option<FxValue>,
    pub shape_height: Option<FxValue>,
    pub shape_distribution: Option<FxValue>,
    /// 1 is up, 2 down and 3 north in the world, 4 to 6 the same in the node. 0 is the shape's own direction.
    pub direction: i32,
    pub emit_inside: bool,
    pub cylinder_y_axis: bool,

    pub spread: FxSpreadKind,
    pub spread_angle: Option<FxValue>,
    pub spread_angle_x: Option<FxValue>,
    pub spread_angle_y: Option<FxValue>,
    pub spread_distribution: Option<FxValue>,

    /// Seconds, or negative if they last as long as the node.
    pub particle_duration: Option<FxValue>,
    /// 0 stays where it was emitted, others move with the node.
    pub particle_attachment: i32,
    pub particle_speed: Option<FxValue>,
    pub particle_scale_x: Option<FxValue>,
    pub particle_scale_y: Option<FxValue>,
    pub particle_scale_z: Option<FxValue>,
    pub particle_color: Option<FxValue>,
    pub uniform_scale: bool,

    pub particle_move: FxMoveKind,
    pub particle_gravity: Option<FxValue>,
    pub particle_move_speed: Option<FxValue>,
    pub particle_move_speed_multiplier: Option<FxValue>,
    pub particle_acceleration: Option<FxValue>,
    pub particle_acceleration_multiplier: Option<FxValue>,
    /// How much of the node's movement carries particles that aren't attached to it: 0 is nothing, 1 all.
    pub particle_follow_factor: Option<FxValue>,
    pub particle_follow_rotation: bool,

    pub node_force_move: FxMoveKind,
    pub node_force_value: Option<FxValue>,
    pub node_force_multiplier: Option<FxValue>,
    pub particle_force_move: FxMoveKind,
    pub particle_force_value: Option<FxValue>,
    pub particle_force_multiplier: Option<FxValue>,

    pub termination: FxTerminationKind,
    pub fade_duration: Option<FxValue>,

    /// A basic node emits particles only if it has one.
    pub appearances: Vec<FxAppearanceDef>,
}

/// What each particle of a node looks like or does.
#[derive(Debug, Clone)]
pub struct FxAppearanceDef {
    /// The action of the file it comes from.
    pub source: Option<ItemId>,
    pub name: String,
    pub is_particle: bool,
    pub content: FxAppearance,
}

#[derive(Debug, Clone, Default)]
pub enum FxAppearance {
    /// Something that isn't shown.
    #[default]
    None,
    Billboard(Box<FxBillboardDef>),
    Tracer(Box<FxTracerDef>),
    Line(Box<FxLineDef>),
    Model(Box<FxModelDef>),
    Light(Box<FxLightDef>),
    Force(Arc<FxForceDef>),
    LensFlare(Box<FxLensFlareDef>),
    LightShaft(Box<FxLightShaftDef>),
    /// These have particles of their own, beside those of the node.
    GpuParticles(Arc<FxGpuParticleDef>),
}

impl FxNodeDef {
    /// The config that the node uses in a state. A state that isn't in the map has that of state 0.
    pub fn config_for(&self, state: i32) -> Option<usize> {
        config_index(self.state_map.as_deref(), self.configs.len(), state)
    }
}

/// The index of the config that a node uses in a state, from its map of states to configs.
pub fn config_index(state_map: Option<&[i32]>, configs: usize, state: i32) -> Option<usize> {
    let index = match state_map {
        Some([first, ..]) if state < 0 => *first,
        Some(map @ [first, ..]) => *map.get(state as usize).unwrap_or(first),
        _ => 0,
    };
    usize::try_from(index).ok().filter(|&index| index < configs)
}

impl FxConfigDef {
    /// The first tracer, which says how the particles leave a trail.
    pub fn tracer(&self) -> Option<&FxTracerDef> {
        self.appearances.iter().find_map(|appearance| match &appearance.content {
            FxAppearance::Tracer(tracer) => Some(&**tracer),
            _ => None,
        })
    }

    pub fn forces(&self) -> impl Iterator<Item = &Arc<FxForceDef>> {
        self.appearances.iter().filter_map(|appearance| match &appearance.content {
            FxAppearance::Force(force) => Some(force),
            _ => None,
        })
    }
}

impl Default for FxConfigDef {
    fn default() -> Self {
        Self {
            source: None,
            duration: Some(FxValue::constant(&[-1.0])),
            delay: 0.0,
            attachment: 1,
            lod_thresholds: None,
            offset: Vector3::ZERO,
            rotation: Vector3::ZERO,
            offset_variance: Vector3::ZERO,
            rotation_variance: Vector3::ZERO,
            node_move: FxMoveKind::None,
            node_speed_z: None,
            node_speed_multiplier_z: None,
            node_acceleration_z: None,
            node_acceleration_multiplier_z: None,
            node_acceleration_y: None,
            node_translation: None,
            node_spin: Default::default(),
            emitter: FxEmitterKind::None,
            interval: None,
            per_emission: None,
            total_emissions: None,
            max_concurrent: None,
            threshold: None,
            emission_time: None,
            select_weights: None,
            shape: FxShapeKind::Point,
            shape_radius: None,
            shape_size_x: None,
            shape_size_y: None,
            shape_size_z: None,
            shape_height: None,
            shape_distribution: None,
            direction: 0,
            emit_inside: false,
            cylinder_y_axis: false,
            spread: FxSpreadKind::None,
            spread_angle: None,
            spread_angle_x: None,
            spread_angle_y: None,
            spread_distribution: None,
            particle_duration: Some(FxValue::constant(&[-1.0])),
            particle_attachment: 1,
            particle_speed: None,
            particle_scale_x: None,
            particle_scale_y: None,
            particle_scale_z: None,
            particle_color: None,
            uniform_scale: false,
            particle_move: FxMoveKind::None,
            particle_gravity: None,
            particle_move_speed: None,
            particle_move_speed_multiplier: None,
            particle_acceleration: None,
            particle_acceleration_multiplier: None,
            particle_follow_factor: None,
            particle_follow_rotation: true,
            node_force_move: FxMoveKind::None,
            node_force_value: None,
            node_force_multiplier: None,
            particle_force_move: FxMoveKind::None,
            particle_force_value: None,
            particle_force_multiplier: None,
            termination: FxTerminationKind::Simulate,
            fade_duration: None,
            appearances: Vec::new(),
        }
    }
}
