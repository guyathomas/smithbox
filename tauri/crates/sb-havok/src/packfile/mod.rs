//! Havok packfiles (magic 0x57E0E057), for any registry that describes the packfile layout. Objects are found through
//! the data section's fixups: virtual fixups give each object's class, global fixups its pointers, local fixups its
//! arrays and strings.

mod read;
mod text;
mod write;

use crate::value::{ObjectGraph, ObjectId};
use std::collections::HashMap;

pub use read::read;
pub use write::write;

const MAGIC_0: u32 = 0x57E0E057;
const MAGIC_1: u32 = 0x10C0C010;

const CLASS_NAMES: &str = "__classnames__";
const TYPES: &str = "__types__";
const DATA: &str = "__data__";

/// A packfile as it was read.
#[derive(Debug, Clone)]
pub struct Packfile {
    /// In the order of the data section.
    pub objects: ObjectGraph,
    pub root: ObjectId,
    pub source: PackfileSource,
}

/// The parts of a packfile that don't come from its objects, kept so that writing it back reproduces them. Also what
/// decides the pointer size, byte order and version of the file written, so a new file for a 32-bit or big-endian game
/// takes the source of one of the game's own files.
#[derive(Debug, Clone, PartialEq)]
pub struct PackfileSource {
    /// Everything before the section headers, the extended header of version 11 included.
    pub header: Vec<u8>,
    /// The 16 extra bytes the section headers of version 11 end with.
    pub section_header_extra: Vec<u8>,
    pub types: TypesSection,
    pub pointer_size: u8,
    pub big_endian: bool,
    /// The class-name section up to its padding: signature, 0x09, name. Old SDKs list every class of the file, used or
    /// not.
    pub class_names: Vec<u8>,
    /// The lengths of the data section's local, global and virtual fixup tables. Havok 5.5 leaves empty rows.
    pub data_table_lengths: [usize; 3],
    /// Havok 5.1 puts `__data__` before `__types__`.
    pub section_order: Vec<String>,
    /// The global fixups are in the order the members were written rather than sorted by offset, as Havok 5.5 does.
    pub globals_in_member_order: bool,
}

/// The `__types__` section as it was read: hkClass reflection that some games ship (DS2S).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypesSection {
    pub data: Vec<u8>,
    pub local_fixups: Vec<u8>,
    pub global_fixups: Vec<u8>,
    pub virtual_fixups: Vec<u8>,
    /// Where each class's hkClass object is in the data, by class name. hkVariant's class pointers point at them.
    pub classes: HashMap<String, u32>,
}
