use super::text;
use crate::{
    battle::{
        actors::Actors,
        catalog::{alias, label},
    },
    sim::{LuaNpc, NPC_THINK_PARAM},
};
use ed_param::bank::ParamBanks;
use sb_contract::{Project, Result};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[ts(rename = "LuaCastReport")]
pub(super) struct Cast {
    actor: Option<String>,
    target: Option<String>,
    actor_alias: String,
    target_alias: String,
    has_npc: bool,
    has_think: bool,
    npc: Option<Npc>,
    think: Option<(u32, String)>,
    automatic: bool,
    loaded: bool,
    animations: bool,
    target_loaded: bool,
    distance: f32,
    bearing: f32,
    step: Option<text::Step>,
    turning: Option<(f32, String)>,
    skipped: Vec<(String, String)>,
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaNpcReport")]
struct Npc {
    row: u32,
    label: String,
    model: Option<String>,
    model_alias: Option<String>,
    animations: Option<String>,
    textures: Option<String>,
    masks: Option<Vec<usize>>,
    offsets: Vec<(i32, String)>,
    variation: Option<i32>,
    turn: Option<f32>,
    radius: Option<f64>,
    resident: Vec<String>,
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaWalkReport")]
pub(super) struct Walk {
    captured: bool,
    guard: bool,
    effects: Vec<i32>,
    last: Option<(String, f32)>,
}

pub(super) fn effect_name(p: &Project, id: i32) -> String {
    let name = || {
        let d = p.parts.get::<ParamBanks>().ok()?.primary.get("SpEffectParam")?;
        let index = d.rows_with_id(id).next()?;
        d.param().rows().get(index)?.name.as_deref()
    };
    label(id, name())
}

fn npc(p: &Project, model: &ProjectModel, words: &Localization, n: &LuaNpc) -> Npc {
    let source = n.source.as_ref();
    let resident = n.resident_sp_effects.iter().map(|(id, slot)| format!("{slot}: {}", effect_name(p, *id))).collect();
    let masks =
        n.masks.map(|bits| bits.into_iter().enumerate().filter_map(|(i, enabled)| enabled.then_some(i)).collect());
    Npc {
        row: n.row,
        label: n.label.clone(),
        model: source.map(|s| s.model.clone()),
        model_alias: source.map(|s| alias(model, &s.model).to_owned()),
        animations: source.map(|s| s.animations.clone()),
        textures: source.map(|s| s.textures.clone()),
        masks,
        offsets: n.animation_offsets.iter().map(|(offset, msg)| (*offset, text::message(words, msg))).collect(),
        variation: n.behavior_variation,
        turn: n.turn_velocity,
        radius: n.map_hit_radius,
        resident,
    }
}

pub(super) fn read(p: &Project, words: &Localization, a: &Actors) -> Result<Cast> {
    let banks = p.parts.get::<ParamBanks>().ok();
    let model = p.parts.get::<ProjectModel>()?;
    let actor = a.picks.character.as_ref().map(|c| c.name.clone());
    let target = a.picks.target.as_ref().map(|c| c.name.clone());
    let think_doc = banks.and_then(|b| b.primary.get(NPC_THINK_PARAM));
    let think = a.think().and_then(|uid| {
        let doc = think_doc?;
        let row = doc.param().rows().get(doc.index(uid)?)?;
        Some((uid, label(row.id, row.name.as_deref())))
    });
    let skipped = a.player.skipped.iter().map(|(name, id)| (name.clone(), id.to_string())).collect();
    Ok(Cast {
        actor_alias: actor.as_deref().map(|s| alias(model, s).to_owned()).unwrap_or_default(),
        target_alias: target.as_deref().map(|s| alias(model, s).to_owned()).unwrap_or_default(),
        actor,
        target,
        has_npc: banks.is_some_and(|b| b.primary.get("NpcParam").is_some()),
        has_think: think_doc.is_some(),
        npc: a.npc.as_ref().map(|n| npc(p, model, words, n)),
        think,
        automatic: a.picks.think.is_none(),
        loaded: a.body.is_some() && a.fresh,
        animations: a.body.as_ref().is_some_and(|body| body.ready()),
        target_loaded: a.target.is_some(),
        distance: a.placement.distance,
        bearing: a.placement.bearing,
        step: a.player.current().map(|s| text::step(words, s)),
        turning: a.player.turning.map(|(v, key)| (v, words.get(key).to_owned())),
        skipped,
    })
}

pub(super) fn walk(words: &Localization, a: &Actors) -> Option<Walk> {
    let w = a.walking.as_ref()?;
    Some(Walk {
        captured: w.captured,
        guard: w.guarding,
        effects: w.effects.keys().copied().collect(),
        last: w.last.map(|(action, at)| (words.get(action.key()).to_owned(), a.time.now - at)),
    })
}
