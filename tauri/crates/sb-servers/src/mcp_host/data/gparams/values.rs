use super::super::super::source::{components, vector};
use super::*;
use sb_io::{Color, Vector2, Vector3, Vector4};
use sb_params::{format_f32, format_f64};

pub(super) fn class(t: ValueType) -> &'static str {
    use ValueType::*;
    match t {
        Sbyte => "SByte",
        Short => "Int16",
        Int => "Int32",
        Long => "Int64",
        Byte => "Byte",
        Ushort => "UInt16",
        Uint => "UInt32",
        Ulong => "UInt64",
        Float => "Single",
        Double => "Double",
        Bool => "Boolean",
        Vec2 => "Vector2",
        Vec3 => "Vector3",
        Vec4 => "Vector4",
        Color => "Color",
        String => "String",
    }
}

pub(super) fn parse(ty: ValueType, text: &str, target: &str) -> ToolResult<Cell> {
    let invalid = || ToolError::new(format!("'{text}' is not a valid {} value for {target}.", class(ty)));
    let s = text.trim();
    Ok(match ty {
        ValueType::Sbyte => Cell::Sbyte(s.parse().map_err(|_| invalid())?),
        ValueType::Short => Cell::Short(s.parse().map_err(|_| invalid())?),
        ValueType::Int => Cell::Int(s.parse().map_err(|_| invalid())?),
        ValueType::Long => Cell::Long(s.parse().map_err(|_| invalid())?),
        ValueType::Byte => Cell::Byte(s.parse().map_err(|_| invalid())?),
        ValueType::Ushort => Cell::Ushort(s.parse().map_err(|_| invalid())?),
        ValueType::Uint => Cell::Uint(s.parse().map_err(|_| invalid())?),
        ValueType::Ulong => Cell::Ulong(s.parse().map_err(|_| invalid())?),
        ValueType::Float => Cell::Float(s.parse().map_err(|_| invalid())?),
        ValueType::Double => Cell::Double(s.parse().map_err(|_| invalid())?),
        ValueType::Bool => Cell::Bool(match s.to_ascii_lowercase().as_str() {
            "true" | "1" => true,
            "false" | "0" => false,
            _ => return Err(invalid()),
        }),
        ValueType::Vec2 => {
            let [x, y] = components(s).ok_or_else(invalid)?;
            Cell::Vec2(Vector2::new(x, y))
        }
        ValueType::Vec3 => {
            let [x, y, z] = components(s).ok_or_else(invalid)?;
            Cell::Vec3(Vector3::new(x, y, z))
        }
        ValueType::Vec4 => {
            let [x, y, z, w] = components(s).ok_or_else(invalid)?;
            Cell::Vec4(Vector4::new(x, y, z, w))
        }
        ValueType::Color => {
            let color = || {
                ToolError::new(format!(
                    "'{text}' is not a colour for {target}: give 'r, g, b' or 'r, g, b, a', each 0-255."
                ))
            };
            let mut p =
                s.split([',', ' ', ';']).filter(|s| !s.is_empty()).map(|s| s.trim().parse::<u8>().map_err(|_| color()));
            let [r, g, b, a] = [
                p.next().ok_or_else(color)??,
                p.next().ok_or_else(color)??,
                p.next().ok_or_else(color)??,
                p.next().transpose()?.unwrap_or(255),
            ];
            if p.next().is_some() {
                return Err(color());
            }
            Cell::Color(Color { r, g, b, a })
        }
        ValueType::String => Cell::String(text.to_owned()),
    })
}

pub(super) fn format(value: &Cell) -> String {
    use Cell::*;
    match value {
        Sbyte(v) => v.to_string(),
        Short(v) => v.to_string(),
        Int(v) => v.to_string(),
        Long(v) => v.to_string(),
        Byte(v) => v.to_string(),
        Ushort(v) => v.to_string(),
        Uint(v) => v.to_string(),
        Ulong(v) => v.to_string(),
        Float(v) => format_f32(*v),
        Double(v) => format_f64(*v),
        Bool(v) => v.to_string(),
        Vec2(v) => vector(&[v.x, v.y]),
        Vec3(v) => vector(&[v.x, v.y, v.z]),
        Vec4(v) => vector(&[v.x, v.y, v.z, v.w]),
        Color(v) => format!("{}, {}, {}, {}", v.r, v.g, v.b, v.a),
        String(v) => v.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn representations_round_trip() {
        for ty in ValueType::ALL {
            let cell = ty.default_value();
            assert_eq!(parse(*ty, &format(&cell), "G.F").unwrap(), cell);
        }
        let color = |s: &str| parse(ValueType::Color, s, "G.F").map(|v| format(&v));
        assert_eq!(color("11; 22 33").unwrap(), "11, 22, 33, 255");
        assert!(color("1, 2, 3, 256").is_err());
        assert!(color("1, 2, 3, 4, 5").is_err());
        assert!(parse(ValueType::Vec4, "1, 2, 3", "G.F").is_err());
        assert_eq!(format(&parse(ValueType::Vec2, "  1.25;-2.5 ", "G.F").unwrap()), "1.25, -2.5");
    }
}
