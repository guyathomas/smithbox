//! The macros the types of a game are declared with. `docs/formats/msb.md` says how to add a game.

/// Declares structs with their C# names, attributes and default values. Fields can be `(private_set)` or `(hidden)`.
///
/// ```text
/// structs! {
///     pub struct Enemy as "SoulsFormats.MSBE+Part+Enemy" {
///         npc_param_id "NPCParamID" [MSBParamReference(ParamName = "NpcParam")]: i32 = -1,
///     }
/// }
/// ```
#[macro_export]
macro_rules! structs {
    ($($(#[$meta:meta])* pub struct $type:ident as $name:literal {
        $($(#[$field_meta:meta])* $field:ident $label:literal $(($access:ident))? $([$($attribute:tt)*])?:
            $field_type:ty = $default:expr),* $(,)?
    })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $type {
            $($(#[$field_meta])* pub $field: $field_type,)*
        }

        impl Default for $type {
            fn default() -> Self {
                Self { $($field: $default),* }
            }
        }

        $crate::private::fields! {
            $type as $name { $($field $label $(($access))? $([$($attribute)*])?),* }
        }
    )*};
}

/// Declares the enums of fields: numbers with names for the known values. Unknown ones are kept.
#[macro_export]
macro_rules! enums {
    ($($(#[$meta:meta])* pub $type:ident: $repr:ident as $name:literal {
        $($(#[$option_meta:meta])* $option:ident $label:literal = $value:literal),* $(,)?
    })*) => {$(
        $crate::private::named_values! {
            $(#[$meta])* pub $type: $repr as $name { $($(#[$option_meta])* $option $label = $value),* }
        }

        impl $crate::file::FileValue for $type {
            fn read(r: &mut $crate::private::Reader) -> $crate::private::Result<Self> {
                $crate::file::FileValue::read(r).map(Self)
            }

            fn write(&self, w: &mut $crate::private::Writer) {
                $crate::file::FileValue::write(&self.0, w);
            }
        }

        impl<T> $crate::file::FileCast<T> for $type
        where
            $repr: $crate::file::FileCast<T>,
        {
            fn from_file(value: T) -> Self {
                Self($crate::file::FileCast::from_file(value))
            }

            fn to_file(&self) -> T {
                $crate::file::FileCast::to_file(&self.0)
            }
        }
    )*};
}

/// Declares the `Section` enum of a param: the parts of an entry that differ by kind.
#[macro_export]
macro_rules! sections {
    ($($name:ident),* $(,)?) => {
        /// A part of an entry that differs by kind.
        #[allow(non_camel_case_types)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Section { $($name),* }
    };
}

/// Declares the entries of a param: the struct with what they have in common, and the enum with what each kind adds.
/// `names Utf16 unique offset 1` is for entries that begin with another offset than that of the name.
///
/// ```text
/// entries! {
///     Parts "PARTS_PARAM_ST" version 73, names Utf16 unique, kind |r| u32 at 12;
///     label |v| format!("{} {}", v.kind().name, v.name);
///     pub struct Part as "SoulsFormats.MSBE+Part" {
///         name "Name": String = String::new(),
///         model_name "ModelName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Model")]: Option<String> = None,
///     }
///     pub enum PartData {
///         MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
///         Other(NoData) = 0xFFFFFFFF, "Others", "";
///     }
/// }
/// ```
#[macro_export]
macro_rules! entries {
    (
        $param:ident $param_name:literal version $version:literal, names $encoding:ident $unique:ident $(offset $name_at:literal)?,
        kind $(|$reader:ident| $kind_type:ident at $kind_at:expr)?;
        label |$label_self:ident| $label:expr;
        $(#[$meta:meta])*
        pub struct $type:ident as $name:literal {
            $($(#[$field_meta:meta])* $field:ident $field_name:literal $(($access:ident))? $([$($attribute:tt)*])?:
                $field_type:ty = $default:expr),* $(,)?
        }
        pub enum $data:ident {
            $($(#[$kind_meta:meta])* $kind:ident($kind_data:ident) = $number:literal, $list:literal,
                $default_name:expr;)*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $type {
            $($(#[$field_meta])* pub $field: $field_type,)*
            /// What only this kind has.
            pub data: $data,
        }

        /// The kinds of entry, with what each adds.
        #[allow(clippy::large_enum_variant)]
        #[derive(Debug, Clone, PartialEq)]
        pub enum $data {
            $($(#[$kind_meta])* $kind($kind_data),)*
        }

        const _: () = {
            use $crate::file::Sections;
            use $crate::private::{
                Access, Arc, FieldDesc, FieldError, FieldResult, LazyLock, Node, NodeMut, Object, Reader, Result, TypeDesc, TypeRef, Value, Writer,
            };
            use $crate::{Entry, Kind, ReadCx, WriteCx};

            const COMMON: usize = [$(stringify!($field)),*].len();

            static TYPES: LazyLock<Vec<Arc<TypeDesc>>> = LazyLock::new(|| {
                (0..KINDS.len())
                    .map(|kind| {
                        let new = $type::new_of(kind);
                        let mut fields: Vec<FieldDesc> =
                            vec![$($crate::private::field_desc!(new.$field, $field_name $(($access))? $([$($attribute)*])?)),*];
                        let own = new.data.object().object_type();
                        // C# has only one property where a kind declares one again that all entries have
                        for field in fields.iter_mut().filter(|field| own.position(&field.name).is_some()) {
                            field.access = Access::Hidden;
                        }
                        fields.extend(own.fields.iter().cloned());
                        Arc::new(TypeDesc {
                            name: KINDS[kind].type_name.into(),
                            variant_of: (KINDS[kind].type_name != $name).then(|| $name.into()),
                            fields,
                        })
                    })
                    .collect()
            });

            impl $data {
                fn object(&self) -> &dyn Object {
                    match self {
                        $(Self::$kind(data) => data,)*
                    }
                }

                fn object_mut(&mut self) -> &mut dyn Object {
                    match self {
                        $(Self::$kind(data) => data,)*
                    }
                }
            }

            const KINDS: &[Kind] = &[$(Kind {
                name: stringify!($kind),
                type_name: $crate::kind_type_name($name, stringify!($type), stringify!($kind), concat!($name, "+", stringify!($kind))),
                list: $list,
                number: $number,
            }),*];

            $crate::private::field_access! { $type { $($field)* } }

            impl Object for $type {
                fn object_type(&self) -> TypeRef {
                    TypeRef::Shared(TYPES[self.kind_index()].clone())
                }

                fn get_at(&self, index: usize) -> Option<Value> {
                    match self.field(index) {
                        Some(field) => Some(field.get()),
                        None => self.data.object().get_at(index - COMMON),
                    }
                }

                fn set_at(&mut self, index: usize, value: Value) -> FieldResult<()> {
                    if index < COMMON {
                        let error = FieldError::OutOfRange { index, len: COMMON };
                        return self.field_mut(index).ok_or(error)?.set(value);
                    }
                    self.data.object_mut().set_at(index - COMMON, value)
                }

                fn node_at(&self, index: usize) -> Node<'_> {
                    match self.field(index) {
                        Some(field) => field.node(),
                        None => self.data.object().node_at(index - COMMON),
                    }
                }

                fn node_at_mut(&mut self, index: usize) -> NodeMut<'_> {
                    if index < COMMON {
                        return self.field_mut(index).map_or(NodeMut::Leaf, |field| field.node_mut());
                    }
                    self.data.object_mut().node_at_mut(index - COMMON)
                }
            }

            impl Entry for $type {
                const PARAM: $crate::ParamId = $crate::ParamId::$param;
                const PARAM_NAME: &'static str = $param_name;
                const VERSION: i32 = $version;
                const NAME_ENCODING: $crate::Encoding = $crate::Encoding::$encoding;
                const NAMES: $crate::Names = $crate::names!($unique);
                $(const NAME_AT: i64 = $name_at;)?
                const KINDS: &'static [Kind] = KINDS;

                fn new_of(kind: usize) -> Self {
                    let mut chosen = None;
                    let mut index = 0..;
                    $(if index.next() == Some(kind) {
                        chosen = Some(($data::$kind(Default::default()), String::from($default_name)));
                    })*
                    let Some((data, name)) = chosen else { panic!("{} has no kind {kind}", stringify!($type)) };
                    let mut entry = Self { $($field: $default,)* data };
                    entry.set_name(name);
                    entry
                }

                fn kind_index(&self) -> usize {
                    #[allow(clippy::enum_variant_names, clippy::upper_case_acronyms)]
                    enum Index { $($kind),* }
                    match &self.data {
                        $($data::$kind(_) => Index::$kind as usize,)*
                    }
                }

                #[allow(unused_variables)]
                fn read_kind(r: &mut Reader) -> Result<Option<i64>> {
                    $(
                        let $reader = &*r;
                        let position = $reader.position() + $kind_at;
                        r.set_position(position);
                        return Ok(Some(<$kind_type as $crate::file::FileValue>::read(r)?.into()));
                    )?
                    #[allow(unreachable_code)]
                    Ok(None)
                }

                fn describe_kind(kind: usize) -> TypeRef {
                    TypeRef::Shared(TYPES[kind].clone())
                }

                fn label(&self) -> String {
                    let $label_self = self;
                    $label
                }

                $($crate::entry_fields! { $field })*
            }

            impl Sections<Section> for $type {
                fn can_have(&self, section: Section) -> bool {
                    match &self.data {
                        $($data::$kind(data) => data.can_have(section),)*
                    }
                }

                fn has(&self, section: Section) -> bool {
                    match &self.data {
                        $($data::$kind(data) => data.has(section),)*
                    }
                }

                fn read_section(&mut self, section: Section, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
                    match &mut self.data {
                        $($data::$kind(data) => data.read_section(section, r, cx),)*
                    }
                }

                fn write_section(&self, section: Section, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
                    match &self.data {
                        $($data::$kind(data) => data.write_section(section, w, cx),)*
                    }
                }
            }
        };
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! names {
    (unique) => {
        $crate::Names::Unique
    };
    (as_is) => {
        $crate::Names::AsIs
    };
    (none) => {
        $crate::Names::None
    };
}

/// What the engine wants to know of some fields.
#[doc(hidden)]
#[macro_export]
macro_rules! entry_fields {
    (name) => {
        fn name(&self) -> &str {
            &self.name
        }

        fn set_name(&mut self, name: String) {
            self.name = name;
        }
    };
    (model_name) => {
        fn model_name(&self) -> Option<&str> {
            self.model_name.as_deref()
        }
    };
    (shape) => {
        fn shape(&self) -> Option<&$crate::Shape> {
            Some(&self.shape)
        }
    };
    (missing_blocks) => {
        fn missing_blocks(&self) -> i64 {
            self.missing_blocks
        }

        fn set_missing_blocks(&mut self, blocks: i64) {
            self.missing_blocks = blocks;
        }
    };
    ($field:ident) => {};
}

/// Describes how a type is stored, once for reading and writing: the entry or a struct in it, or the sections of the
/// data of a kind.
///
/// ```text
/// layout! { DisplayDataStruct { fields(display_groups, unk_c4), pattern(0xC0, 0x00) } }
///
/// layout! {
///     Enemy in Section {
///         type_data { consts(i32: 0, 0), refs(i32, Parts, collision_part_name), hook(enemy_bits) }
///         gparam_config { nested(gparam_config) }
///     }
/// }
/// ```
///
/// `at(gparam: gparam_config or missing) { .. }` keeps that the file lacks a section its kind has. A section that is only
/// in the file if there is something in an `Option` field is written `gparam_config if gparam_config { .. }`.
#[macro_export]
macro_rules! layout {
    ($type:ident in Section { $($section:ident $(if $extra:ident)? { $($ops:tt)* })* }) => {
        impl $crate::file::Sections<Section> for $type {
            fn can_have(&self, section: Section) -> bool {
                [$(Section::$section),*].contains(&section)
            }

            #[allow(unreachable_patterns)]
            fn has(&self, section: Section) -> bool {
                match section {
                    $(Section::$section => true $(&& self.$extra.is_some())?,)*
                    _ => false,
                }
            }

            #[allow(unused_variables, unreachable_patterns)]
            fn read_section(
                &mut self,
                section: Section,
                r: &mut $crate::private::Reader,
                cx: &mut $crate::ReadCx,
            ) -> $crate::private::Result<()> {
                let scope = cx.enter(r.position());
                match section {
                    $(Section::$section => { $crate::read_ops!(self, r, cx; $($ops)*); })*
                    _ => {}
                }
                cx.leave(scope);
                Ok(())
            }

            #[allow(unused_variables, unreachable_patterns)]
            fn write_section(
                &self,
                section: Section,
                w: &mut $crate::private::Writer,
                cx: &mut $crate::WriteCx,
            ) -> $crate::private::Result<()> {
                let scope = cx.enter(w.position());
                match section {
                    $(Section::$section => { $crate::write_ops!(self, w, cx; $($ops)*); })*
                    _ => {}
                }
                cx.leave(scope);
                Ok(())
            }
        }
    };
    ($type:ident { $($ops:tt)* }) => {
        impl $crate::file::Layout for $type {
            fn read(&mut self, r: &mut $crate::private::Reader, cx: &mut $crate::ReadCx) -> $crate::private::Result<()> {
                let scope = cx.enter(r.position());
                $crate::read_ops!(self, r, cx; $($ops)*);
                cx.leave(scope);
                Ok(())
            }

            fn write(&self, w: &mut $crate::private::Writer, cx: &mut $crate::WriteCx) -> $crate::private::Result<()> {
                let scope = cx.enter(w.position());
                $crate::write_ops!(self, w, cx; $($ops)*);
                cx.leave(scope);
                Ok(())
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! read_ops {
    ($v:ident, $r:ident, $cx:ident; $($op:ident ( $($args:tt)* ) $({ $($body:tt)* })?),* $(,)?) => {
        $($crate::read_op!($v, $r, $cx; $op ($($args)*) $({ $($body)* })?);)*
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! write_ops {
    ($v:ident, $w:ident, $cx:ident; $($op:ident ( $($args:tt)* ) $({ $($body:tt)* })?),* $(,)?) => {
        $($crate::write_op!($v, $w, $cx; $op ($($args)*) $({ $($body)* })?);)*
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! read_op {
    ($v:ident, $r:ident, $cx:ident; fields($($field:ident),+)) => {
        $($v.$field = $crate::file::FileValue::read($r)?;)+
    };
    ($v:ident, $r:ident, $cx:ident; item($field:ident, $index:expr)) => {
        $v.$field[$index] = $crate::file::FileValue::read($r)?
    };
    ($v:ident, $r:ident, $cx:ident; cast($file:ident, $($field:ident),+)) => {
        $($v.$field = $crate::file::FileCast::from_file(<$file as $crate::file::FileValue>::read($r)?);)+
    };
    ($v:ident, $r:ident, $cx:ident; one_of($file:ident, $field:ident, [$($option:expr),+])) => {
        $v.$field = $crate::file::FileCast::from_file(<$file as $crate::file::FileNumber>::assert($r, &[$($option),+])?)
    };
    ($v:ident, $r:ident, $cx:ident; named($file:ident, $field:ident)) => {
        let value = <$file as $crate::file::FileValue>::read($r)?;
        $v.$field = $crate::file::FileCast::from_file(value);
        if $v.$field.name().is_none() {
            return Err($crate::private::Error::invalid_data(format!("{value} is not a known {}", stringify!($field))));
        }
    };
    ($v:ident, $r:ident, $cx:ident; flag($file:ident, $field:ident)) => {
        $v.$field = <$file as $crate::file::FileNumber>::assert($r, &[0, 1])? == 1
    };
    ($v:ident, $r:ident, $cx:ident; consts(varint: $value:expr)) => {
        $r.assert_varint(&[$value])?
    };
    ($v:ident, $r:ident, $cx:ident; consts($file:ident: $($value:expr),+)) => {
        $(<$file as $crate::file::FileNumber>::assert($r, &[$value])?;)+
    };
    ($v:ident, $r:ident, $cx:ident; pattern($length:expr, $byte:expr)) => {
        $r.assert_pattern($length, $byte)?
    };
    ($v:ident, $r:ident, $cx:ident; any_of($file:ident, [$($option:expr),+], $written:expr)) => {
        <$file as $crate::file::FileNumber>::assert($r, &[$($option),+])?
    };
    ($v:ident, $r:ident, $cx:ident; ignored($file:ident: $written:expr)) => {
        <$file as $crate::file::FileValue>::read($r)?
    };
    ($v:ident, $r:ident, $cx:ident; unread($field:ident = $value:expr)) => {
        $v.$field = $value
    };
    ($v:ident, $r:ident, $cx:ident; list($count:ident, $field:ident)) => {
        $v.$field = $crate::file::read_list::<$count, _>($r)?
    };
    ($v:ident, $r:ident, $cx:ident; refs($file:ident, $param:ident.$kind:ident, $($field:ident),+)) => {
        $($crate::file::read_names::<$file>(&mut $v.$field, $r, $cx, $crate::ParamId::$param, Some(stringify!($kind)))?;)+
    };
    ($v:ident, $r:ident, $cx:ident; refs($file:ident, $param:ident, $($field:ident),+)) => {
        $($crate::file::read_names::<$file>(&mut $v.$field, $r, $cx, $crate::ParamId::$param, None)?;)+
    };
    // C# has another search for these, which prefers an earlier name in other case to the exact one
    ($v:ident, $r:ident, $cx:ident; refs_in($file:ident, $param:ident.$kind:ident, $($field:ident),+)) => {
        $($crate::file::read_names_in::<$file>(&mut $v.$field, $r, $cx, $crate::ParamId::$param, Some(stringify!($kind)))?;)+
    };
    ($v:ident, $r:ident, $cx:ident; shown_refs($file:ident, $param:ident $(.$kind:ident)?, $field:ident, $index:ident)) => {
        $crate::file::read_shown_names::<$file>(
            &mut $v.$field,
            &mut $v.$index,
            $r,
            $cx,
            $crate::ParamId::$param,
            $crate::kind_name!($($kind)?),
        )?
    };
    ($v:ident, $r:ident, $cx:ident; ref_list($count:ident, $file:ident, $param:ident, $field:ident)) => {
        $v.$field = $crate::file::read_name_list::<$count, $file>($r, $cx, $crate::ParamId::$param)?
    };
    ($v:ident, $r:ident, $cx:ident; count($file:ident, $field:ident)) => {
        let count = <$file as $crate::file::FileValue>::read($r)?;
        $cx.set_count(concat!("count of ", stringify!($field)), count.into())?;
    };
    ($v:ident, $r:ident, $cx:ident; items($field:ident)) => {
        $v.$field = $crate::file::read_items(concat!("count of ", stringify!($field)), $r, $cx)?
    };
    ($v:ident, $r:ident, $cx:ident; nested($field:ident)) => {
        $crate::file::Layout::read(&mut $v.$field, $r, $cx)?
    };
    ($v:ident, $r:ident, $cx:ident; some($field:ident)) => {
        $crate::file::Layout::read($v.$field.insert(Default::default()), $r, $cx)?
    };
    ($v:ident, $r:ident, $cx:ident; rest($field:ident)) => {
        $v.$field = $cx.rest($r)?
    };
    ($v:ident, $r:ident, $cx:ident; color(RGBA, $field:ident)) => { $v.$field = $r.read_rgba()? };
    ($v:ident, $r:ident, $cx:ident; color(ARGB, $field:ident)) => { $v.$field = $r.read_argb()? };
    ($v:ident, $r:ident, $cx:ident; color(BGRA, $field:ident)) => { $v.$field = $r.read_bgra()? };
    ($v:ident, $r:ident, $cx:ident; color(ABGR, $field:ident)) => { $v.$field = $r.read_abgr()? };
    ($v:ident, $r:ident, $cx:ident; map_id($field:ident)) => {
        for (part, value) in $v.$field.iter_mut().zip($r.read_map_id_bytes(4)?) {
            *part = value;
        }
    };
    ($v:ident, $r:ident, $cx:ident; name($encoding:ident)) => {
        $v.name = $cx.take_name()
    };
    ($v:ident, $r:ident, $cx:ident; raw_name($encoding:ident)) => {
        $v.name = $cx.take_name()
    };
    ($v:ident, $r:ident, $cx:ident; text($encoding:ident, $field:ident)) => {
        $v.$field = $cx.text($r, $crate::encoding!($encoding))?.into()
    };
    ($v:ident, $r:ident, $cx:ident; kind($file:ident)) => {
        <$file as $crate::file::FileValue>::read($r)?
    };
    ($v:ident, $r:ident, $cx:ident; id($file:ident)) => {
        <$file as $crate::file::FileValue>::read($r)?
    };
    ($v:ident, $r:ident, $cx:ident; shown_id($file:ident, $field:ident)) => {
        $v.$field = <$file as $crate::file::FileValue>::read($r)?
    };
    ($v:ident, $r:ident, $cx:ident; own_id($file:ident, $field:ident)) => {
        $v.$field = <$file as $crate::file::FileValue>::read($r)?
    };
    ($v:ident, $r:ident, $cx:ident; instances($file:ident)) => {
        <$file as $crate::file::FileValue>::read($r)?
    };
    ($v:ident, $r:ident, $cx:ident; shape_kind($file:ident, $field:ident)) => {
        $v.$field = $crate::Shape::read_kind(<$file as $crate::file::FileValue>::read($r)?.into())?
    };
    ($v:ident, $r:ident, $cx:ident; simple_shape_kind($file:ident, $field:ident)) => {
        $crate::read_op!($v, $r, $cx; shape_kind($file, $field));
        $v.$field.refuse_composite()?;
    };
    ($v:ident, $r:ident, $cx:ident; shape_data($field:ident)) => {
        $crate::file::Layout::read(&mut $v.$field, $r, $cx)?
    };
    ($v:ident, $r:ident, $cx:ident; section($section:ident)) => {
        $crate::file::Sections::read_section($v, Section::$section, $r, $cx)?
    };
    ($v:ident, $r:ident, $cx:ident; offset($label:ident: $section:ident or missing)) => {
        let can_have = $crate::file::Sections::can_have($v, Section::$section);
        $cx.read_offset($r, stringify!($label), if can_have { None } else { Some(false) })?;
    };
    ($v:ident, $r:ident, $cx:ident; offset($label:ident $(: $($presence:tt)+)?)) => {
        let expected = $crate::expected!($v $($($presence)+)?);
        $cx.read_offset($r, stringify!($label), expected)?;
    };
    ($v:ident, $r:ident, $cx:ident; at($label:ident: $section:ident or missing) { $($body:tt)* }) => {
        let offset = $cx.offset(stringify!($label));
        if offset == 0 {
            $crate::param::note_missing($v, Section::$section, Section::$section as u32);
        } else if $crate::file::Sections::can_have($v, Section::$section) {
            $r.set_position($cx.start().checked_add(offset).unwrap_or(-1));
            $crate::read_ops!($v, $r, $cx; $($body)*);
        }
    };
    ($v:ident, $r:ident, $cx:ident; at($label:ident $(: $presence:ident $($optional:tt)?)?) { $($body:tt)* }) => {
        let offset = $cx.offset(stringify!($label));
        if $crate::present!($v $($presence)?) $($(&& offset != $crate::zero!($optional))?)? {
            $r.set_position($cx.start().checked_add(offset).unwrap_or(-1));
            $crate::read_ops!($v, $r, $cx; $($body)*);
        }
    };
    ($v:ident, $r:ident, $cx:ident; when($($test:tt)+) { $($body:tt)* }) => {
        if $crate::test!($r, $cx, $($test)+) {
            $crate::read_ops!($v, $r, $cx; $($body)*);
        }
    };
    ($v:ident, $r:ident, $cx:ident; when_kind($($kind:ident),*) { $($body:tt)* }) => {
        if $crate::is_kind!($v $($kind)*) {
            $crate::read_ops!($v, $r, $cx; $($body)*);
        }
    };
    ($v:ident, $r:ident, $cx:ident; unless_kind($($kind:ident),*) { $($body:tt)* }) => {
        if !$crate::is_kind!($v $($kind)*) {
            $crate::read_ops!($v, $r, $cx; $($body)*);
        }
    };
    ($v:ident, $r:ident, $cx:ident; repeat($i:ident in $count:expr) { $($body:tt)* }) => {
        for $i in 0..$count {
            $crate::read_ops!($v, $r, $cx; $($body)*);
        }
    };
    ($v:ident, $r:ident, $cx:ident; repeat($count:expr) { $($body:tt)* }) => {
        for _ in 0..$count {
            $crate::read_ops!($v, $r, $cx; $($body)*);
        }
    };
    ($v:ident, $r:ident, $cx:ident; align($size:tt)) => {};
    ($v:ident, $r:ident, $cx:ident; hook($name:ident)) => {
        hooks::$name::read($v, $r, $cx)?
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! write_op {
    ($v:ident, $w:ident, $cx:ident; fields($($field:ident),+)) => {
        $($crate::file::FileValue::write(&$v.$field, $w);)+
    };
    ($v:ident, $w:ident, $cx:ident; item($field:ident, $index:expr)) => {
        $crate::file::FileValue::write(&$v.$field[$index], $w)
    };
    ($v:ident, $w:ident, $cx:ident; cast($file:ident, $($field:ident),+)) => {
        $($crate::file::FileValue::write(&$crate::file::FileCast::<$file>::to_file(&$v.$field), $w);)+
    };
    ($v:ident, $w:ident, $cx:ident; one_of($file:ident, $field:ident, [$($option:expr),+])) => {
        $crate::write_op!($v, $w, $cx; cast($file, $field))
    };
    ($v:ident, $w:ident, $cx:ident; named($file:ident, $field:ident)) => {
        $crate::write_op!($v, $w, $cx; cast($file, $field))
    };
    ($v:ident, $w:ident, $cx:ident; flag($file:ident, $field:ident)) => {
        $crate::file::FileValue::write(&$file::from($v.$field), $w)
    };
    ($v:ident, $w:ident, $cx:ident; consts(varint: $value:expr)) => {
        $w.write_varint($value)
    };
    ($v:ident, $w:ident, $cx:ident; consts($file:ident: $($value:expr),+)) => {
        $(<$file as $crate::file::FileValue>::write(&$value, $w);)+
    };
    ($v:ident, $w:ident, $cx:ident; pattern($length:expr, $byte:expr)) => {
        $w.write_pattern($length, $byte)
    };
    ($v:ident, $w:ident, $cx:ident; any_of($file:ident, [$($option:expr),+], $written:expr)) => {
        <$file as $crate::file::FileValue>::write(&$written, $w)
    };
    ($v:ident, $w:ident, $cx:ident; ignored($file:ident: $written:expr)) => {
        <$file as $crate::file::FileValue>::write(&$written, $w)
    };
    ($v:ident, $w:ident, $cx:ident; unread($field:ident = $value:expr)) => {};
    ($v:ident, $w:ident, $cx:ident; list($count:ident, $field:ident)) => {
        $cx.check_count::<$count>($v.$field.len())?;
        $crate::file::write_list::<$count, _>($w, &$v.$field);
    };
    ($v:ident, $w:ident, $cx:ident; refs($file:ident, $param:ident.$kind:ident, $($field:ident),+)) => {
        $($crate::file::NameField::for_names(&$v.$field, |name| {
            let index = $cx.index_of($crate::ParamId::$param, Some(stringify!($kind)), name);
            $cx.check_index::<$file>(index);
            $crate::file::FileValue::write(&<$file as $crate::file::FileIndex>::from_index(index), $w);
        });)+
    };
    ($v:ident, $w:ident, $cx:ident; refs($file:ident, $param:ident, $($field:ident),+)) => {
        $($crate::file::NameField::for_names(&$v.$field, |name| {
            let index = $cx.index_of($crate::ParamId::$param, None, name);
            $cx.check_index::<$file>(index);
            $crate::file::FileValue::write(&<$file as $crate::file::FileIndex>::from_index(index), $w);
        });)+
    };
    ($v:ident, $w:ident, $cx:ident; refs_in($($args:tt)*)) => {
        $crate::write_op!($v, $w, $cx; refs($($args)*))
    };
    ($v:ident, $w:ident, $cx:ident; shown_refs($file:ident, $param:ident $(.$kind:ident)?, $field:ident, $index:ident)) => {
        $crate::write_op!($v, $w, $cx; refs($file, $param $(.$kind)?, $field))
    };
    ($v:ident, $w:ident, $cx:ident; ref_list($count:ident, $file:ident, $param:ident, $field:ident)) => {
        $cx.check_count::<$count>($v.$field.len())?;
        $crate::file::FileValue::write(&($v.$field.len() as $count), $w);
        $crate::write_op!($v, $w, $cx; refs($file, $param, $field));
    };
    ($v:ident, $w:ident, $cx:ident; count($file:ident, $field:ident)) => {
        $cx.check_count::<$file>($v.$field.len())?;
        $crate::file::FileValue::write(&($v.$field.len() as $file), $w);
    };
    ($v:ident, $w:ident, $cx:ident; items($field:ident)) => {
        for item in &$v.$field {
            $crate::file::Layout::write(item, $w, $cx)?;
        }
    };
    ($v:ident, $w:ident, $cx:ident; nested($field:ident)) => {
        $crate::file::Layout::write(&$v.$field, $w, $cx)?
    };
    ($v:ident, $w:ident, $cx:ident; some($field:ident)) => {
        $v.$field.as_ref().map_or(Ok(()), |value| $crate::file::Layout::write(value, $w, $cx))?
    };
    ($v:ident, $w:ident, $cx:ident; rest($field:ident)) => { $w.write_bytes(&$v.$field) };
    ($v:ident, $w:ident, $cx:ident; color(RGBA, $field:ident)) => { $w.write_rgba($v.$field) };
    ($v:ident, $w:ident, $cx:ident; color(ARGB, $field:ident)) => { $w.write_argb($v.$field) };
    ($v:ident, $w:ident, $cx:ident; color(BGRA, $field:ident)) => { $w.write_bgra($v.$field) };
    ($v:ident, $w:ident, $cx:ident; color(ABGR, $field:ident)) => { $w.write_abgr($v.$field) };
    ($v:ident, $w:ident, $cx:ident; map_id($field:ident)) => {
        $w.write_map_id_bytes(&$v.$field)
    };
    ($v:ident, $w:ident, $cx:ident; name($encoding:ident)) => {
        $crate::file::write_text($w, $crate::encoding!($encoding), &$crate::reambiguate(&$v.name))
    };
    ($v:ident, $w:ident, $cx:ident; raw_name($encoding:ident)) => {
        $crate::file::write_text($w, $crate::encoding!($encoding), &$v.name)
    };
    ($v:ident, $w:ident, $cx:ident; text($encoding:ident, $field:ident)) => {
        $crate::file::write_text($w, $crate::encoding!($encoding), $crate::file::TextField::as_text(&$v.$field))
    };
    ($v:ident, $w:ident, $cx:ident; kind($file:ident)) => {
        <$file as $crate::file::FileValue>::write(&($crate::Entry::kind($v).number as $file), $w)
    };
    ($v:ident, $w:ident, $cx:ident; id($file:ident)) => {
        <$file as $crate::file::FileValue>::write(&($cx.id as $file), $w)
    };
    ($v:ident, $w:ident, $cx:ident; shown_id($file:ident, $field:ident)) => {
        <$file as $crate::file::FileValue>::write(&($cx.id as $file), $w)
    };
    ($v:ident, $w:ident, $cx:ident; own_id($file:ident, $field:ident)) => {
        $crate::file::FileValue::write(&if $v.$field == -1 { $cx.id as $file } else { $v.$field }, $w)
    };
    ($v:ident, $w:ident, $cx:ident; instances($file:ident)) => {
        <$file as $crate::file::FileValue>::write(&($cx.instances(&$v.name) as $file), $w)
    };
    ($v:ident, $w:ident, $cx:ident; shape_kind($file:ident, $field:ident)) => {
        <$file as $crate::file::FileValue>::write(&($v.$field.number() as $file), $w)
    };
    ($v:ident, $w:ident, $cx:ident; simple_shape_kind($file:ident, $field:ident)) => {
        $v.$field.refuse_composite()?;
        $crate::write_op!($v, $w, $cx; shape_kind($file, $field));
    };
    ($v:ident, $w:ident, $cx:ident; shape_data($field:ident)) => {
        $crate::file::Layout::write(&$v.$field, $w, $cx)?
    };
    ($v:ident, $w:ident, $cx:ident; section($section:ident)) => {
        $crate::file::Sections::write_section($v, Section::$section, $w, $cx)?
    };
    ($v:ident, $w:ident, $cx:ident; offset($label:ident $(: $($presence:tt)+)?)) => {
        $cx.reserve_offset($w, stringify!($label))?
    };
    ($v:ident, $w:ident, $cx:ident; at($label:ident: $section:ident or missing) { $($body:tt)* }) => {
        let present = $crate::file::Sections::has($v, Section::$section)
            && !$crate::param::is_missing($v, Section::$section, Section::$section as u32, $w, $cx)?;
        $cx.fill_offset($w, stringify!($label), present)?;
        if present {
            $crate::write_ops!($v, $w, $cx; $($body)*);
        }
    };
    ($v:ident, $w:ident, $cx:ident; at($label:ident $(: $presence:ident $($optional:tt)?)?) { $($body:tt)* }) => {
        let present = $crate::present!($v $($presence)?);
        $cx.fill_offset($w, stringify!($label), present)?;
        if present {
            $crate::write_ops!($v, $w, $cx; $($body)*);
        }
    };
    ($v:ident, $w:ident, $cx:ident; when($($test:tt)+) { $($body:tt)* }) => {
        if $crate::test!($w, $cx, $($test)+) {
            $crate::write_ops!($v, $w, $cx; $($body)*);
        }
    };
    ($v:ident, $w:ident, $cx:ident; when_kind($($kind:ident),*) { $($body:tt)* }) => {
        if $crate::is_kind!($v $($kind)*) {
            $crate::write_ops!($v, $w, $cx; $($body)*);
        }
    };
    ($v:ident, $w:ident, $cx:ident; unless_kind($($kind:ident),*) { $($body:tt)* }) => {
        if !$crate::is_kind!($v $($kind)*) {
            $crate::write_ops!($v, $w, $cx; $($body)*);
        }
    };
    ($v:ident, $w:ident, $cx:ident; repeat($i:ident in $count:expr) { $($body:tt)* }) => {
        for $i in 0..$count {
            $crate::write_ops!($v, $w, $cx; $($body)*);
        }
    };
    ($v:ident, $w:ident, $cx:ident; repeat($count:expr) { $($body:tt)* }) => {
        for _ in 0..$count {
            $crate::write_ops!($v, $w, $cx; $($body)*);
        }
    };
    ($v:ident, $w:ident, $cx:ident; align(varint)) => {
        $w.pad($w.varint_size())?
    };
    ($v:ident, $w:ident, $cx:ident; align($size:literal)) => {
        $w.pad($size)?
    };
    ($v:ident, $w:ident, $cx:ident; hook($name:ident)) => {
        hooks::$name::write($v, $w, $cx)?
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! encoding {
    (utf16) => {
        $crate::Encoding::Utf16
    };
    (shift_jis) => {
        $crate::Encoding::ShiftJis
    };
    (ascii) => {
        $crate::Encoding::Ascii
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! kind_name {
    () => {
        None
    };
    ($kind:ident) => {
        Some(stringify!($kind))
    };
}

/// Whether what an offset leads to belongs to the entry.
#[doc(hidden)]
#[macro_export]
macro_rules! present {
    ($v:ident) => {
        true
    };
    ($v:ident any) => {
        true
    };
    ($v:ident shape) => {
        $v.shape.has_data()
    };
    ($v:ident $section:ident) => {
        $crate::file::Sections::has($v, Section::$section)
    };
}

/// Whether an offset has to be there, if it is checked.
#[doc(hidden)]
#[macro_export]
macro_rules! expected {
    ($v:ident any) => {
        None
    };
    ($v:ident $($presence:ident)?) => {
        Some($crate::present!($v $($presence)?))
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! zero {
    (?) => {
        0
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! test {
    ($file:ident, $cx:ident, long) => {
        $file.varint_long
    };
    ($file:ident, $cx:ident, !long) => {
        !$file.varint_long
    };
    ($file:ident, $cx:ident, version $compare:tt $version:literal) => {
        $cx.version $compare $version
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! is_kind {
    ($v:ident $($kind:ident)*) => {
        [$(stringify!($kind)),*].contains(&$crate::Entry::kind($v).name)
    };
}

/// Declares the file of a game: a struct with its params in the order of the file, their reading and writing, and
/// [`Msb`](crate::Msb), which only shows the params with a C# name. What is around the params is up to the game's
/// `SoulsFile` implementation. Fields for anything else the file says come before the params:
/// `Format::DEFAULT, also { big_endian: bool = false } => {`.
///
/// ```text
/// msb! {
///     pub struct MapFile: Format::DEFAULT => {
///         models "Models": Param<Model> = Param::default(),
///         layers "Layers": EmptyParam = EmptyParam::new(0x23, "LAYER_PARAM_ST"),
///     }
/// }
/// ```
#[macro_export]
macro_rules! msb {
    ($(#[$meta:meta])* pub struct $type:ident: $format:expr $(, also {
        $($(#[$other_meta:meta])* $other:ident: $other_type:ty = $other_default:expr),* $(,)?
    })? => {
        $($(#[$field_meta:meta])* $field:ident $($label:literal)?: $field_type:ty = $default:expr),* $(,)?
    }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $type {
            $($(#[$field_meta])* pub $field: $field_type,)*
            $($($(#[$other_meta])* pub $other: $other_type,)*)?
        }

        impl Default for $type {
            fn default() -> Self {
                Self { $($field: $default,)* $($($other: $other_default,)*)? }
            }
        }

        impl $type {
            const FORMAT: $crate::Format = $format;

            /// Reads the params, the first of which starts at the reader's position. Returns what the last one gives as
            /// the offset of the next.
            fn read_params(&mut self, r: &mut $crate::private::Reader) -> $crate::private::Result<i64> {
                use $crate::file::ReadCx;
                use $crate::FileParam;
                let mut cx = ReadCx::new(r.length());
                $(let $field = self.$field.scan(&Self::FORMAT, r, &mut cx)?;)*
                let end = r.position();
                $(self.$field.read($field, r, &mut cx)?;)*
                Ok(end)
            }

            fn write_params(
                &self,
                w: &mut $crate::private::Writer,
                collect_missing: bool,
            ) -> $crate::private::Result<Vec<$crate::MissingReference>> {
                use $crate::file::WriteCx;
                use $crate::FileParam;
                let mut cx = WriteCx::new(Self::FORMAT.last_name_wins, collect_missing);
                $(self.$field.prepare(&mut cx);)*
                let mut first = true;
                $(
                    if !std::mem::take(&mut first) {
                        let position = w.position();
                        w.fill_varint("NextParamOffset", position)?;
                    }
                    self.$field.write(&Self::FORMAT, w, &mut cx)?;
                )*
                w.fill_varint("NextParamOffset", 0)?;
                Ok(cx.into_missing())
            }
        }

        impl $crate::Msb for $type {
            fn params(&self) -> Vec<(&'static str, &dyn $crate::MsbParam)> {
                let mut params: Vec<(&str, &dyn $crate::MsbParam)> = Vec::new();
                $($(params.push(($label, &self.$field));)?)*
                params
            }

            fn params_mut(&mut self) -> Vec<(&'static str, &mut dyn $crate::MsbParam)> {
                let mut params: Vec<(&str, &mut dyn $crate::MsbParam)> = Vec::new();
                $($(params.push(($label, &mut self.$field));)?)*
                params
            }

            fn missing_references(&self) -> $crate::private::Result<Vec<$crate::MissingReference>> {
                let mut w = $crate::private::Writer::new(false);
                self.set_format(&mut w);
                self.write_params(&mut w, true)
            }
        }
    };
}
