//! What the resources of a cutscene are, by the number of their type. They are the same in DS3, SDT, ER, AC6 and NR.

pub const MODEL: i32 = 1;
pub const CAMERA: i32 = 3;
/// `offset.sib`: where the animations under it are in the world.
pub const OFFSET: i32 = 265;
/// A Havok file.
pub const ANIMATION: i32 = 266;

const NAMED: [i32; 57] = [
    1, 3, 15, 16, 17, 27, 28, 31, 37, 38, 39, 103, 104, 135, 141, 147, 148, 149, 150, 151, 167, 170, 175, 177, 178,
    179, 180, 181, 187, 188, 189, 190, 191, 192, 197, 198, 199, 200, 201, 202, 203, 205, 206, 209, 212, 213, 232, 233,
    234, 237, 238, 239, 243, 244, 245, 265, 266,
];

/// The localization key of a type's name. `None` for a type without one, which has `CUTSCENE_Type_Unknown` with its number.
pub fn name_key(kind: i32) -> Option<String> {
    NAMED.contains(&kind).then(|| format!("CUTSCENE_Type_{kind}"))
}

/// Whether there can be a new event of this type without anything in the cut's Havok files.
pub fn can_template(kind: i32) -> bool {
    !is_per_cut(kind)
}

/// Whether a resource of this type, and what is under it, belongs to one cut.
pub fn is_per_cut(kind: i32) -> bool {
    matches!(kind, MODEL | CAMERA | OFFSET | ANIMATION)
}
