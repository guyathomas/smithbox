//! The properties of a texture for the grid of `core-props`: its entry in the TPF, and what the header of its image says
//! (`TexProperties.cs`). The one object of a target is the id of the texture. The view of the target is the one that follows the
//! edits. There is nothing to revert.

use std::sync::Arc;

use sb_contract::{
    Action, AppError, Decoration, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result,
    Target, Widget,
};
use sb_core::props::{parse, step};
use sb_fields::{FieldType, Value};
use sb_settings::Localization;
use sb_texture::{format_label, get_info, is_editable};

use crate::bank::{Found, TextureBank};
use crate::edit::{change_texture, platform_name, type_name, TextureField};

/// The source for the property grid.
pub const TEXTURE: &str = "texture/texture";

/// What the reader of TPFs knows.
const FLAGS: [i32; 5] = [0, 1, 2, 3, 0x80];

/// There are no commands: those are the `props/...` of `core-props`.
pub fn register(r: &mut Registry) {
    r.provider(TEXTURE, Arc::new(TextureProperties));
}

struct TextureProperties;

/// The fields that can be edited, by the paths of their rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Format,
    Flags1,
    FloatUnk00,
    Float(usize),
}

impl Field {
    fn parse(path: &str) -> Option<Self> {
        Some(match path {
            "Name" => Self::Name,
            "Format" => Self::Format,
            "Flags1" => Self::Flags1,
            "FloatStruct.Unk00" => Self::FloatUnk00,
            path => Self::Float(path.strip_prefix("FloatStruct.Values[")?.strip_suffix(']')?.parse().ok()?),
        })
    }
}

fn texture_of(target: &Target) -> Result<u32> {
    match target.objects[..] {
        [texture] => Ok(texture),
        _ => Err(AppError::invalid("One texture is shown at a time")),
    }
}

fn find<'a>(project: &'a Project, target: &Target) -> Result<Found<'a>> {
    project.parts.get::<TextureBank>()?.texture(texture_of(target)?)
}

impl PropertyProvider for TextureProperties {
    fn rows(&self, project: &Project, target: &Target, _: &[String]) -> Result<Vec<PropertyRow>> {
        let found = find(project, target)?;
        Ok(rows(&found, &project.shared.get::<Localization>()))
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let found = find(project, target)?;
        let words = project.shared.get::<Localization>();
        let Some(field) = new_value(&found, edit, &words)? else { return Ok(None) };
        let label = rows(&found, &words).into_iter().find(|row| row.path == edit.path()).map(|row| row.label);
        let name = format!("{}: {}", found.texture.name, label.unwrap_or_default());
        // A target without a view is that of a tool, which follows nothing
        let view = target.view.unwrap_or(u32::MAX);
        let action = change_texture(project, view, texture_of(target)?, name, vec![field])?;
        Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![find(project, target)?.container.doc])
    }
}

