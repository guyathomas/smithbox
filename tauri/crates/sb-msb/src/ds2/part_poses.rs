//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};
use sb_io::Vector3;

sections! {}

entries! {
    PartsPoses "MAPSTUDIO_PARTS_POSE_ST" version 0, names Utf16 none,
    kind;
    label |v| format!("{} [{} Bones]", v.part_name.as_deref().unwrap_or_default(), v.bones.len());

    /// A set of bone transforms to pose a rigged object.
    pub struct PartPose as "SoulsFormats.MSB2+PartPose" {
        /// The name of the part to be posed.
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB2+Part")]: Option<String> = None,
        /// Transforms for each bone in the object.
        bones "Bones": Vec<Bone> = Vec::new(),
    }

    pub enum PartPoseData {
        /// A set of bone transforms to pose a rigged object.
        PartPose(NoData) = 0, "PartPoses", "";
    }
}

layout! {
    PartPose {
        refs(i16, Parts, part_name), count(i16, bones),
        when(long) {
            consts(i32: 0),
        },
        offset(bones: any),
        at(bones) {
            items(bones),
        },
    }
}

structs! {
    /// A transform for a single bone in an object.
    pub struct Bone as "SoulsFormats.MSB2+PartPose+Bone" {
        /// The name of the bone to transform.
        name "Name": Option<String> = Some(String::from("Master")),
        /// Translation of the bone.
        translation "Translation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the bone, in radians.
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
