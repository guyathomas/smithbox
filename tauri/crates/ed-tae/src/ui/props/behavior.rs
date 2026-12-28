//! Links to all matching behavior rows, most specific first.
use crate::playback::behavior::{npc_ids, npc_variations, player_ids};
use ed_param::bank::{Bank, ParamBanks};
use ed_preview::composition::{is_composite, FieldRow};
use sb_contract::Decoration;
use sb_project::project_model::{AliasType, ProjectModel};

use super::grid::Grid;
/// More are only in the menu.
const SHOWN: usize = 4;
const IN_MENU: usize = 32;

/// The rows by ID, with their names, the best first.
fn rows(
    grid: &Grid,
    params: &Bank,
    param: &str,
    character: &str,
    judge: i32,
    is_common: bool,
    weapon: Option<i32>,
) -> Vec<(i32, String)> {
    let game = grid.project.parts.get::<ProjectModel>().map(|model| model.descriptor.project_type);
    let mut ids = match (is_common, game) {
        (true, _) | (_, Err(_)) => vec![judge],
        (_, Ok(game)) if is_composite(character) => {
            let variation = weapon.and_then(|id| {
                let row = FieldRow::with_id(params.get("EquipParamWeapon")?, id)?;
                Some(row.int("behaviorVariationId"))
            });
            player_ids(game, judge, variation, true)
        }
        _ => npc_ids(&npc_variations(params.get("NpcParam"), character), judge),
    };
    let mut seen = Vec::new();
    ids.retain(|id| {
        !seen.contains(id) && {
            seen.push(*id);
            true
        }
    });
    let Some(param) = params.get(param) else { return Vec::new() };
    let row = |id: i32| {
        let row = param.param().rows().get(param.rows_with_id(id).next()?)?;
        let name = row.name.as_deref().filter(|name| !name.trim().is_empty());
        Some((
            id,
            match name {
                Some(name) => format!("{id}: {name}"),
                None => grid.format("TAE_PropertiesWindow_Behavior_Unnamed_Row", &[&id]),
            },
        ))
    };
    ids.into_iter().filter_map(row).collect()
}

/// What to show at a judge ID of a time act of this character. Nothing when the game has no such param.
pub(super) fn decorations(
    grid: &Grid,
    character: &str,
    judge: i64,
    is_common: bool,
    weapon: Option<i32>,
) -> Vec<Decoration> {
    let param = if is_composite(character) { "BehaviorParam_PC" } else { "BehaviorParam" };
    let Ok(banks) = grid.project.parts.get::<ParamBanks>() else { return Vec::new() };
    if banks.primary.get(param).is_none() {
        return Vec::new();
    }
    let judge = i32::try_from(judge).ok();
    let rows =
        judge.map(|judge| rows(grid, &banks.primary, param, character, judge, is_common, weapon)).unwrap_or_default();
    let mut all = vec![Decoration::Label { text: format!("<{param}>"), active: true }];
    let command = |view: &str, id: i32| format!("param/select/{view}/{param}/{id}");
    let tip = Some(grid.text("TAE_PropertiesWindow_Behavior_Link_TT"));
    let shown = rows.iter().take(SHOWN).map(|(id, name)| Decoration::Reference {
        text: name.clone(),
        tip: tip.clone(),
        command: Some(command("-1", *id)),
        new_view: Some(command("new", *id)),
    });
    all.extend(shown);
    if rows.is_empty() {
        all.push(Decoration::Reference { text: "---".to_owned(), tip: None, command: None, new_view: None });
    }
    if let Some(more) = rows.len().checked_sub(SHOWN).filter(|more| *more > 0) {
        all.push(Decoration::hint(grid.format("TAE_PropertiesWindow_Behavior_More_Rows", &[&more])));
    }
    for (id, name) in rows.iter().take(IN_MENU) {
        let label = |key| grid.format(key, &[name]);
        all.push(Decoration::menu(label("PARAM_FieldDecorator_ParamRef_Go_To_Action"), command("-1", *id)));
        all.push(Decoration::menu(label("PARAM_FieldDecorator_ParamRef_Go_To_New_View_Action"), command("new", *id)));
    }
    all
}

/// The list of names that the metadata of a parameter asks for.
pub(super) fn alias_type(name: &str) -> Option<AliasType> {
    AliasType::ALL.iter().copied().find(|alias| alias.name() == name)
}
