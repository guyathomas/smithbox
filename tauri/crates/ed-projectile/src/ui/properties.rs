//! Attack tabs and links out of bullet and spell rows. Match the simulator's
//! attack preference and use the player's bullet param for spell targets.
use ed_param::bank::ParamDoc;
use sb_contract::{DocId, Project, Result};
use serde::Serialize;
use ts_rs::TS;

use crate::projectile_sim::{
    attack_id, child_bullets, is_spell_param, label, spell_bullets, ParamRow, ProjectileParams, Simulator, SpellSlot,
};

#[derive(Serialize, TS)]
pub struct Row {
    pub param: String,
    pub uid: u32,
    pub id: i32,
    pub label: String,
}

#[derive(Serialize, TS)]
pub struct Link {
    pub field: String,
    pub param: String,
    pub id: i32,
    pub uid: Option<u32>,
    pub label: String,
}

#[derive(Serialize, TS)]
pub struct Properties {
    pub source: Option<Row>,
    /// None on a spell. Zero or negative for a bullet without an attack.
    pub attack: Option<i32>,
    /// The simulated one is always first.
    pub attacks: Vec<Row>,
    pub links: Vec<Link>,
    pub docs: Vec<DocId>,
    pub version: u32,
}

fn row(doc: &ParamDoc, index: usize) -> Option<Row> {
    let fields = ParamRow::new(doc.param(), index)?;
    Some(Row { param: doc.name.clone(), uid: doc.row_uid(index), id: fields.id(), label: fields.label() })
}

fn link(doc: &ParamDoc, field: String, id: i32) -> Link {
    let index = doc.rows_with_id(id).next();
    let name = index.and_then(|i| doc.param().rows()[i].name.as_deref());
    Link { field, param: doc.name.clone(), id, uid: index.map(|i| doc.row_uid(i)), label: label(id, name) }
}

fn slot_name(slot: SpellSlot) -> String {
    match slot {
        SpellSlot::DEFAULT => "Default".into(),
        SpellSlot::CHARGED => "Charged".into(),
        SpellSlot::NONE => "None".into(),
        _ => slot.0.to_string(),
    }
}

pub(super) fn properties(project: &Project, (): ()) -> Result<Properties> {
    let params = ProjectileParams::of(project)?;
    let mut result = Properties {
        source: None,
        attack: None,
        attacks: Vec::new(),
        links: Vec::new(),
        docs: Vec::new(),
        version: project.version(),
    };
    let simulator = project.parts.get::<Simulator>()?;
    let Some(active) = simulator.shown(project)?.selected else { return Ok(result) };
    let Some(doc) = params.get(&active.param) else { return Ok(result) };
    let Some(index) = doc.index(active.row) else { return Ok(result) };
    let Some(fields) = ParamRow::new(doc.param(), index) else { return Ok(result) };
    result.source = row(doc, index);
    result.docs.push(doc.id);
    if is_spell_param(doc) {
        if let Some(bullets) = params.bullets_of_spells() {
            result.docs.push(bullets.id);
            result.links = spell_bullets(fields).into_iter().map(|b| link(bullets, slot_name(b.slot), b.id)).collect();
        }
    } else {
        let id = attack_id(fields);
        result.attack = Some(id);
        if id > 0 {
            for attacks in params.attacks() {
                result.docs.push(attacks.id);
                if let Some(found) = attacks.rows_with_id(id).next().and_then(|index| row(attacks, index)) {
                    result.attacks.push(found);
                }
            }
        }
        result.links = child_bullets(fields).into_iter().map(|(field, id)| link(doc, field.into(), id)).collect();
    }
    Ok(result)
}
