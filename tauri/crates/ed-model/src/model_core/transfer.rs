//! The Data Transfer file: dummies and materials taken out of one model, to be added to another. `FlverData.cs`

use std::fmt;
use std::str::FromStr;

use sb_contract::{AppError, Result};
use sb_project::vfs::Text;
use sb_settings::json;
use serde::de::{DeserializeOwned, Error, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;

/// Objects of a JSON file as `System.Text.Json` reads and writes them: members can be missing or unknown, their names
/// are case-sensitive, and of two equal ones the last counts.
macro_rules! json_objects {
    ($($(#[$outer:meta])* $name:ident { $($(#[$inner:meta])* $field:ident $key:literal: $type:ty,)* })*) => {$(
        $(#[$outer])*
        #[derive(Debug, Clone, PartialEq, ::serde::Serialize)]
        pub struct $name { $($(#[$inner])* #[serde(rename = $key)] pub $field: $type,)* }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(from: D) -> ::std::result::Result<Self, D::Error> {
                $crate::model_core::transfer::read_object(from)
            }
        }

        impl $crate::model_core::transfer::Object for $name {
            fn read_member<'de, A: ::serde::de::MapAccess<'de>>(
                &mut self,
                name: &str,
                from: &mut A,
            ) -> ::std::result::Result<bool, A::Error> {
                match name {
                    $($key => self.$field = $crate::model_core::transfer::Member::read(from)?,)*
                    _ => return Ok(false),
                }
                Ok(true)
            }
        }
    )*};
}
pub(super) use json_objects;

json_objects! {
    TransferFile {
        format "Format": String,
        version "Version": i32,
        /// The game and model the data came from, for the import summary.
        game "Game": Option<String>,
        source_model "SourceModel": Option<String>,
        dummies "Dummies": Vec<TransferDummy>,
        materials "Materials": Vec<TransferMaterial>,
    }

    /// Bones are named, as indices differ between models.
    #[derive(Default)]
    TransferDummy {
        reference_id "ReferenceID": i16,
        /// In the parent bone's space, as in the FLVER.
        position "Position": Option<Vec<f32>>,
        forward "Forward": Option<Vec<f32>>,
        upward "Upward": Option<Vec<f32>>,
        parent_bone "ParentBone": Option<String>,
        attach_bone "AttachBone": Option<String>,
        /// Alpha, red, green, blue.
        color "Color": Option<Vec<i32>>,
        follow_attach_bone "FollowAttachBone": bool,
        use_upward_vector "UseUpwardVector": bool,
        unk30 "Unk30": i32,
        unk34 "Unk34": i32,
    }

    #[derive(Default)]
    TransferMaterial {
        name "Name": Option<String>,
        mtd "MTD": Option<String>,
        textures "Textures": Vec<TransferTexture>,
        gx "GX": Option<TransferGxList>,
    }

    #[derive(Default)]
    TransferTexture {
        param_name "ParamName": Option<String>,
        path "Path": Option<String>,
        tiling_scale "TilingScale": Option<Vec<f32>>,
        tiling_type_u "TilingTypeU": i32,
        tiling_type_v "TilingTypeV": i32,
        unk14 "Unk14": f32,
        unk18 "Unk18": f32,
        unk1c "Unk1C": f32,
    }

    #[derive(Default)]
    TransferGxList {
        terminator_id "TerminatorID": i32,
        terminator_length "TerminatorLength": i32,
        items "Items": Vec<TransferGxItem>,
    }

    #[derive(Default)]
    TransferGxItem {
        id "ID": Option<String>,
        unk04 "Unk04": i32,
        /// Base64.
        data "Data": Option<String>,
    }
}

const FORMAT: &str = "SmithboxModelData";

impl Default for TransferFile {
    fn default() -> Self {
        Self {
            format: FORMAT.to_owned(),
            version: 1,
            game: None,
            source_model: None,
            dummies: Vec::new(),
            materials: Vec::new(),
        }
    }
}

impl TransferFile {
    pub fn read(data: &[u8], text: &Text) -> Result<Self> {
        let json = json::decode(data);
        check_depth(&json)?;
        let file: Option<Self> = serde_json::from_str(&json)?;
        file.filter(|file| file.format == FORMAT)
            .ok_or_else(|| AppError::invalid(text("MODEL_Transfer_Not_Transfer_File", &[])))
    }

    /// Fails with an infinite number or NaN, which JSON doesn't have.
    pub fn write(&self) -> Result<Vec<u8>> {
        let vectors = self.dummies.iter().flat_map(|dummy| [&dummy.position, &dummy.forward, &dummy.upward]);
        let textures = || self.materials.iter().flat_map(|material| &material.textures);
        let vectors = vectors.chain(textures().map(|texture| &texture.tiling_scale)).flatten().flatten().copied();
        let mut numbers = vectors.chain(textures().flat_map(|texture| [texture.unk14, texture.unk18, texture.unk1c]));
        if let Some(number) = numbers.find(|number| !number.is_finite()) {
            return Err(AppError::invalid(format!("JSON can't hold the number {number}")));
        }
        Ok(json::to_string(self, json::Encoder::Default)?.into_bytes())
    }
}

/// `System.Text.Json` reads 64 objects and lists inside each other, also where it skips them.
fn check_depth(json: &str) -> Result<()> {
    let (mut depth, mut in_string, mut is_escaped) = (0_usize, false, false);
    for byte in json.bytes() {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' => is_escaped = in_string,
            b'"' => in_string = !in_string,
            b'{' | b'[' if !in_string => depth += 1,
            b'}' | b']' if !in_string => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth > 64 {
            return Err(AppError::invalid("The JSON is nested too deeply"));
        }
    }
    Ok(())
}

pub(super) trait Object: Default {
    /// Reads the value of a member, or returns false if there is none of this name.
    fn read_member<'de, A: MapAccess<'de>>(&mut self, name: &str, from: &mut A) -> Result<bool, A::Error>;
}

pub(super) fn read_object<'de, T: Object, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
    struct Reader<T>(T);

    impl<'de, T: Object> Visitor<'de> for Reader<T> {
        type Value = T;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut from: A) -> Result<T, A::Error> {
            let mut object = self.0;
            while let Some(name) = from.next_key::<String>()? {
                if !object.read_member(&name, &mut from)? {
                    from.next_value::<IgnoredAny>()?;
                }
            }
            Ok(object)
        }
    }

    from.deserialize_map(Reader(T::default()))
}

pub(super) trait Member: Sized {
    fn read<'de, A: MapAccess<'de>>(from: &mut A) -> Result<Self, A::Error>;
}

macro_rules! members {
    ($([$($generic:tt)*] $type:ty as $read:ty => $convert:expr;)*) => {$(
        impl<$($generic)*> Member for $type {
            fn read<'de, A: MapAccess<'de>>(from: &mut A) -> Result<Self, A::Error> {
                from.next_value::<$read>().map($convert)
            }
        }
    )*};
}

members! {
    [] bool as bool => |value| value;
    [] i16 as Number<i16> => |number| number.0;
    [] i32 as Number<i32> => |number| number.0;
    [] f32 as Number<f32> => |number| number.0;
    // What reads these files treats a null as an empty text or list
    [] String as Option<String> => Option::unwrap_or_default;
    [T: Object + DeserializeOwned] Vec<T> as Option<Vec<T>> => Option::unwrap_or_default;
    [] Option<String> as Option<String> => |text| text;
    [T: Object + DeserializeOwned] Option<T> as Option<T> => |object| object;
    [T: FromStr] Option<Vec<T>> as Option<Vec<Number<T>>> =>
        |list| list.map(|list| list.into_iter().map(|number| number.0).collect());
}

/// Serde reads a float beyond the range as an error and `-0` as a float; C# has infinity and 0.
struct Number<T>(T);

impl<'de, T: FromStr> Deserialize<'de> for Number<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = <&RawValue>::deserialize(from)?.get();
        text.parse().map(Self).map_err(|_| D::Error::custom(format!("{text} isn't a number of the right kind")))
    }
}
