//! Declares records by how each value is stored, in file order. Each kind of value is a method of [`Source`] that reads
//! it and one of [`Unit`] that writes it, both with the name used in the declaration. What is stored between two values
//! and must be constant is added to the first one: `unk: int + zero`.
//!
//! [`Source`]: super::read::Source
//! [`Unit`]: super::write::Unit

macro_rules! wire_type {
    (int) => { i32 };
    (wide_int) => { i32 };
    (varint) => { i32 };
    (wide_varint) => { i32 };
    (v1_varint) => { i32 };
    (v2_varint) => { i32 };
    (single) => { f32 };
    (varint_single) => { f32 };
    (short) => { i16 };
    (byte) => { u8 };
    (singles) => { [f32; 8] };
    (ints) => { Vec<i32> };
    (int_ticks) => { Vec<$crate::fxr1::IntTick> };
    (float_ticks) => { Vec<$crate::fxr1::FloatTick> };
    (float3_ticks) => { Vec<$crate::fxr1::Float3Tick> };
    (color_ticks) => { Vec<$crate::fxr1::ColorTick> };
    (color3_ticks) => { Vec<$crate::fxr1::Color3Tick> };
    (ranged_float3_ticks) => { $crate::fxr1::RangedFloat3Ticks };
    (ranged_color3_ticks) => { $crate::fxr1::RangedColor3Ticks };
    (direct_float_ticks) => { Vec<$crate::fxr1::FloatTick> };
    (direct_float3_ticks) => { Vec<$crate::fxr1::Float3Tick> };
    (field) => { $crate::fxr1::Field };
    (extra_nodes) => { Option<$crate::fxr1::Ds1rExtraNodes> };
    (node) => { Option<$crate::fxr1::NodeId> };
    (v2_node) => { Option<$crate::fxr1::NodeId> };
    (nodes) => { Vec<Option<$crate::fxr1::NodeId>> };
    (container) => { $crate::fxr1::ContainerId };
    (v1_container) => { Option<$crate::fxr1::ContainerId> };
    (container_pointer) => { Option<$crate::fxr1::ContainerId> };
    (states) => { Vec<$crate::fxr1::StateId> };
}

macro_rules! wire_structs {
    ($($(#[$meta:meta])* $name:ident {
        $([$($start:ident)*])?
        $($(#[$field_meta:meta])* $field:ident: $wire:ident $(+ $pad:ident)*),* $(,)?
    })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        pub struct $name {
            $($(#[$field_meta])* pub $field: wire_type!($wire),)*
        }

        impl $name {
            pub(super) fn read(r: &mut $crate::fxr1::read::Source) -> sb_io::Result<Self> {
                $($(r.$start()?;)*)?
                $(let $field = r.$wire()?; $(r.$pad()?;)*)*
                Ok(Self { $($field),* })
            }

            pub(super) fn write<'a>(&'a self, w: &mut $crate::fxr1::write::Unit<'a>) -> sb_io::Result<()> {
                $($(w.$start()?;)*)?
                $(w.$wire(&self.$field)?; $(w.$pad()?;)*)*
                Ok(())
            }
        }
    )*};
}

/// An enum of records, each with its type id. The ones at the end stand for several ids, and keep theirs in `node_type`.
macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident {
        $($(#[$variant_meta:meta])* $variant:ident = $id:literal {
            $($(#[$field_meta:meta])* $field:ident: $wire:ident $(+ $pad:ident)*),* $(,)?
        })*
        $(; $($(#[$ranged_meta:meta])* $ranged:ident($ids:pat) {
            $($(#[$ranged_field_meta:meta])* $ranged_field:ident: $ranged_wire:ident),* $(,)?
        })*)?
    }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        pub enum $name {
            $($(#[$variant_meta])* $variant { $($(#[$field_meta])* $field: wire_type!($wire),)* },)*
            $($($(#[$ranged_meta])* $ranged {
                node_type: i32,
                $($(#[$ranged_field_meta])* $ranged_field: wire_type!($ranged_wire),)*
            },)*)?
        }

        impl $name {
            /// The id its type is stored as.
            pub fn type_id(&self) -> i32 {
                match self {
                    $(Self::$variant { .. } => $id,)*
                    $($(Self::$ranged { node_type, .. } => *node_type,)*)?
                }
            }

            /// Reads what follows the type id.
            pub(super) fn read(r: &mut $crate::fxr1::read::Source, type_id: i32) -> sb_io::Result<Self> {
                match type_id {
                    $($id => {
                        $(let $field = r.$wire()?; $(r.$pad()?;)*)*
                        Ok(Self::$variant { $($field),* })
                    })*
                    $($($ids => {
                        $(let $ranged_field = r.$ranged_wire()?;)*
                        Ok(Self::$ranged { node_type: type_id, $($ranged_field),* })
                    })*)?
                    _ => Err(sb_io::Error::invalid_data(format!("{type_id} is not a known {}", stringify!($name)))),
                }
            }

            /// Writes what follows the type id.
            pub(super) fn write<'a>(&'a self, w: &mut $crate::fxr1::write::Unit<'a>) -> sb_io::Result<()> {
                match self {
                    $(Self::$variant { $($field),* } => { $(w.$wire($field)?; $(w.$pad()?;)*)* })*
                    $($(Self::$ranged { node_type, $($ranged_field),* } => {
                        if !matches!(*node_type, $ids) {
                            let kind = stringify!($ranged);
                            return Err(sb_io::Error::invalid_operation(format!("{node_type} isn't a type of {kind}")));
                        }
                        $(w.$ranged_wire($ranged_field)?;)*
                    })*)?
                }
                Ok(())
            }
        }

        impl $crate::fxr1::links::Links for $name {
            #[allow(unused_variables)]
            fn links(&self, visit: &mut dyn FnMut($crate::fxr1::ObjectId)) {
                match self {
                    $(Self::$variant { $($field),* } => { $($field.links(visit);)* })*
                    $($(Self::$ranged { node_type: _, $($ranged_field),* } => { $($ranged_field.links(visit);)* })*)?
                }
            }

            #[allow(unused_variables)]
            fn map_links(
                &mut self,
                map: &mut dyn FnMut(Option<$crate::fxr1::ObjectId>) -> Option<$crate::fxr1::ObjectId>,
            ) {
                match self {
                    $(Self::$variant { $($field),* } => { $($field.map_links(map);)* })*
                    $($(Self::$ranged { node_type: _, $($ranged_field),* } => { $($ranged_field.map_links(map);)* })*)?
                }
            }
        }
    };
}
