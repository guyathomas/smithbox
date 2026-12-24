//! PARAM, PARAMDEF and PARAMTDF: the game's data tables and their layouts.
//!
//! A [`Param`] is read from the game and needs the [`ParamDef`] of its type applied to make sense of its rows. The
//! paramdefs come with Smithbox as XML ([`ParamDef::from_xml`]).

pub mod cell_param;
mod dotnet;
mod format_flags;
pub mod param;
pub mod param_util;
pub mod paramdef;
pub mod paramtdf;
mod value;

pub use cell_param::CellParam;
pub use dotnet::{format_f32, format_f32_short, format_f64, parse_f32, parse_integer};
pub use format_flags::{FormatFlags1, FormatFlags2};
pub use param::{Column, DetachedRow, Layout, Param, Row};
pub use paramdef::{xml_text, DefType, EditFlags, Field, ParamDef};
pub use paramtdf::ParamTdf;
pub use value::Value;
