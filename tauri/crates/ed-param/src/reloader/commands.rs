//! What the pages show, and the tasks that change the game.

use std::sync::Arc;

use sb_contract::props::Choice;
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_process::game_link::{Activity, Game, GameLink};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::give::{give_items, give_sp_effect, gives_all, items_of, Choices, Shown};
use super::offsets::{chosen, offsets, Offsets, ReloaderOffsets};
use super::write::write_params;
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{OfView, ParamViews};

pub(super) fn register(r: &mut Registry) {
    r.query("param/reloader/panel", reloader_panel);
    r.task("param/reloader/reload", reload);
    r.query("param/give/panel", give_panel);
    r.query("param/give/values", slot_values);
    r.query("param/give/gems", gems);
    r.task("param/give/items", give_task);
    r.task("param/give/sp-effect", sp_effect_task);
}

/// The offsets of the project's game, and those to show the pages with while no game is attached.
struct Known {
    all: Arc<Offsets>,
    settings: Arc<Settings>,
}

impl Known {
    fn of(project: &Project) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok(Self { all: offsets(game), settings: project.shared.get::<Settings>() })
    }

    fn for_version(&self, version: &str) -> Option<&ReloaderOffsets> {
        chosen(&self.all, &self.settings, version)
    }
}

/// None when the view shows no param, or one of the stay params.
fn shown(project: &Project, view: u32) -> Result<Option<Shown>> {
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let doc = view.param().filter(|_| view.stay().is_none());
    let Some(doc) =
        doc.and_then(|doc| project.parts.get::<ParamBanks>().ok()?.primary.docs().find(|other| other.id == doc))
    else {
        return Ok(None);
    };
    let index = |row: &u32| doc.index(*row);
    let active = view.active_row().as_ref().and_then(index);
    Ok(Some(Shown { doc: doc.clone(), active, rows: view.rows().iter().filter_map(index).collect() }))
}

