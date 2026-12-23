//! The types of the settings, with the C# names.

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE", default)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vector3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE", default)]
pub struct Vector4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// `Path.Join`: C# writes such a path with the separator of the system.
pub(super) fn os_path(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// null is what C# reads into anything that isn't a plain value.
pub(super) fn or_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(from: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

/// A C# enum. It is a number, so that one only a newer program knows survives.
macro_rules! enums {
    ($name:ident: $number:ident { $($value:ident = $n:literal,)* }) => {
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, ts_rs::TS)]
        pub struct $name(pub $number);

        #[allow(non_upper_case_globals)]
        impl $name {
            $(pub const $value: Self = Self($n);)*
        }
    };
}

macro_rules! structs {
    ($name:ident { $($field:ident: $type:ty = $default:expr,)* }) => {
        #[allow(non_snake_case)]
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
        #[serde(default)]
        pub struct $name {
            $(#[serde(deserialize_with = "super::types::or_default")] pub $field: $type,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }
    };
}

pub(super) use {enums, structs};
