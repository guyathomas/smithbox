//! The rows of BehaviorParam that a behavior judge ID picks (`TimeActEventResolver.GetBehaviorRows`). The ID isn't that of a row:
//! it is added to the behavior variation of the attacker.
//!
//! In C# the first row for the player follows the weapon that they hold in the viewport. That comes with the viewport.

use ed_param::bank::{Bank, ParamBanks};
use sb_contract::{Decoration, ProjectType};
use sb_project::project_model::{AliasType, ProjectModel};

use super::grid::Grid;

const NPC_BASE: i32 = 200_000_000;
const PLAYER_BASE: i32 = 100_000_000;
const VARIATION_SCALE: i32 = 1000;
/// Rows of NpcParam have the number of the character times one of these, plus a variant.
const NPC_ROW_SCALES: [i32; 3] = [10_000, 1000, 100];
/// More are only in the menu.
const SHOWN: usize = 4;
const IN_MENU: usize = 32;

fn is_player(character: &str) -> bool {
    character.eq_ignore_ascii_case("c0000")
}

/// The variations of the rows of a character, which mostly agree. A variant without rows has those of its base.
fn npc_variations(params: &Bank, character: &str) -> Vec<i32> {
    let number = character.strip_prefix(['c', 'C']).filter(|digits| digits.len() == 4);
    let (Some(number), Some(npcs)) = (number.and_then(|digits| digits.parse::<i32>().ok()), params.get("NpcParam"))
    else {
        return Vec::new();
    };
    let param = npcs.param();
    let field = param.columns().iter().find(|column| {
        param.field(column).is_some_and(|field| field.internal_name.eq_ignore_ascii_case("behaviorVariationId"))
    });
    let characters = [number, number / 10 * 10, number / 100 * 100];
    let places = characters.iter().flat_map(|character| NPC_ROW_SCALES.map(|scale| (*character, scale)));
    let of_place = |(character, scale): (i32, i32)| {
        let mut variations = Vec::new();
        for (index, _) in param.rows().iter().enumerate().filter(|(_, row)| row.id / scale == character) {
            let value = field.and_then(|field| param.value(index, field).ok()).and_then(|value| value.to_i32().ok());
            let value = value.unwrap_or(0);
            if !variations.contains(&value) {
                variations.push(value);
            }
        }
        variations
    };
    places.map(of_place).find(|variations| !variations.is_empty()).unwrap_or_default()
}

/// Without a weapon: the row without a variation, and the one with the ID as it is, which kicks and the like use.
fn player_ids(game: ProjectType, judge: i32) -> Vec<i32> {
    // Elden Ring has a further category in the thousands
    let has_category = matches!(game, ProjectType::ER | ProjectType::NR) && (1000..=9999).contains(&judge);
    let row = match has_category {
        true => PLAYER_BASE * (judge / 1000) + judge % 1000,
        false => PLAYER_BASE.wrapping_add(judge),
    };
    vec![row, judge]
}

/// The rows by ID, with their names, the best first.
fn rows(grid: &Grid, params: &Bank, param: &str, character: &str, judge: i32, is_common: bool) -> Vec<(i32, String)> {
    let game = grid.project.parts.get::<ProjectModel>().map(|model| model.descriptor.project_type);
    let mut ids = match (is_common, game) {
        (true, _) | (_, Err(_)) => vec![judge],
        (_, Ok(game)) if is_player(character) => player_ids(game, judge),
        _ => {
            let row =
                |variation: i32| variation.wrapping_mul(VARIATION_SCALE).wrapping_add(NPC_BASE).wrapping_add(judge);
            npc_variations(params, character).into_iter().map(row).collect()
        }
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
pub(super) fn decorations(grid: &Grid, character: &str, judge: i64, is_common: bool) -> Vec<Decoration> {
    let param = if is_player(character) { "BehaviorParam_PC" } else { "BehaviorParam" };
    let Ok(banks) = grid.project.parts.get::<ParamBanks>() else { return Vec::new() };
    if banks.primary.get(param).is_none() {
        return Vec::new();
    }
    let judge = i32::try_from(judge).ok();
    let rows = judge.map(|judge| rows(grid, &banks.primary, param, character, judge, is_common)).unwrap_or_default();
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
