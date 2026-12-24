//! The texts of values, and how they are edited (`GparamPropertyEditor.cs`).

use sb_contract::props::Widget;
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_core::props;
use sb_fields::{FieldType, Value as FieldValue};
use sb_io::Color;
use sb_project::project_model::ProjectModel;
use sb_settings::{ColorEditDisplayMode, GparamEditorSettings, Localization, Settings};

use crate::gparam_core::{Field, GparamAnnotations, Group, Value, ValueType};

/// How the values of a field are shown and edited.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Style {
    Plain,
    /// A number that is a check box: anything above 0 is on.
    Switch,
    /// Four floats with a picker. The texts are times 255 for [`ColorEditDisplayMode::RGB`].
    FloatColor(ColorEditDisplayMode),
    /// Four bytes. Dark Souls II has red and blue the other way round.
    ByteColor {
        is_bgr: bool,
    },
}

impl Style {
    pub fn of(project: &Project, group: &Group, field: &Field) -> Result<Self> {
        let settings = project.shared.get::<Settings>();
        let settings = &settings.gparam_editor;
        Ok(match field.value_type {
            ValueType::Vec4 if settings.GparamEditor_Value_List_Display_Color_Edit_V4 => {
                Self::FloatColor(settings.GparamEditor_Color_Edit_Mode)
            }
            ValueType::Color => {
                let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
                Self::ByteColor { is_bgr: matches!(game, ProjectType::DS2 | ProjectType::DS2S) }
            }
            ty if is_integer(ty) && is_boolean(project, settings, group, field)? => Self::Switch,
            _ => Self::Plain,
        })
    }

    pub fn widget(self, ty: ValueType) -> Widget {
        let vector = |labels: &[&str]| Widget::Vector {
            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
            step: Some(0.1),
        };
        match self {
            Self::Switch => Widget::Bool,
            // The page draws it: the parts are those of the colour, not those of the value
            Self::FloatColor(ColorEditDisplayMode::HSV) => {
                Widget::Custom { name: "gparam-hsv".to_owned(), data: serde_json::Value::Null }
            }
            Self::FloatColor(ColorEditDisplayMode::RGB) | Self::ByteColor { .. } => {
                Widget::Color { alpha: true, max: 255.0 }
            }
            Self::FloatColor(_) => Widget::Color { alpha: true, max: 1.0 },
            Self::Plain => match ty {
                ValueType::Bool => Widget::Bool,
                ValueType::String => Widget::Text { multiline: false },
                ValueType::Vec2 => vector(&["X", "Y"]),
                ValueType::Vec3 => vector(&["X", "Y", "Z"]),
                ValueType::Vec4 => vector(&["X", "Y", "Z", "W"]),
                ty => Widget::Number { step: props::step_size(&part_type(ty)) },
            },
        }
    }

    /// One text for each part.
    pub fn texts(self, value: &Value) -> Vec<String> {
        if self == Self::Switch {
            let is_on = parts(value).first().and_then(FieldValue::as_integer).is_some_and(|number| number > 0);
            return vec![props::format(&FieldValue::Bool(is_on))];
        }
        let mut parts = parts(value);
        if self == (Self::ByteColor { is_bgr: true }) {
            parts.swap(0, 2);
        }
        let text = |part: &FieldValue| match (self, part) {
            (Self::FloatColor(ColorEditDisplayMode::RGB), FieldValue::F32(part)) => (part * 255.0).round().to_string(),
            _ => props::format(part),
        };
        parts.iter().map(text).collect()
    }

    /// The value with the parts that a person typed. Without a text a part stays, and also when it is the one that is shown: that
    /// can be rounded.
    pub fn with_texts(self, value: &Value, texts: &[Option<String>], words: &Localization) -> Result<Value> {
        let shown = self.texts(value);
        if texts.len() != shown.len() {
            let text = texts.iter().flatten().map(String::as_str).collect::<Vec<_>>().join(", ");
            return Err(AppError::invalid(words.format("PROPS_Invalid_Value", &[&text])));
        }
        let mut parts = parts(value);
        let ty = part_type(value.value_type());
        for (at, (text, shown)) in texts.iter().zip(&shown).enumerate() {
            let Some(text) = text.as_ref().filter(|text| *text != shown) else { continue };
            let at = if self == (Self::ByteColor { is_bgr: true }) && at < 3 { 2 - at } else { at };
            parts[at] = match self {
                Self::Switch => {
                    let is_on = props::parse(&FieldType::Bool, text, words)? == FieldValue::Bool(true);
                    props::parse(&ty, if is_on { "1" } else { "0" }, words)?
                }
                _ => match (self, props::parse(&ty, text, words)?) {
                    (Self::FloatColor(ColorEditDisplayMode::RGB), FieldValue::F32(part)) => {
                        FieldValue::F32(part / 255.0)
                    }
                    (_, part) => part,
                },
            };
        }
        Ok(joined(value, parts))
    }

    /// The value after a drag of one part.
    pub fn stepped(self, value: &Value, part: u32, steps: f64, words: &Localization) -> Result<Value> {
        let ty = part_type(value.value_type());
        let mut parts = parts(value);
        let wrong = || AppError::invalid(words.format("PROPS_Invalid_Value", &[&steps]));
        let size = props::step_size(&ty).filter(|_| self == Self::Plain).ok_or_else(wrong)?;
        let part = parts.get_mut(part as usize).ok_or_else(wrong)?;
        *part = props::step(&ty, part, steps, size, None, words)?;
        Ok(joined(value, parts))
    }
}

