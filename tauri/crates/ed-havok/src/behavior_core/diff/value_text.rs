use sb_havok::profile::ER;
use sb_havok::reflection::{TemplateValue, Type};
use sb_havok::Value;
use sb_io::Vector4;
use sb_params::{format_f32, format_f64};

/// A value as `ToString` of .NET writes it, but floats with five decimals at most. `None` for null.
pub(super) fn value_text(ty: Type<'static>, value: &Value) -> Option<String> {
    let row = |row: usize, v: &Vector4| {
        let columns = [v.x, v.y, v.z, v.w].map(format_f32);
        let columns = columns.iter().zip(1..).map(|(value, column)| format!("M{row}{column}:{value}"));
        format!("{{{}}}", columns.collect::<Vec<_>>().join(" "))
    };
    let matrix = |rows: &[Vector4]| {
        let rows = rows.iter().zip(1..).map(|(v, number)| row(number, v));
        format!("{{ {} }}", rows.collect::<Vec<_>>().join(" "))
    };
    Some(match value {
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Int(value) => enum_text(ty, *value).unwrap_or_else(|| value.to_string()),
        Value::UInt(value) => enum_text(ty, *value as i64).unwrap_or_else(|| value.to_string()),
        Value::Float(value) => short_float(*value),
        Value::Double(value) => format_f64(*value),
        Value::String(text) => format!("\"{}\"", text.as_ref()?),
        Value::Vector4(v) => format!("<{}>", [v.x, v.y, v.z, v.w].map(format_f32).join(", ")),
        Value::Quaternion(q) => {
            let [x, y, z, w] = [q.x, q.y, q.z, q.w].map(format_f32);
            format!("{{X:{x} Y:{y} Z:{z} W:{w}}}")
        }
        Value::Matrix3(rows) => matrix(&**rows),
        Value::Matrix4(rows) => matrix(&**rows),
        _ => return None,
    })
}

/// The name of a value of an enum, or those of its bits when it is one of flags. `None` when it has none.
fn enum_text(ty: Type<'static>, value: i64) -> Option<String> {
    let (names, has_flags) = enum_of(ty)?;
    // The types of Sekiro come without the names. C# has those of Elden Ring there too
    let names = if names.presets.is_empty() { ER.registry().get(&names.identity)? } else { names };
    // Those of C# are all 32 bits long, however few the file has
    let bits = |value: i64| value as u32;
    let mut presets: Vec<_> = names.presets.iter().map(|preset| (bits(preset.value), &*preset.name)).collect();
    presets.sort_by_key(|(value, _)| *value);
    let mut rest = bits(value);
    if !has_flags {
        return presets.iter().find(|(value, _)| *value == rest).map(|(_, name)| (*name).to_owned());
    }
    if let Some((_, name)) = presets.iter().rev().find(|(value, _)| *value == rest) {
        return Some((*name).to_owned());
    }
    let mut found = Vec::new();
    for (value, name) in presets.iter().rev().filter(|(value, _)| *value != 0) {
        if rest & value == *value {
            rest -= value;
            found.insert(0, *name);
        }
    }
    (rest == 0 && !found.is_empty()).then(|| found.join(", "))
}

/// The enum behind a type, and whether its values are flags.
fn enum_of(ty: Type<'static>) -> Option<(Type<'static>, bool)> {
    std::iter::successors(Some(ty), |ty| ty.parent()).find_map(|ty| {
        ty.data().template_parameters.iter().find_map(|parameter| match (&*parameter.name, parameter.value) {
            (name @ ("ENUM" | "BITS"), TemplateValue::Type(index)) => Some((ty.resolve(index), name == "BITS")),
            _ => None,
        })
    })
}

/// As `ToString("0.#####")` of .NET, which first rounds to seven digits, and then half up to five decimals.
fn short_float(value: f32) -> String {
    if !value.is_finite() {
        return format_f32(value);
    }
    let text = format!("{:.6e}", value.abs());
    let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let mut digits: u32 = digits.replace('.', "").parse().unwrap_or_default();
    let mut decimals = 6 - exponent.parse::<i32>().unwrap_or_default();
    while decimals > 5 && digits > 0 {
        // Only the last one that goes decides
        digits = if decimals == 6 { (digits + 5) / 10 } else { digits / 10 };
        decimals -= 1;
    }
    while decimals > 0 && digits.is_multiple_of(10) {
        digits /= 10;
        decimals -= 1;
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let mut digits = format!("{digits:0>width$}", width = decimals.max(0) as usize + 1);
    match usize::try_from(decimals) {
        Ok(0) => {}
        Ok(decimals) => digits.insert(digits.len() - decimals, '.'),
        Err(_) => digits += &"0".repeat(decimals.unsigned_abs() as usize),
    }
    sign.to_owned() + &digits
}

/// The texts that C# has for them (tauri/parity-app, HavokBehaviorCompare).
#[cfg(test)]
mod tests {
    use sb_havok::profile::{HavokProfile, DS3, SDT};
    use sb_io::Quaternion;
    use serde_json::Value as Json;

    use super::*;

    fn fixture(name: &str) -> Json {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/behavior_compare/");
        serde_json::from_slice(&std::fs::read(format!("{folder}{name}.json")).unwrap()).unwrap()
    }

    fn lines(texts: &Json) -> impl Iterator<Item = &str> {
        texts.as_array().unwrap().iter().map(|text| text.as_str().unwrap())
    }

    #[test]
    fn values() {
        let texts = fixture("values");
        for line in lines(&texts["Floats"]) {
            let (bits, expected) = line.split_once('=').unwrap();
            let value = f32::from_bits(bits.parse().unwrap());
            assert_eq!(short_float(value), expected, "{value:?}");
        }
        let vector = |x, y, z, w| Vector4 { x, y, z, w };
        let rows = [0.0, 4.0, 8.0, 12.0]
            .map(|at| vector(at + 1.0, at + 2.0, at + 3.0, if at < 12.0 { at + 4.0 } else { 0.5 }));
        let values = [
            Value::Vector4(vector(1.0, -2.5, 0.1, f32::NAN)),
            Value::Vector4(vector(1e10, 1e-7, 123456.78, -0.0)),
            Value::Quaternion(Quaternion { x: 0.0, y: 0.70710677, z: -0.0, w: 1.0 }),
            Value::Matrix4(Box::new(rows)),
            Value::Bool(true),
            Value::Bool(false),
            Value::String(Some("a \"b\"".into())),
            Value::Double(0.1),
            Value::Double(1e20),
            Value::String(None),
            Value::UInt(200),
            Value::Int(-3),
        ];
        let number = ER.registry().get("int").unwrap();
        let texts: Vec<_> = lines(&texts["Others"]).collect();
        assert_eq!(values.map(|value| value_text(number, &value).unwrap_or("none".to_owned()))[..], texts);
    }

    #[test]
    fn enums() {
        for (game, profile) in [("er", &ER), ("ds3", &DS3), ("sdt", &SDT)] as [(&str, &HavokProfile); 3] {
            let texts = fixture(game);
            for line in lines(&texts["Enums"]) {
                let (field, values) = line.split_once('|').unwrap();
                let (class, field) = field.rsplit_once('.').unwrap();
                let class = profile.registry().get(class).unwrap();
                let ty = class.field_type(&class.fields()[class.field_index(field).unwrap()]);
                for value in values.split(';') {
                    let (number, expected) = value.split_once('=').unwrap();
                    let value = Value::Int(number.parse().unwrap());
                    assert_eq!(value_text(ty, &value).unwrap(), expected, "{game} {line} {number}");
                }
            }
        }
    }
}
