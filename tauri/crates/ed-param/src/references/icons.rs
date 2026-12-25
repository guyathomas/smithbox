//! The icon that a field has the number of (`TextureReferenceHelper`). The Texture Editor finds it and shows it.

use sb_contract::Decoration;
use serde_json::json;

use super::decorate::Field;
use crate::assets::IconConfiguration;
use crate::bank::ParamDoc;
use crate::search_engine::RowRef;

/// The flags of a row that say what kind of armour it is.
const ARMOR: [(&str, &str); 4] =
    [("headEquip", "HD_M_"), ("bodyEquip", "BD_M_"), ("armEquip", "AM_M_"), ("legEquip", "LG_M_")];

/// The starts of the names that a configuration has icons for (`IconIndex.AllPrefixes`).
pub fn icon_prefixes(group: &IconConfiguration) -> Vec<&str> {
    match group.sub_texture_prefix.as_str() {
        "AC6-Weapon" => vec!["WP_A_", "WP_R_", "WP_L_"],
        "AC6-Armor" => ARMOR.map(|(_, prefix)| prefix).to_vec(),
        prefix => vec![prefix],
    }
}

/// Those that a row is looked up with, in this order (`IconIndex.GetPrefixes`).
pub fn icon_prefixes_of<'a>(group: &'a IconConfiguration, param: &ParamDoc, row: usize) -> Vec<&'a str> {
    if group.sub_texture_prefix != "AC6-Armor" {
        return icon_prefixes(group);
    }
    let is_set = |flag: &str| {
        let value = param.param().column(flag).and_then(|column| param.param().value(row, column).ok());
        value.and_then(|value| value.to_i32().ok()) == Some(1)
    };
    // The last one counts
    vec![ARMOR.iter().rev().find(|(flag, _)| is_set(flag)).map_or("", |(_, prefix)| prefix)]
}

pub(super) fn decorations(of: &Field) -> Vec<Decoration> {
    let Some(name) = of.field.icon_config.as_ref() else { return Vec::new() };
    if !of.settings.ParamEditor_Field_List_Display_Icon_Preview {
        return Vec::new();
    }
    let label = of.text("PARAM_FieldDecorator_TexRef_Label").trim().to_owned();
    let mut decorations = vec![Decoration::Label { text: label, active: true }];
    let Ok(id) = of.value.to_string().parse::<i64>() else { return decorations };
    // Dark Souls II has none: there the name is the type of the layouts
    let group = of.rows.assets.icon_configurations.get(name);
    let RowRef { doc, index, .. } = of.row;
    let prefixes = group.zip(index).map_or(Vec::new(), |(group, index)| icon_prefixes_of(group, doc, index));
    let scale = of.settings.ParamEditor_Field_List_Icon_Preview_Scale;
    let data = json!({ "of": { "group": name, "prefixes": prefixes, "id": id }, "scale": scale });
    decorations.push(Decoration::Custom { name: "texture/icon".to_owned(), data });
    decorations.push(Decoration::Action {
        label: of.text("PARAM_FieldDecorator_TexRef_Reload"),
        tip: Some(of.text("PARAM_FieldDecorator_TexRef_Reload_TT")),
        command: "texture/icon/reload".to_owned(),
        args: serde_json::Value::Null,
    });
    decorations
}
