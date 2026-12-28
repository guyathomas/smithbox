//! The games put the shadow flags either on Part itself or on one of its
//! records. Activate both the flag and its override when that exists.
use ed_map::entities::find_field;
use sb_contract::Result;
use sb_fields::{NodeMut, Object, Value};

fn flag(object: &mut dyn Object, key: &str) -> Result<()> {
    if let Some(path) = find_field(object, key) {
        let value = match path.get(object)? {
            Value::Bool(_) => Value::Bool(true),
            Value::U8(_) | Value::I8(_) | Value::I32(_) => Value::I32(1),
            _ => return Ok(()),
        };
        path.set(object, value)?;
    }
    Ok(())
}

fn fill(record: &mut dyn Object, field: &str, bits: u32) -> Result<()> {
    if let Ok(Value::Array(values)) = sb_fields::get(record, field) {
        sb_fields::set(record, field, Value::Array(vec![Value::U32(bits); values.len()]))?;
    }
    Ok(())
}

pub fn shadow_only(part: &mut dyn Object) -> Result<()> {
    flag(part, "IsShadowOnly")?;
    flag(part, "OverrideShadowOnly")?;
    // The engines with alternate groups interpret an all-empty mask as
    // always drawn. On the older engines every bit must instead be on.
    let mut alt = false;
    for index in 0..part.object_type().fields.len() {
        let NodeMut::Object(group) = part.node_at_mut(index) else { continue };
        if sb_fields::get(group, "UseAltGroups").is_err() {
            continue;
        }
        for field in [
            "DisplayGroups",
            "AltDisplayGroups",
            "AltDisplayGroupsMask",
            "DrawGroups",
            "AltDrawGroups",
            "AltDrawGroupsMask",
        ] {
            fill(group, field, 0)?;
        }
        for field in ["UseAltGroups", "NoAltGroupMerge"] {
            if sb_fields::get(group, field).is_ok() {
                sb_fields::set(group, field, Value::I32(0))?;
            }
        }
        alt = true;
    }
    if !alt {
        fill(part, "DrawGroups", u32::MAX)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_msb::{ds1, ds3, er, nr};

    fn piece<P: sb_msb::Entry>() -> P {
        P::new_of(P::KINDS.iter().position(|k| k.name == "MapPiece").unwrap())
    }

    #[test]
    fn legacy_flags_and_draw_groups() {
        let mut part = piece::<ds1::parts::Part>();
        sb_fields::set(&mut part, "DrawGroups[1]", Value::U32(5)).unwrap();
        shadow_only(&mut part).unwrap();
        assert_eq!(sb_fields::get(&part, "DrawGroups[1]").unwrap(), Value::U32(u32::MAX));
        assert_eq!(sb_fields::get(&part, "IsShadowOnly").unwrap(), Value::U8(1));
        let mut part = piece::<ds3::parts::Part>();
        shadow_only(&mut part).unwrap();
        assert_eq!(sb_fields::get(&part, "IsShadowOnly").unwrap(), Value::Bool(true));
    }

    #[test]
    fn nested_flags_and_alternate_groups() {
        for part in [&mut piece::<er::parts::Part>() as &mut dyn Object, &mut piece::<nr::parts::Part>()] {
            let find = |object: &dyn Object, name: &str| find_field(object, name).unwrap();
            for field in ["UseAltGroups", "NoAltGroupMerge"] {
                find(part, field).set(part, Value::U8(1)).unwrap();
            }
            let draw = find(part, "AltDrawGroups");
            draw.set(part, Value::Array(vec![Value::U32(u32::MAX); 8])).unwrap();
            shadow_only(part).unwrap();
            for field in ["OverrideShadowOnly", "IsShadowOnly"] {
                assert_eq!(find(part, field).get(part).unwrap(), Value::U8(1));
            }
            for field in ["UseAltGroups", "NoAltGroupMerge"] {
                assert_eq!(find(part, field).get(part).unwrap(), Value::U8(0));
            }
            assert_eq!(draw.get(part).unwrap(), Value::Array(vec![Value::U32(0); 8]));
        }
    }
}