fn is_integer(ty: ValueType) -> bool {
    use ValueType::*;
    matches!(ty, Sbyte | Short | Int | Long | Byte | Ushort | Uint | Ulong)
}

fn is_boolean(project: &Project, settings: &GparamEditorSettings, group: &Group, field: &Field) -> Result<bool> {
    let annotations = project.parts.get::<GparamAnnotations>()?;
    let field = annotations.field(&settings.GparamEditor_Annotation_Language, &group.key, &field.key);
    Ok(field.is_some_and(|field| field.is_boolean))
}

/// The type of a value, or that of its parts.
fn part_type(ty: ValueType) -> FieldType {
    match ty {
        ValueType::Sbyte => FieldType::I8,
        ValueType::Short => FieldType::I16,
        ValueType::Int => FieldType::I32,
        ValueType::Long => FieldType::I64,
        ValueType::Byte | ValueType::Color => FieldType::U8,
        ValueType::Ushort => FieldType::U16,
        ValueType::Uint => FieldType::U32,
        ValueType::Ulong => FieldType::U64,
        ValueType::Float | ValueType::Vec2 | ValueType::Vec3 | ValueType::Vec4 => FieldType::F32,
        ValueType::Double => FieldType::F64,
        ValueType::Bool => FieldType::Bool,
        ValueType::String => FieldType::String,
    }
}

pub(crate) fn parts(value: &Value) -> Vec<FieldValue> {
    let floats = |parts: &[f32]| parts.iter().map(|part| FieldValue::F32(*part)).collect();
    vec![match value {
        Value::Sbyte(value) => FieldValue::I8(*value),
        Value::Short(value) => FieldValue::I16(*value),
        Value::Int(value) => FieldValue::I32(*value),
        Value::Long(value) => FieldValue::I64(*value),
        Value::Byte(value) => FieldValue::U8(*value),
        Value::Ushort(value) => FieldValue::U16(*value),
        Value::Uint(value) => FieldValue::U32(*value),
        Value::Ulong(value) => FieldValue::U64(*value),
        Value::Float(value) => FieldValue::F32(*value),
        Value::Double(value) => FieldValue::F64(*value),
        Value::Bool(value) => FieldValue::Bool(*value),
        Value::String(value) => FieldValue::String(value.clone()),
        Value::Vec2(value) => return floats(&[value.x, value.y]),
        Value::Vec3(value) => return floats(&[value.x, value.y, value.z]),
        Value::Vec4(value) => return floats(&[value.x, value.y, value.z, value.w]),
        Value::Color(value) => return [value.r, value.g, value.b, value.a].map(FieldValue::U8).to_vec(),
    }]
}

/// The other way round from [`parts`]. What doesn't fit stays as it was.
fn joined(old: &Value, parts: Vec<FieldValue>) -> Value {
    let mut value = old.clone();
    for (at, part) in parts.into_iter().enumerate() {
        match (&mut value, part) {
            (Value::Sbyte(value), FieldValue::I8(part)) => *value = part,
            (Value::Short(value), FieldValue::I16(part)) => *value = part,
            (Value::Int(value), FieldValue::I32(part)) => *value = part,
            (Value::Long(value), FieldValue::I64(part)) => *value = part,
            (Value::Byte(value), FieldValue::U8(part)) => *value = part,
            (Value::Ushort(value), FieldValue::U16(part)) => *value = part,
            (Value::Uint(value), FieldValue::U32(part)) => *value = part,
            (Value::Ulong(value), FieldValue::U64(part)) => *value = part,
            (Value::Float(value), FieldValue::F32(part)) => *value = part,
            (Value::Double(value), FieldValue::F64(part)) => *value = part,
            (Value::Bool(value), FieldValue::Bool(part)) => *value = part,
            (Value::String(value), FieldValue::String(part)) => *value = part,
            (Value::Vec2(value), FieldValue::F32(part)) => *[&mut value.x, &mut value.y][at] = part,
            (Value::Vec3(value), FieldValue::F32(part)) => *[&mut value.x, &mut value.y, &mut value.z][at] = part,
            (Value::Vec4(value), FieldValue::F32(part)) => {
                *[&mut value.x, &mut value.y, &mut value.z, &mut value.w][at] = part;
            }
            (Value::Color(value), FieldValue::U8(part)) => {
                *[&mut value.r, &mut value.g, &mut value.b, &mut value.a][at] = part;
            }
            _ => {}
        }
    }
    value
}

/// `Convert.ToString`, for the clipboard.
pub(super) fn to_text(value: &Value) -> String {
    let vector = || {
        let parts: Vec<_> = parts(value).iter().map(props::format).collect();
        format!("<{}>", parts.join(", "))
    };
    match value {
        Value::Vec2(_) | Value::Vec3(_) | Value::Vec4(_) => vector(),
        Value::Color(Color { r, g, b, a }) => format!("Color [A={a}, R={r}, G={g}, B={b}]"),
        value => props::format(&parts(value)[0]),
    }
}
