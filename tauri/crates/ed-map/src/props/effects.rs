use ed_param::bank::ParamBanks;
use sb_contract::{Decoration, ProjectType, PropertyRow};
use sb_core::reference_helpers::{self, convert_to_i64, Link};
use sb_fields::Value;
use sb_project::project_model::ProjectModel;

use super::links::Links;
use crate::entities::param_integer;

const SLOTS: usize = 8;

/// The effects that an asset gets by a number of its own (`FxRefRow`): its model and the number are the ID of a row, which
/// has them.
pub(super) fn add(links: &Links, field: &str, value: &Value, row: &mut PropertyRow) {
    let is_relative = matches!(
        field,
        "AssetSfxParamRelativeID" | "ModelSfxParamRelativeID" | "ModelSfxParamRelativeIDs" | "AssetSfxParamRelativeIDs"
    );
    let Some(relative) = convert_to_i64(value).filter(|relative| is_relative && *relative >= 0) else { return };
    let Ok(model) = links.project.parts.get::<ProjectModel>() else { return };
    let (param, stride) = match model.descriptor.project_type {
        ProjectType::DS3 | ProjectType::SDT => ("ModelSfxParam", 10),
        ProjectType::ER | ProjectType::NR => ("AssetModelSfxParam", 1000),
        _ => return,
    };
    let Some(number) = links.model_name().and_then(|name| model_number(&name)) else { return };
    let Ok(id) = i32::try_from(number * stride + relative) else { return };
    let Some(doc) = links.project.parts.get::<ParamBanks>().ok().and_then(|banks| banks.primary.get(param)) else {
        return;
    };
    let words = links.words;
    let Some(index) = doc.rows_with_id(id).next() else {
        return links.warn(&words.format("MAP_Properties_Effect_No_Row", &[&param, &id]), row);
    };
    row.decorations.push(Decoration::Reference {
        text: words.format("MAP_Properties_Effect_Row", &[&param, &id]),
        tip: Some(words.format("MAP_Properties_Effect_Row_TT", &[&stride])),
        command: Some(format!("param/select/-1/{param}/{id}")),
        new_view: None,
    });
    let mut is_empty = true;
    for slot in 0..SLOTS {
        let Some(effect) = param_integer(doc, index, &format!("sfxId_{slot}")).filter(|effect| *effect > 0) else {
            continue;
        };
        is_empty = false;
        let dummy = param_integer(doc, index, &format!("dmypolyId_{slot}")).filter(|dummy| *dummy >= 0);
        let place = match dummy {
            Some(dummy) => words.format("MAP_Properties_Effect_Dummy", &[&slot, &dummy]),
            None => words.format("MAP_Properties_Effect_Origin", &[&slot]),
        };
        // The rest of what is known about an effect would change the field
        let found = reference_helpers::decorations(links.project, &Link::Effect, &Value::I32(effect));
        let found = found.into_iter().find_map(|decoration| match decoration {
            Decoration::Reference { text, command, new_view, .. } => {
                let text = format!("f{effect:09}: {text}");
                Some(Decoration::Reference { text, tip: Some(place.clone()), command, new_view })
            }
            _ => None,
        });
        let unknown = || Decoration::Hint { text: format!("f{effect:09}"), tip: Some(place.clone()) };
        row.decorations.push(found.unwrap_or_else(unknown));
    }
    if is_empty {
        row.decorations.push(Decoration::hint(words.get("MAP_Properties_Effect_None")));
    }
}

/// The digits of the name.
fn model_number(name: &str) -> Option<i64> {
    let digits: String = name.chars().filter(char::is_ascii_digit).collect();
    (1..10).contains(&digits.len()).then(|| digits.parse().ok()).flatten()
}
