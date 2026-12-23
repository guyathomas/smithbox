//! Binary tagfiles (TAG0) and type compendiums (TCM0), for the 2015 to 2019 SDKs. A tagfile lists its items (an object,
//! or the contents of an array or string) in ITEM; everything that points at one holds its index.

mod dialect;
mod io;
mod read;
mod types;
mod write;

use crate::profile::HavokSdk;
use crate::reflection::Type;
use crate::value::{ObjectGraph, ObjectId};
use std::collections::HashMap;

pub use dialect::TagfileDialect;
pub use read::{read, read_compendium, read_type_descriptions};
pub use write::{write, write_compendium};

/// The extra values of members flagged 0x80, by `type.member`. Their meaning is unknown, so they are kept to be
/// written back.
pub type MemberExtraValues = HashMap<String, u64>;

/// What every AC6 file has. The registry doesn't store them.
const MEMBER_EXTRA_VALUES_2019: [(&str, u64); 11] = [
    ("hknpMotionProperties.isExclusive", 15),
    ("hknpMaterial.name", 4),
    ("hknpMaterial.userData", 3),
    ("hknpBodyCinfo.userData", 3),
    ("hknpExternMeshShape.geometry", 4),
    ("hknpDefaultExternMeshShapeGeometry.geometry", 4),
    ("hknpShapeMassProperties.compressedMassProperties", 3),
    ("hkPackedVector3.values", 3),
    ("hkCompressedMassProperties.majorAxisSpace", 3),
    ("hkCompressedMassProperties.inertia", 3),
    ("hkCompressedMassProperties.centerOfMass", 3),
];

/// A tagfile as it was read.
#[derive(Debug, Clone)]
pub struct Tagfile {
    /// In the order of the items.
    pub objects: ObjectGraph,
    pub root: ObjectId,
    pub source: TagfileSource,
}

/// Where a tagfile's types were, so that writing it back puts them there again.
#[derive(Debug, Clone, PartialEq)]
pub enum TagfileSource {
    /// In the compendium with this id.
    Compendium(u64),
    /// In the file.
    Types(TypeSection),
}

/// A TYPE section as it was read. Some files hold a fixed set of types with bodies for only some of them, which can't
/// be reproduced from the registry, so the section is written back while it still holds every type needed.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeSection {
    pub bytes: Vec<u8>,
    /// The types by their index in the section. The first is the null type.
    pub types: Vec<Option<Type<'static>>>,
    pub member_extra_values: MemberExtraValues,
}

/// A type compendium: the types that tagfiles without a TYPE section refer to by id.
#[derive(Debug, Clone, PartialEq)]
pub struct HavokCompendium {
    /// The ids by which tagfiles refer to this compendium.
    pub ids: Vec<u64>,
    pub sdk: HavokSdk,
    /// The types by their index in the compendium. The first is the null type.
    pub types: Vec<Option<Type<'static>>>,
    /// The types whose hashes the compendium stores.
    pub top_level_types: Vec<Type<'static>>,
    /// The TYPE section as it was read, so writing the compendium back reproduces it. None for a compendium that was
    /// built or changed.
    pub type_section_bytes: Option<Vec<u8>>,
    pub member_extra_values: MemberExtraValues,
}
