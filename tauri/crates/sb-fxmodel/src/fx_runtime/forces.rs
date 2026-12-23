use super::read::Values;
use super::FxValue;
use crate::numerics::{max, normalize_or_z, transform, transform_normal};
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FxForceKind {
    /// Along the node's Z axis.
    Wind,
    /// To the node, or away from it if it is negative.
    Gravity,
    Turbulence,
    /// No forces act inside.
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FxForceShape {
    Boundless,
    Sphere {
        radius: f32,
    },
    Box {
        size: Vector3,
    },
    Cylinder {
        height: f32,
        radius: f32,
    },
    /// Stands on the node, unlike the others, which have it in the middle.
    SquarePrism {
        height: f32,
        apothem: f32,
    },
}

/// A force that acts in a volume around each particle of its config.
#[derive(Debug, Clone, PartialEq)]
pub struct FxForceDef {
    pub kind: FxForceKind,
    pub shape: FxForceShape,
    pub force: Option<FxValue>,
    pub force_multiplier: f32,
    /// The force is also multiplied by a number that wanders between these.
    pub random_min: f32,
    pub random_max: f32,
    pub noise_offset: [Option<FxValue>; 3],
    pub noise_scale: f32,
    /// How far a turbulence reaches, if it fades out.
    pub soft_radius: Option<f32>,
}

/// A force where it is now.
#[derive(Debug, Clone)]
pub struct FxForceVolume {
    pub def: Arc<FxForceDef>,
    pub world: Matrix4x4,
    pub inverse: Matrix4x4,
    pub strength: f32,
    pub noise_offset: Vector3,
}

/// The forces that act in an effect and in those that its proxies start.
#[derive(Debug, Clone)]
pub struct FxForceField {
    /// Those of the effect. They are gathered at the start of each update.
    pub volumes: Vec<FxForceVolume>,
    /// A wind that blows everywhere, for the weather of the game.
    pub wind: Vector3,
    /// Whether the effect's own forces act.
    pub use_volumes: bool,
}

impl FxForceDef {
    /// None if the action isn't a force that can be simulated.
    pub(super) fn read(values: &Values, name: &str) -> Option<Self> {
        let kind = match values.view.action.r#type {
            10300 => FxForceKind::Wind,
            10301 => FxForceKind::Gravity,
            10303 => FxForceKind::Turbulence,
            _ if name == "CancelForce" => FxForceKind::Cancel,
            _ => return None,
        };
        let shape = match values.int("shape", 1).clamp(0, 4) {
            0 => FxForceShape::Boundless,
            1 => FxForceShape::Sphere { radius: values.float("sphereRadius", 10.0) },
            2 => FxForceShape::Box { size: values.vector3("boxSize") },
            3 => FxForceShape::Cylinder {
                height: values.float("cylinderHeight", 10.0),
                radius: values.float("cylinderRadius", 10.0),
            },
            _ => FxForceShape::SquarePrism {
                height: values.float("squarePrismHeight", 10.0),
                apothem: values.float("squarePrismApothem", 10.0),
            },
        };
        let soft_radius = values.float("softRadius", 1.0);
        Some(Self {
            kind,
            shape,
            force: values.property("force"),
            force_multiplier: values.float("forceMultiplier", 1.0),
            random_min: values.float("forceRandomMultiplierMin", 1.0),
            random_max: values.float("forceRandomMultiplierMax", 1.0),
            noise_offset: ["noiseOffsetX", "noiseOffsetY", "noiseOffsetZ"].map(|name| values.property(name)),
            noise_scale: values.float("noiseScale", 1.0),
            soft_radius: values.bool("enableSoftRadius", false).then_some(soft_radius),
        })
    }
}

impl Default for FxForceDef {
    fn default() -> Self {
        Self {
            kind: FxForceKind::Wind,
            shape: FxForceShape::Boundless,
            force: None,
            force_multiplier: 1.0,
            random_min: 1.0,
            random_max: 1.0,
            noise_offset: [const { None }; 3],
            noise_scale: 1.0,
            soft_radius: None,
        }
    }
}

