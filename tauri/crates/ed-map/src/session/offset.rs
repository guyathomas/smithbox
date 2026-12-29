use std::f32::consts::PI;

use sb_fields::Value;
use sb_io::{Quaternion, Vector3};
use sb_maps::read::{entries, MapFile};

use super::Node;

const RADIANS: f32 = PI / 180.0;

/// Where the `MapOffset` event of a map puts the objects of its other files (`MapContainer.LoadMSB`). Of several events
/// the last one counts.
pub(super) fn map_offset(file: &MapFile) -> Node {
    let (position, rotation) = match file {
        MapFile::DS2(_) => ("Translation", None),
        MapFile::BB(_) | MapFile::DS3(_) | MapFile::SDT(_) => ("Position", Some("RotationY")),
        MapFile::AC6(_) => ("Translation", Some("Rotation")),
        _ => return Node::default(),
    };
    let mut node = Node::default();
    if let Some(event) = entries(file.events()).filter(|event| event.kind().name == "MapOffset").last() {
        if let Ok(Value::Vector3(position)) = sb_fields::get(event, position) {
            node.position = position;
        }
        if let Some(Ok(Value::F32(degrees))) = rotation.map(|field| sb_fields::get(event, field)) {
            node.rotation.y = turned(degrees);
        }
    }
    node
}

/// An angle around y, as it comes out of the quaternion that `Transform` keeps: from over -180 to 180 degrees, with the
/// same rounding.
fn turned(degrees: f32) -> f32 {
    let axis = Vector3 { x: 0.0, y: 1.0, z: 0.0 };
    let q = Quaternion::from_axis_angle(axis, degrees * PI / 180.0);
    let (sin, cos) = (2.0 * (q.w * q.y), q.w * q.w - q.y * q.y);
    let radians = f64::from(sin).atan2(cos.into()) as f32;
    let radians = if radians <= -180.0 * RADIANS { radians + 360.0 * RADIANS } else { radians };
    radians * 180.0 / PI
}
