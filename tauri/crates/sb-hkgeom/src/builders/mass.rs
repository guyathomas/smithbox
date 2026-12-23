//! The mass properties hknp shapes store (hknpShapeMassProperties): C#'s `MassPropertiesBuilder`.

use std::f32::consts::PI;

use sb_io::{Quaternion, Result, Vector3};

use crate::hull::{principal_axes, Hull};

/// The key of the mass properties among a shape's properties (hkRefCountedProperties).
pub const MASS_PROPERTIES_KEY: u16 = 0xF100;

/// The games store the moments of inertia this many times larger than a solid's.
const INERTIA_FACTOR: f32 = 1.5;

/// The fields of hkCompressedMassProperties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackedMassProperties {
    pub mass: f32,
    pub volume: f32,
    /// See [`pack_vector3`].
    pub center_of_mass: [i16; 4],
    /// The principal moments. See [`pack_vector3`].
    pub inertia: [i16; 4],
    /// The rotation of the principal axes, as an hkPackedUnitVector: 0x8000 + 30000 times each component.
    pub major_axis_space: [i16; 4],
}

impl PackedMassProperties {
    /// Those of a hull with this mass, or `None` when it has no volume.
    pub fn of_hull(hull: &Hull, mass: f32) -> Result<Option<Self>> {
        let solid = hull.solid(mass)?;
        if solid.volume.is_nan() || solid.volume <= 0.0 {
            return Ok(None);
        }
        let (moments, axes) = principal_axes(&solid.inertia)?;
        Ok(Some(Self::new(mass, solid.volume, solid.centre, moments * INERTIA_FACTOR, axes)))
    }

    /// Those of a solid sphere with this mass, or `None` when it has no volume.
    pub fn of_sphere(centre: Vector3, radius: f32, mass: f32) -> Option<Self> {
        let volume = 4.0 / 3.0 * PI * radius * radius * radius;
        if volume.is_nan() || volume <= 0.0 {
            return None;
        }
        let moments = Vector3::splat(0.4 * mass * radius * radius) * INERTIA_FACTOR;
        Some(Self::new(mass, volume, centre, moments, Quaternion::IDENTITY))
    }

    fn new(mass: f32, volume: f32, centre: Vector3, moments: Vector3, axes: Quaternion) -> Self {
        let [mut center_of_mass, mut inertia] = [[0; 4]; 2];
        pack_vector3(&mut center_of_mass, centre);
        pack_vector3(&mut inertia, moments);
        let pack =
            |v: f32| ((v * 30000.0).round_ties_even() as i32).wrapping_add(0x8000).clamp(0, 0xFFFF) as u16 as i16;
        let major_axis_space = [axes.x, axes.y, axes.z, axes.w].map(pack);
        Self { mass, volume, center_of_mass, inertia, major_axis_space }
    }
}

/// Packs a vector as an hkPackedVector3: three shorts, and the high half of the float to multiply them (and 65536) by.
/// That is the smallest power of two that makes the largest component fit. A vector of zeros, or one that isn't finite,
/// keeps the scale it has.
///
/// A vector smaller than about 1e-29 gets a wrong scale, as it does in C#: the exponent is too low for a float.
pub fn pack_vector3(values: &mut [i16; 4], v: Vector3) {
    let v = [v.x, v.y, v.z];
    let max = v.iter().fold(0.0f32, |max, v| max.max(v.abs()));
    if max == 0.0 || v.iter().any(|v| !v.is_finite()) {
        values[..3].fill(0);
        return;
    }

    let power = |e: i32| 2f64.powi(e) as f32;
    // C# counts up from i32::MIN for the smallest floats, which takes it many seconds. Below this the power is zero
    let mut e = ((max / 32767.0).log2().ceil() as i32).max(-150);
    while max / power(e) > 32767.0 {
        e += 1;
    }
    let step = power(e);
    let pack = |v: f32| (v / step).round_ties_even().clamp(i16::MIN.into(), i16::MAX.into()) as i16;
    *values = [pack(v[0]), pack(v[1]), pack(v[2]), ((e - 16 + 127) << 7) as i16];
}
