use sb_contract::Decoration;
use sb_core::reference_helpers::convert_to_i64;
use sb_fields::Value;
use sb_maps::meta::{AssetMaskSection, MapData};
use serde_json::json;

/// Elden Ring: what the parts of the number mean for an asset that is a posed body (`EldenRingAssetMaskAndAnimRow`), and the
/// numbers with another choice for each: `<form><equipment><position>`, two digits for each. -1 for none of all.
pub(super) fn decoration(data: &MapData, model: &str, value: &Value) -> Option<Decoration> {
    let entry = data.asset_masks.get(model)?;
    let number = convert_to_i64(value)?.max(-1);
    let digits = match number {
        -1 => [None; 3],
        _ => [Some(number / 10_000), Some(number / 100 % 100), Some(number % 100)],
    };
    let section = |at: usize, key: &str, sections: &[AssetMaskSection]| {
        let with = |part: Option<i64>| {
            let mut parts = digits;
            parts[at] = part;
            match parts {
                // Without a position the others say nothing
                [.., None] => -1,
                [form, equipment, Some(position)] => {
                    form.unwrap_or(0) * 10_000 + equipment.unwrap_or(0) * 100 + position
                }
            }
        };
        let option = |section: &AssetMaskSection| {
            let part = section.mask.parse().ok()?;
            Some(json!({ "value": with(Some(part)).to_string(), "name": section.name, "part": part }))
        };
        let options: Vec<_> = sections.iter().filter_map(option).collect();
        let is_it = |option: &&serde_json::Value| digits[at].is_some_and(|part| option["part"] == part);
        json!({
            "label": key,
            "current": options.iter().find(is_it).map(|option| &option["value"]),
            "none": with(if at == 2 { None } else { Some(0) }).to_string(),
            "options": options,
        })
    };
    let sections = [
        section(0, "MAP_Properties_Asset_Form", &entry.section_one),
        section(1, "MAP_Properties_Asset_Equipment", &entry.section_two),
        section(2, "MAP_Properties_Asset_Position", &entry.section_three),
    ];
    Some(Decoration::Custom { name: "map/asset-mask".to_owned(), data: json!(sections) })
}