fn rows(found: &Found, words: &Localization) -> Vec<PropertyRow> {
    let (texture, tpf) = (found.texture, &*found.tpf.tpf);
    let can_edit = is_editable(Some(tpf));
    let info = get_info(tpf, texture);
    let number = || Widget::Number { step: Some(1.0) };
    let text = || Widget::Text { multiline: false };
    let row = |path: &str, key: &str, widget: Widget, text: String| PropertyRow {
        label: words.get(key).to_owned(),
        help: words.get(&format!("{key}_TT")).to_owned(),
        read_only: !can_edit,
        ..PropertyRow::new(path, widget, text)
    };
    let shown = |path: &str, key: &str, value: String| PropertyRow { read_only: true, ..row(path, key, text(), value) };

    let flags = if can_edit { texture.flags1.to_string() } else { format!("0x{:02X}", texture.flags1) };
    let mut rows = vec![
        row("Name", "TEXVIEW_Properties_Texture_Name", text(), texture.name.clone()),
        row("Format", "TEXVIEW_Properties_Texture_Format_Byte", number(), texture.format.to_string()),
        // Its few values aren't in a row, so it can't be dragged
        row("Flags1", "TEXVIEW_Properties_Texture_Flags1", Widget::Number { step: None }, flags),
        shown("Type", "TEXVIEW_Properties_Texture_Type", type_name(texture.r#type).to_owned()),
        shown("Mipmaps", "TEXVIEW_Properties_Texture_Mipmaps", texture.mipmaps.to_string()),
    ];
    if info.readable {
        let size = format!("{} x {}, {} mips", info.width, info.height, info.mip_levels);
        let header = if info.dx10_header { "DX10" } else { "legacy" };
        let format = format!("{} ({header} header)", format_label(info.format));
        rows.push(shown("Size", "TEXVIEW_Properties_Texture_DDS_Size", size));
        rows.push(shown("ImageFormat", "TEXVIEW_Properties_Texture_DDS_Format", format));
    }
    let size = format!("{} bytes", with_groups(texture.bytes.len()));
    rows.push(shown("DataSize", "TEXVIEW_Properties_Texture_Data_Size", size));
    if let Some(floats) = &texture.float_struct {
        let help = words.get("TEXVIEW_Properties_Texture_FloatStruct_TT");
        let unk00 = row(
            "FloatStruct.Unk00",
            "TEXVIEW_Properties_Texture_FloatStruct_Unk00",
            number(),
            floats.unk00.to_string(),
        );
        rows.push(PropertyRow { help: help.to_owned(), ..unk00 });
        rows.extend(floats.values.iter().enumerate().map(|(index, value)| PropertyRow {
            label: words.format("TEXVIEW_Properties_Texture_FloatStruct_Value", &[&index]),
            help: help.to_owned(),
            read_only: !can_edit,
            ..PropertyRow::new(
                format!("FloatStruct.Values[{index}]"),
                Widget::Number { step: Some(0.1) },
                value.to_string(),
            )
        }));
    }
    if !can_edit {
        let platform = platform_name(tpf.platform);
        let text = words.format("TEXVIEW_TexImport_Read_Only_Platform", &[&platform]);
        rows[0].decorations.push(Decoration::Warning { text, tip: None });
    }
    rows
}

/// `1234567` is `1,234,567`.
fn with_groups(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The value that an edit gives a field. `None` when it leaves the field as it is.
fn new_value(found: &Found, edit: &PropertyEdit, words: &Localization) -> Result<Option<TextureField>> {
    let refuse = |key: &str| Err(AppError::invalid(words.get(key)));
    let no_field = || AppError::not_found(words.format("PROPS_No_Field", &[&edit.path()]));
    let Some(field) = Field::parse(edit.path()) else {
        return match rows(found, words).iter().any(|row| row.path == edit.path()) {
            true => refuse("PROPS_Read_Only"),
            false => Err(no_field()),
        };
    };
    let texture = found.texture;
    let floats = || texture.float_struct.as_ref().ok_or_else(no_field);
    let (ty, old) = match field {
        Field::Name => (FieldType::String, Value::String(texture.name.clone())),
        Field::Format => (FieldType::I32, Value::I32(texture.format.into())),
        Field::Flags1 => (FieldType::I32, Value::I32(texture.flags1.into())),
        Field::FloatUnk00 => (FieldType::I32, Value::I32(floats()?.unk00)),
        Field::Float(index) => (FieldType::F32, Value::F32(*floats()?.values.get(index).ok_or_else(no_field)?)),
    };
    let new = match edit {
        PropertyEdit::Set { text, .. } => {
            let Some(text) = text.first().and_then(Option::as_ref) else { return Ok(None) };
            if field == Field::Name {
                // One that is only spaces is no name
                let name = Some(text.trim()).filter(|name| !name.is_empty() && *text != texture.name);
                return Ok(name.map(|name| TextureField::Name(name.to_owned())));
            }
            parse(&ty, text, words)?
        }
        PropertyEdit::Step { steps, .. } if !matches!(field, Field::Name | Field::Flags1) => {
            let size = if ty == FieldType::F32 { 0.1 } else { 1.0 };
            step(&ty, &old, *steps, size, None, words)?
        }
        PropertyEdit::Revert { .. } => return refuse("PROPS_No_Vanilla"),
        _ => return refuse("PROPS_Read_Only"),
    };
    Ok(Some(match (field, new) {
        (Field::Format, Value::I32(format)) => TextureField::Format(format.clamp(0, 255) as u8),
        (Field::Flags1, Value::I32(flags)) => match FLAGS.contains(&flags) {
            true => TextureField::Flags1(flags as u8),
            false => return Err(AppError::invalid(words.format("PROPS_Invalid_Option", &[&flags]))),
        },
        (Field::FloatUnk00, Value::I32(value)) => TextureField::FloatUnk00(value),
        (Field::Float(index), Value::F32(value)) => TextureField::Float(index, value),
        _ => return Err(no_field()),
    }))
}
