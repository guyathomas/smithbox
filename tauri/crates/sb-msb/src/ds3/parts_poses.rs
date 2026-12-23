//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};
use sb_io::Vector3;

sections! {}

entries! {
    PartsPoses "MAPSTUDIO_PARTS_POSE_ST" version 0, names Utf16 none,
    kind;
    label |v| v.kind().type_name.to_string();

    /// A set of bone transforms to pose an individual Part in the map.
    pub struct PartsPose as "SoulsFormats.MSB3+PartsPose" {
        /// The name of the part to pose.
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part")]: Option<String> = None,
        /// Transforms for each bone.
        bones "Bones": Vec<Bone> = Vec::new(),
    }

    pub enum PartsPoseData {
        /// A set of bone transforms to pose an individual Part in the map.
        PartsPose(NoData) = 0, "PartsPoses", "";
    }
}

layout! {
    PartsPose {
        refs(i16, Parts, part_name), count(i16, bones), consts(i32: 0), consts(i64: 16), items(bones),
    }
}

structs! {
    /// A transform for one bone in a model.
    pub struct Bone as "SoulsFormats.MSB3+PartsPose+Bone" {
        /// The name of the bone to transform.
        name "Name": Option<String> = Some(String::from("Master")),
        /// Translation of the bone.
        translation "Translation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the bone.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Scale of the bone.
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
    }
}

layout! {
    Bone {
        refs(i32, BoneNames, name), fields(translation, rotation, scale),
    }
}
