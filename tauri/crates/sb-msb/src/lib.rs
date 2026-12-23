//! MSB map files: the models, events, regions, routes and parts of a map.
//!
//! Each game has a module with its [`MapFile`](er::MapFile), Elden Ring so far. Entries are Rust structs, and at the same
//! time objects whose fields can be reached by their C# names (see `sb-fields`). Code that works for every game uses
//! [`Msb`].
//!
//! Entries have unique names, and refer to each other by name. The file has indices and duplicate names instead, so names
//! get a ` {2}` when read, which is removed when written.

mod dsl;
pub mod file;
mod generic;
mod names;
mod param;
mod shape;

pub mod ac6;
pub mod bb;
pub mod db_nt;
pub mod des;
pub mod ds1;
pub mod ds2;
pub mod ds3;
pub mod er;
pub mod nr;
pub mod sdt;

pub use file::{MissingReference, ReadCx, WriteCx};
pub use generic::{Msb, MsbEntry, MsbParam, NoData};
pub use names::{disambiguate, reambiguate, ParamId};
#[doc(hidden)]
pub use param::kind_type_name;
pub use param::{
    check_end, read_file_header, read_header, write_file_header, write_header, BoneNames, EmptyParam, Encoding, Entry,
    FileParam, Format, Header, Kind, Names, Param,
};
pub use shape::{Shape, ShapeChild};

#[doc(hidden)]
pub mod private {
    pub use sb_fields::{field_access, field_desc, fields, named_values};
    pub use sb_fields::{
        Access, Described, Field, FieldDesc, FieldError, Node, NodeMut, Object, Result as FieldResult, TypeDesc,
        TypeRef, Value,
    };
    pub use sb_io::{Error, Reader, Result, Writer};
    pub use std::sync::{Arc, LazyLock};
}
