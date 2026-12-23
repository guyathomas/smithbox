//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, NoData, Shape};
use sb_io::Vector3;

sections! {}

entries! {
    Regions "POINT_PARAM_ST" version 0, names ShiftJis unique,
    kind;
    label |v| format!("{} {}", v.shape.name(), v.name);

    /// A point or volume used by scripts or events.
    pub struct Region as "SoulsFormats.MSBD+Region" {
        /// The name of the region.
        name "Name": String = String::from("Region"),
        /// Describes the physical shape of the region.
        shape "Shape": Shape = Shape::Point {},
        /// Location of the region.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the region, in degrees.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Identifies the region in external files.
        entity_id "EntityID": i32 = -1,
    }

    pub enum RegionData {
        /// A point or volume used by scripts or events.
        Region(NoData) = 0, "Regions", "Region";
    }
}

layout! {
    Region {
        offset(name), consts(i32: 0), id(i32), simple_shape_kind(u32, shape), fields(position, rotation),
        offset(unk_a), offset(unk_b), offset(shape_data: shape), offset(entity_data: any), consts(i32: 0, 0),
        at(name) {
            name(shift_jis), align(4),
        },
        at(unk_a) {
            consts(i32: 0),
        },
        at(unk_b) {
            consts(i32: 0),
        },
        at(shape_data: shape) {
            shape_data(shape),
        },
        at(entity_data) {
            fields(entity_id), consts(i32: 0, 0, 0),
        },
    }
}
