//! MSB map files: the models, events, regions, routes and parts of a map, for every supported game.
//!
//! Each game has a module with its [`MapFile`](er::MapFile). Entries are Rust structs, and at the same time objects whose
//! fields can be reached by their C# names (see `sb-fields`). Code that works for every game uses [`Msb`].
//!
//! Entries have unique names, and refer to each other by name. The file has indices and duplicate names instead, so names
//! get a ` {2}` when read, which is removed when written.

mod dsl;
pub mod file;
mod generic;
mod names;
mod param;
mod shape;

pub mod er;

pub use file::{MissingReference, ReadCx, WriteCx};
pub use generic::{Msb, MsbEntry, MsbParam, NoData};
pub use names::{disambiguate, reambiguate, ParamId};
#[doc(hidden)]
pub use param::kind_type_name;
pub use param::{
    read_header, write_header, BoneNames, EmptyParam, Encoding, Entry, FileParam, Format, Header, Kind, Names, Param,
};
pub use shape::{Shape, ShapeChild};

#[doc(hidden)]
pub mod private {
    pub use sb_fields::{field_access, field_desc, fields, named_values};
    pub use sb_fields::{
        Described, Field, FieldError, Node, NodeMut, Object, Result as FieldResult, TypeDesc, TypeRef, Value,
    };
    pub use sb_io::{Error, Reader, Result, Writer};
    pub use std::sync::{Arc, LazyLock};
}
