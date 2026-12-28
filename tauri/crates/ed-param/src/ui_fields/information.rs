//! Requested only when the Information submenu is opened. The hovered row and the
//! column path identify a field even if the view changes or the internal name repeats.
use sb_contract::{AppError, Project, Registry, Result};
use sb_params::{DefType, Field};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::fields::Fields;
use super::provider::Object;
use crate::assets::ParamAssets;
use crate::bank::ParamBanks;

pub(super) fn register(r: &mut Registry) {
    r.query("param/fields/information", information);
}

#[derive(Deserialize, TS)]
struct DescribeParamField {
    row: u32,
    path: String,
}

#[derive(Serialize, TS)]
struct ParamFieldInformation {
    name: String,
    description: Option<String>,
    attributes: Option<ParamFieldAttributes>,
}

#[derive(Serialize, TS)]
struct ParamFieldAttributes {
    /// The storage type, as displayed by ImGui_DisplayPropertyInfo.
    kind: String,
    length: Option<i32>,
    bits: Option<i32>,
    range: Option<(String, String)>,
}

fn attributes(field: &Field) -> ParamFieldAttributes {
    use DefType::*;
    let limits = |min: &dyn std::fmt::Display, max: &dyn std::fmt::Display| Some((min.to_string(), max.to_string()));
    let (name, range) = match field.display_type {
        S8 => ("SByte", limits(&i8::MIN, &i8::MAX)),
        U8 | Dummy8 => ("Byte", limits(&u8::MIN, &u8::MAX)),
        S16 => ("Int16", limits(&i16::MIN, &i16::MAX)),
        U16 => ("UInt16", limits(&u16::MIN, &u16::MAX)),
        S32 | B32 => ("Int32", limits(&i32::MIN, &i32::MAX)),
        U32 => ("UInt32", limits(&u32::MIN, &u32::MAX)),
        F32 | Angle32 => ("Single", limits(&sb_params::format_f32(f32::MIN), &sb_params::format_f32(f32::MAX))),
        F64 => ("Double", limits(&sb_params::format_f64(f64::MIN), &sb_params::format_f64(f64::MAX))),
        FixStr | FixStrW => ("String", None),
    };
    let bits = (1..=32).contains(&field.bit_size).then_some(field.bit_size);
    let array = bits.is_none() && matches!(field.display_type, Dummy8 | FixStr | FixStrW);
    ParamFieldAttributes {
        kind: name.to_owned(),
        bits,
        length: (array && field.array_length > 0).then_some(field.array_length),
        range: match bits {
            Some(bits) => limits(&0, &((1_u64 << bits) - 1)),
            None => range,
        },
    }
}

fn information(project: &Project, args: DescribeParamField) -> Result<ParamFieldInformation> {
    let object = Object::find(project.parts.get::<ParamBanks>()?, args.row)?;
    let settings = project.shared.get::<Settings>();
    let settings = &settings.param_editor;
    let words = project.shared.get::<Localization>();
    let assets = project.parts.get::<ParamAssets>()?;
    let fields = Fields::new(assets, settings, &words, object.def()?, object.columns());
    let index = fields
        .paths
        .iter()
        .position(|path| path == &args.path)
        .ok_or_else(|| AppError::not_found(format!("There is no field \"{}\"", args.path)))?;
    let field = fields.field(index);
    let mut name = field.internal_name.clone();
    let mut description = None;
    if let Some(annotation) = fields.annotation(index) {
        if !annotation.name.trim().is_empty() && annotation.name != name {
            name.push_str("  /  ");
            name.push_str(&annotation.name);
        }
        if settings.ParamEditor_Field_Context_Display_Field_Description {
            description = Some(annotation.description.trim().to_owned());
        }
    }
    if settings.ParamEditor_Field_Context_Display_Field_Description && description.as_deref().is_none_or(str::is_empty)
    {
        description = Some(words.get("PARAM_FieldWindow_Context_No_Desc").to_owned());
    }
    Ok(ParamFieldInformation {
        name,
        description,
        attributes: settings.ParamEditor_Field_Context_Display_Field_Attributes.then(|| attributes(field)),
    })
}