/// Why nothing can be sent on this system. None when a game can be reached.
fn unavailable(project: &Project) -> Result<Option<String>> {
    Ok(project.parts.get::<GameLink>()?.unavailable())
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReloaderPanel {
    /// Whether the program knows where this game has its params.
    pub is_supported: bool,
    /// Why nothing can be sent to a game here.
    pub unavailable: Option<String>,
    /// The param that the view shows.
    pub param: Option<String>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

fn reloader_panel(project: &Project, args: OfView) -> Result<ReloaderPanel> {
    let shown = shown(project, args.view)?;
    Ok(ReloaderPanel {
        is_supported: !Known::of(project)?.all.is_empty(),
        unavailable: unavailable(project)?,
        docs: shown.iter().map(|shown| shown.doc.id).collect(),
        param: shown.map(|shown| shown.doc.name),
        version: project.version(),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ReloadParams {
    pub view: u32,
    /// Every param that the program can find in the game, and not only the one that the view shows.
    pub all: bool,
}

/// What was written into the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ReloadedParams {
    pub params: usize,
    /// The fields that had another value in the game.
    pub fields: usize,
    /// What wasn't written, and why.
    pub problems: Vec<String>,
}

/// Attaches to the game and changes it, with the offsets for its version.
fn with_game<R>(
    cx: &TaskContext,
    known: &Known,
    change: impl FnOnce(&Game, &ReloaderOffsets) -> Result<R>,
) -> Result<R> {
    let words = cx.shared().get::<Localization>();
    if known.all.is_empty() {
        return Err(AppError::unsupported(words.get("PARAM_Tools_Reloader_Cannot_Reload")));
    }
    let link = cx.read(|project| project.parts.get::<GameLink>().cloned())?;
    let _operation = link.begin_when_free(Activity::Sending, || cx.check())?;
    let mut access = link.lock();
    let game = access.attach_to(known.all.exe_name())?;
    let offsets = known.for_version(game.version());
    let offsets = offsets.ok_or_else(|| AppError::unsupported(words.get("PARAM_Tools_Reloader_Cannot_Reload")))?;
    let running = game.version();
    if offsets.exe_version != running {
        let text = words.format("PARAM_Tools_Reloader_Other_Version", &[&running, &offsets.exe_version]);
        tracing::warn!("{text}");
    }
    let result = change(game, offsets);
    // What failed then failed because of that
    match game.process().has_ended() {
        true => Err(AppError::refused(words.get("PARAM_Tools_Reloader_Missing_Game"))),
        false => result,
    }
}

fn reload(cx: TaskContext, args: ReloadParams) -> Result<ReloadedParams> {
    let words = cx.shared().get::<Localization>();
    let (known, docs) = cx.read(|project| {
        let docs: Vec<ParamDoc> = match args.all {
            true => project.parts.get::<ParamBanks>()?.primary.docs().cloned().collect(),
            false => shown(project, args.view)?.map(|shown| shown.doc).into_iter().collect(),
        };
        Ok((Known::of(project)?, docs))
    })?;
    if docs.is_empty() {
        return Err(AppError::refused(words.get("PARAM_Tools_Reloader_No_Param_Selected")));
    }
    let project = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type))?;
    let written = with_game(&cx, &known, |game, offsets| {
        // One that was chosen and can't be found is told about, but not each of them
        let is_known = |doc: &ParamDoc| offsets.bases.iter().any(|base| base.slot(&doc.name).is_some());
        let docs: Vec<_> = docs.into_iter().filter(|doc| !args.all || is_known(doc)).collect();
        write_params(game, project, offsets, &docs, |done| cx.progress(done, docs.len()))
    })?;
    let problem = |problem: &super::write::Problem| {
        let (key, arguments) = problem.text();
        let arguments: Vec<_> =
            arguments.iter().map(|argument| argument as &dyn sb_settings::localization::Argument).collect();
        let text = words.format(key, &arguments);
        tracing::warn!("{text}");
        text
    };
    let problems: Vec<_> = written.problems.iter().map(problem).collect();
    if written.params > 0 {
        tracing::info!("{}", words.format("PARAM_Tools_Reloader_Result", &[&written.params, &written.fields]));
    }
    Ok(ReloadedParams { params: written.params, fields: written.fields, problems })
}

/// What can be given of the row that a view shows. Null for what the game can't be given at all.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GivePanel {
    /// Why nothing can be sent to a game here.
    pub unavailable: Option<String>,
    pub items: Option<GiveItems>,
    pub sp_effects: Option<GiveSpEffects>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GiveItems {
    /// The params whose rows are items.
    pub params: Vec<String>,
    /// Whether the view shows one of them.
    pub has_param: bool,
    pub row: Option<GiveRow>,
    /// How many rows are selected, where all of them are given.
    pub selected: usize,
    /// How far this weapon can be upgraded, 0 for not at all.
    pub upgrades: i32,
    pub has_gem: bool,
    pub has_durability: bool,
    pub designer: Option<GiveDesigner>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GiveSpEffects {
    pub param: String,
    pub has_param: bool,
    pub row: Option<GiveRow>,
}

/// The row whose fields are shown.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct GiveRow {
    pub row: u32,
    /// Its ID and name.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct GiveDesigner {
    /// The params it needs that the project doesn't have.
    pub missing: Option<String>,
    pub slots: Vec<GiveSlot>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct GiveSlot {
    pub field: String,
    pub name: String,
    /// The table with what the game can roll for it.
    pub pool: i32,
}

fn label(id: i32, name: Option<&str>) -> String {
    match name.filter(|name| !name.trim().is_empty()) {
        Some(name) => format!("{id} {name}"),
        None => id.to_string(),
    }
}

fn row_of(shown: &Shown) -> Option<GiveRow> {
    let index = shown.active?;
    let row = &shown.doc.param().rows()[index];
    Some(GiveRow { row: shown.doc.row_uid(index), label: label(row.id, row.name.as_deref()) })
}

fn give_panel(project: &Project, args: OfView) -> Result<GivePanel> {
    let known = Known::of(project)?;
    let words = project.shared.get::<Localization>();
    let shown = shown(project, args.view)?;
    // The offsets for another version of the game only differ in where things are
    let offsets = known.for_version("");
    let items = offsets.filter(|offsets| offsets.givers().next().is_some()).map(|offsets| {
        let mut params: Vec<String> = Vec::new();
        for param in offsets.givers().flat_map(|(base, _)| base.categories.keys()) {
            if !params.contains(param) {
                params.push(param.clone());
            }
        }
        let shown = shown.as_ref().zip(shown.as_ref().and_then(|shown| offsets.giver(&shown.doc.name)));
        let row = shown.and_then(|(shown, _)| row_of(shown));
        let options = shown.and_then(|(shown, (_, give))| Some(give.options(&shown.doc, shown.active?)));
        let options = options.unwrap_or_default();
        let designer = shown.and_then(|(shown, (_, give))| {
            let (designer, row) = (give.designer(&shown.doc.name)?, shown.active?);
            let banks = project.parts.get::<ParamBanks>().ok()?;
            let needs = [&designer.pool_param, &designer.value_param];
            let missing = needs
                .iter()
                .any(|param| banks.primary.get(param).is_none())
                .then(|| words.format("PARAM_Tools_ItemGib_Designer_Missing_Params", &[needs[0], needs[1]]));
            let slot = |(slot, pool): (&super::offsets::Slot, i32)| {
                let named = |kind: &String| words.format(&format!("PARAM_Tools_ItemGib_Slot_{kind}"), &[&slot.number]);
                let name = slot.kind.as_ref().map_or_else(|| slot.field.clone(), named);
                GiveSlot { field: slot.field.clone(), name, pool }
            };
            let slots =
                if missing.is_some() { Vec::new() } else { designer.slots_of(&shown.doc, row).map(slot).collect() };
            Some(GiveDesigner { missing, slots })
        });
        GiveItems {
            params,
            has_param: shown.is_some(),
            selected: match shown {
                Some((shown, _)) if gives_all(&shown.doc.name) => shown.rows.len(),
                _ => usize::from(row.is_some()),
            },
            row,
            upgrades: options.upgrades,
            has_gem: options.gem,
            has_durability: options.durability,
            designer,
        }
    });
    let sp_effects = offsets.and_then(ReloaderOffsets::sp_effects).map(|give| {
        let shown = shown.as_ref().filter(|shown| shown.doc.name == give.param);
        GiveSpEffects { param: give.param.clone(), has_param: shown.is_some(), row: shown.and_then(row_of) }
    });
    Ok(GivePanel {
        unavailable: unavailable(project)?,
        items,
        sp_effects,
        version: project.version(),
        docs: shown.iter().map(|shown| shown.doc.id).collect(),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ValuesOfSlot {
    pub view: u32,
    pub field: String,
    /// All there are, and not only those that the game can roll for the slot.
    pub any: bool,
}

/// What a slot can be given, by ID.
fn slot_values(project: &Project, args: ValuesOfSlot) -> Result<Vec<Choice>> {
    let known = Known::of(project)?;
    let words = project.shared.get::<Localization>();
    let shown = shown(project, args.view)?;
    let banks = project.parts.get::<ParamBanks>()?;
    let found = shown.as_ref().zip(known.for_version("")).and_then(|(shown, offsets)| {
        let designer = offsets.giver(&shown.doc.name)?.1.designer(&shown.doc.name)?;
        let (_, pool) = designer.slots_of(&shown.doc, shown.active?).find(|(slot, _)| slot.field == args.field)?;
        let values = banks.primary.get(&designer.value_param)?;
        Some((designer, pool, banks.primary.get(&designer.pool_param)?, values))
    });
    let Some((designer, pool, pools, values)) = found else { return Ok(Vec::new()) };
    let name = |id: i32| {
        let index = values.rows_with_id(id).next();
        label(id, index.and_then(|index| values.param().rows()[index].name.as_deref()))
    };
    let mut choices: Vec<Choice> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if args.any {
        let ids = values.param().rows().iter().map(|row| row.id).filter(|id| seen.insert(*id));
        choices.extend(ids.map(|id| Choice { value: id.to_string(), label: name(id) }));
        return Ok(choices);
    }
    for row in pools.rows_with_id(pool) {
        let id = super::give::number(pools, row, &designer.pool_field).unwrap_or(-1);
        if id < 0 || !seen.insert(id) {
            continue;
        }
        let weight = designer.weight_field.as_ref().and_then(|field| super::give::number(pools, row, field));
        let label = match weight {
            Some(weight) => words.format("PARAM_Tools_ItemGib_Designer_Option_Weighted", &[&name(id), &weight]),
            None => name(id),
        };
        choices.push(Choice { value: id.to_string(), label });
    }
    Ok(choices)
}

/// The Ashes of War for a weapon.
fn gems(project: &Project, (): ()) -> Result<Vec<Choice>> {
    let gems = project.parts.get::<ParamBanks>()?.primary.get("EquipParamGem");
    let rows = gems.map_or(&[][..], |doc| doc.param().rows());
    Ok(rows.iter().map(|row| Choice { value: row.id.to_string(), label: label(row.id, row.name.as_deref()) }).collect())
}

/// What is out of range is moved into it, and what the item doesn't have is ignored.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct ItemsToGive {
    pub view: u32,
    pub quantity: i32,
    pub upgrade: i32,
    /// The ID of an Ash of War, or -1.
    pub gem: i32,
    /// -1 for all of it.
    pub durability: i32,
    pub slots: Vec<ChosenValue>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChosenValue {
    pub field: String,
    /// -1 leaves the slot empty.
    pub value: i32,
}

/// Gives how many different items were given.
fn give_task(cx: TaskContext, args: ItemsToGive) -> Result<usize> {
    let words = cx.shared().get::<Localization>();
    let (known, shown, weapons) = cx.read(|project| {
        let weapons = project.parts.get::<ParamBanks>()?.primary.get("EquipParamWeapon").cloned();
        Ok((Known::of(project)?, shown(project, args.view)?, weapons))
    })?;
    let shown = shown.ok_or_else(|| AppError::refused(words.get("PARAM_Tools_ItemGib_No_Param")))?;
    let choices = Choices {
        quantity: args.quantity,
        upgrade: args.upgrade,
        gem: args.gem,
        durability: args.durability,
        slots: args.slots.into_iter().map(|slot| (slot.field, slot.value)).collect(),
    };
    let count = with_game(&cx, &known, |game, offsets| {
        let param = &shown.doc.name;
        let giver = offsets.giver(param).ok_or_else(|| AppError::refused(words.get("PARAM_Tools_ItemGib_No_Offsets")));
        let (base, give) = giver?;
        let items = items_of(base, give, &shown, weapons.as_ref(), &choices, &words)?;
        give_items(game, offsets, give, param, &items, &words, || cx.check())?;
        Ok(items.len())
    })?;
    tracing::info!("{}", words.format("PARAM_Tools_ItemGib_Given", &[&count]));
    Ok(count)
}

/// Gives the text of what was done.
fn sp_effect_task(cx: TaskContext, args: OfView) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    let (known, shown) = cx.read(|project| Ok((Known::of(project)?, shown(project, args.view)?)))?;
    let id = with_game(&cx, &known, |game, offsets| {
        let give = offsets.sp_effects();
        let give = give.ok_or_else(|| AppError::refused(words.get("PARAM_Tools_ItemGib_No_Offsets")))?;
        let shown = shown.as_ref().filter(|shown| shown.doc.name == give.param);
        let select = || AppError::refused(words.format("PARAM_Tools_SpEffectGib_Select_Param", &[&give.param]));
        let shown = shown.ok_or_else(select)?;
        let row = shown.active.ok_or_else(|| AppError::refused(words.get("PARAM_Tools_SpEffectGib_No_Active_Row")))?;
        let id = shown.doc.param().rows()[row].id;
        give_sp_effect(game, offsets, give, id, &words).map(|()| id)
    })?;
    let text = words.format("PARAM_Tools_SpEffectGib_Given", &[&id]);
    tracing::info!("{text}");
    Ok(text)
}