impl FxForceShape {
    /// Whether a point in the volume's own space is inside.
    pub fn contains(&self, p: Vector3) -> bool {
        match *self {
            Self::Boundless => true,
            Self::Sphere { radius } => p.length_squared() <= radius * radius,
            Self::Box { size } => p.x.abs() <= size.x / 2.0 && p.y.abs() <= size.y / 2.0 && p.z.abs() <= size.z / 2.0,
            Self::Cylinder { height, radius } => p.y.abs() <= height / 2.0 && p.x * p.x + p.z * p.z <= radius * radius,
            Self::SquarePrism { height, apothem } => {
                p.y >= 0.0 && p.y <= height && p.x.abs() <= apothem && p.z.abs() <= apothem
            }
        }
    }
}

impl Default for FxForceField {
    fn default() -> Self {
        Self { volumes: Vec::new(), wind: Vector3::ZERO, use_volumes: true }
    }
}

impl FxForceField {
    pub fn is_empty(&self) -> bool {
        self.wind == Vector3::ZERO && self.volumes.is_empty()
    }

    /// The force at a position in the world: the sum of all that reach it.
    pub fn at(&self, position: Vector3) -> Vector3 {
        let mut sum = self.wind;
        for volume in &self.volumes {
            let local = transform(position, &volume.inverse);
            if !volume.def.shape.contains(local) {
                continue;
            }
            sum += match volume.def.kind {
                FxForceKind::Cancel => return Vector3::ZERO,
                FxForceKind::Wind => normalize_or_z(transform_normal(Vector3::UNIT_Z, &volume.world)) * volume.strength,
                FxForceKind::Gravity => volume.gravity(position),
                FxForceKind::Turbulence => volume.turbulence(local),
            };
        }
        sum
    }
}

impl FxForceVolume {
    fn gravity(&self, position: Vector3) -> Vector3 {
        let to = self.world.translation() - position;
        let distance = to.length();
        if distance > 1e-4 {
            to / distance * self.strength
        } else {
            Vector3::ZERO
        }
    }

    fn turbulence(&self, local: Vector3) -> Vector3 {
        let fade = match self.def.soft_radius {
            Some(radius) if radius > 0.0 => (1.0 - local.length() / radius).clamp(0.0, 1.0),
            _ => 1.0,
        };
        let point = local / max(self.def.noise_scale, 1e-3) + self.noise_offset;
        let direction = Vector3::new(
            noise(point),
            noise(point + Vector3::new(31.4, 7.1, 12.9)),
            noise(point + Vector3::new(-5.3, 23.8, -17.2)),
        );
        transform_normal(direction, &self.world) * self.strength * fade
    }
}

/// Smooth noise from -1 to 1, which stands in for that of the games.
pub fn noise(p: Vector3) -> f32 {
    let (x, y, z) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let (tx, ty, tz) = (smooth(p.x - x as f32), smooth(p.y - y as f32), smooth(p.z - z as f32));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let corner = |dx, dy, dz| lattice(x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz));
    let edge = |dy, dz| lerp(corner(0, dy, dz), corner(1, dy, dz), tx);
    let face = |dz| lerp(edge(0, dz), edge(1, dz), ty);
    lerp(face(0), face(1), tz)
}

/// A number that wanders between two others, to a new one twice a second.
pub fn wander(min: f32, max: f32, time: f32, seed: u32) -> f32 {
    if min == max {
        return min;
    }
    let t = time * 2.0;
    let i = t.floor() as i32;
    let at = |i: i32| (lattice(i, seed as i32, 17) + 1.0) / 2.0;
    let (a, b) = (at(i), at(i.wrapping_add(1)));
    min + (max - min) * (a + (b - a) * smooth(t - i as f32))
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// A random number from -1 to 1 for each point with whole coordinates.
fn lattice(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343)
        ^ (y as u32).wrapping_mul(0xD816_3841)
        ^ (z as u32).wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h & 0xFF_FFFF) as f32 / 0x7F_FFFF as f32 - 1.0
}
