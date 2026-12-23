//! MenuPropertySpecParam of Armored Core VI tells the menu which bytes of which param to show. Here they are named
//! (`AC6_FieldOffsetHelper`).

use sb_contract::Decoration;

use super::decorate::Field;
use crate::edit_core::ParamField;

const PARAM: &str = "MenuPropertySpecParam";

pub fn decorations(of: &Field) -> Vec<Decoration> {
    let Some(index) = of.field.param_field_offset.as_deref().filter(|_| of.row.doc.name == PARAM) else {
        return Vec::new();
    };
    let label = |number| Decoration::Label {
        text: of.text(&format!("PARAM_FieldDecorator_AC6_FieldOffset_Label_{number}")).trim().to_owned(),
        active: true,
    };
    let mut decorations = vec![label(1), label(2), label(3)];
    if let Some(texts) = target(of, index) {
        decorations.extend(texts.into_iter().map(Decoration::hint));
    }
    decorations
}

/// The param, and the name of the field in the game and that for the user.
fn target(of: &Field, index: &str) -> Option<[String; 3]> {
    if !matches!(index, "0" | "1") {
        return None;
    }
    let number = |name: &str| {
        let field = ParamField::of(of.row.doc.param(), &format!("extract{index}_{name}"))?;
        of.row.value(&field).ok()?.to_i32().ok()
    };
    // The offset is that of the end
    let size = match number("MemberType")? {
        0 => return None,
        1 | 2 => 1,
        3 | 4 => 2,
        5..=7 => 4,
        _ => 0,
    };
    let offset = i64::from(number("MemberTailOffset")? - size);
    let param = match number("Target")? {
        1 => "EquipParamWeapon",
        2 => "EquipParamProtector",
        3 => "EquipParamBooster",
        4 => "EquipParamFcs",
        5 => "EquipParamGenerator",
        6 => "BehaviorParam_PC",
        7 | 101 | 111 => "AtkParam_Pc",
        8 | 100 | 110 => "Bullet",
        _ => return None,
    };
    let doc = of.rows.banks.primary.get(param)?;
    let def = doc.param().applied_paramdef()?;
    // Of the bits of one byte, C# takes the last
    let column = doc.param().columns().iter().rev().find(|column| i64::from(column.byte_offset()) == offset);
    let field =
        column.and_then(|column| column.field(def)).map(|field| field.internal_name.as_str()).unwrap_or_default();
    let language = &of.settings.ParamEditor_Annotation_Language;
    let name = of.rows.assets.annotation(&def.param_type, field, language).map(|field| field.name.as_str());
    Some([format!("{param}:"), field.to_owned(), name.unwrap_or_default().to_owned()])
}
