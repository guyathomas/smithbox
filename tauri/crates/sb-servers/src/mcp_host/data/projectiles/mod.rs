//! The Projectile Editor's parameter-backed simulation. Per-call overrides
//! never change the user's setup or which spell slots they have enabled.
mod catalog;
mod flight;
mod simulate;
use super::super::{
    source::{components, vector, Group},
    Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_param::bank::ParamDoc;
use ed_projectile::projectile_sim::{
    self as sim, AttackDamage, BulletDefinition, ParamRow, ProjectileParams, ProjectileTrack, SimulationSettings,
    Simulator, SpellSlot,
};
use sb_contract::{Project, Registry};
use serde_json::{json, Value};
use simulate::simulate_projectile;

pub(super) fn register(r: &mut Registry) {
    Group::new("projectiles", catalog::tools).when(|p| params(p).is_ok()).register(r);
}

fn params(p: &Project) -> ToolResult<ProjectileParams<'_>> {
    ProjectileParams::of(p).ok().filter(|_| p.parts.get::<Simulator>().is_ok()).ok_or_else(|| {
        ToolError::new("The Projectile Editor is not enabled for this project, or its params aren't loaded.")
    })
}

fn required<'a>(params: &ProjectileParams<'a>, c: &ToolCall) -> ToolResult<&'a ParamDoc> {
    let given = c.text("param");
    let docs = params.shown();
    docs.iter().copied().find(|d| d.name.eq_ignore_ascii_case(given.trim())).ok_or_else(|| {
        let names = docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ");
        ToolError::new(format!("'{given}' is not a projectile param. Use one of: {names}."))
    })
}
fn row<'a>(doc: &'a ParamDoc, c: &ToolCall) -> ToolResult<ParamRow<'a>> {
    let id = c.integer("row");
    ParamRow::with_id(doc, id).ok_or_else(|| ToolError::new(format!("{} has no row {id}.", doc.name)))
}
fn check(doc: &ParamDoc, row: ParamRow) -> ToolResult<()> {
    if !sim::is_spell_param(doc) && !BulletDefinition::is_readable(row) {
        return Err(ToolError::new(format!("The simulation can't read {} rows in this game yet.", doc.name)));
    }
    Ok(())
}

fn list_projectiles(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p|{
        let params=params(p)?;
        if c.trimmed("param").is_none(){
            let shown=params.shown().iter().map(|d|json!({"param":d.name,"kind":if sim::is_spell_param(d){"spell"}else{"bullet"},"rows":d.param().rows().len()})).collect::<Vec<_>>();
            let cast=params.spells().and_then(|_|params.bullets_of_spells()).map(|d|&d.name);
            return Ok(json!({"params":shown,"spellBullets":cast}))
        }
        let doc=required(&params,c)?;
        let offset=c.integer("offset");
        let filter=c.trimmed("filter").map(str::to_lowercase);
        let mut total=0;
        let mut rows=vec![];
        for row in doc.param().rows(){
            if filter.as_ref().is_some_and(|f|!row.id.to_string().contains(f)&&!row.name.as_ref().is_some_and(|n|n.to_lowercase().contains(f))){continue}
            if total>=offset.max(0) as usize&&rows.len()<c.limit("limit",1000){
                rows.push(json!({"id":row.id,"name":row.name.as_ref().filter(|n|!n.is_empty())}));
            }
            total+=1;
        }
        Ok(json!({"param":doc.name,"total":total,"offset":offset,"rows":rows}))
    })
}
fn slot(slot: SpellSlot) -> String {
    match slot {
        SpellSlot::DEFAULT => "Default".into(),
        SpellSlot::CHARGED => "Charged".into(),
        SpellSlot::NONE => "None".into(),
        other => other.0.to_string(),
    }
}
fn get_projectile(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p|{
        let params=params(p)?;
        let doc=required(&params,c)?;
        let r=row(doc,c)?;
        check(doc,r)?;
        if sim::is_spell_param(doc){
            let source=params.bullets_of_spells();
            let bullets=sim::spell_bullets(r).iter().map(|b|{
                let bullet=source.and_then(|d|ParamRow::with_id(d,b.id));
                json!({"id":b.id,"slot":slot(b.slot),"exists":bullet.is_some(),"name":bullet.and_then(ParamRow::name)})
            }).collect::<Vec<_>>();
            return Ok(json!({"param":doc.name,"row":r.id(),"name":r.name(),"kind":"spell","bulletParam":source.map(|d|&d.name),"bullets":bullets}))
        }
        let id=sim::attack_id(r);
        let attack=(id>=0).then(||{
            let found=params.attack_row(id);
            json!({"id":id,"param":found.map(|(d,_)|&d.name),"exists":found.is_some(),"name":found.and_then(|(_,row)|row.name())})
        });
        let children=sim::child_bullets(r).into_iter().map(|(field,id)|{
            let child=ParamRow::with_id(doc,id);
            json!({"field":field,"id":id,"exists":child.is_some(),"name":child.and_then(ParamRow::name)})
        }).collect::<Vec<_>>();
        Ok(json!({"param":doc.name,"row":r.id(),"name":r.name(),"kind":"bullet","attack":attack,
            "flightEffect":Some(sim::flight_effect(r)).filter(|v|*v>0),"hitEffect":Some(sim::hit_effect(r)).filter(|v|*v>0),
            "children":children,"flight":flight::definition(&params.bullet(r))}))
    })
}

fn select_projectile(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p| {
        let params = params(p)?;
        let doc = required(&params, c)?;
        let id = c.integer("row");
        let index =
            doc.rows_with_id(id).next().ok_or_else(|| ToolError::new(format!("{} has no row {id}.", doc.name)))?;
        p.parts.get::<Simulator>()?.select(p, doc.row_uid(index))?;
        Ok(json!({"selected":format!("{} {id}",doc.name),"note":"Shown in the Projectile Editor."}))
    })
}
