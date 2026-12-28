//! Keep object-row changes in the Param Editor's undo history. The port publishes the
//! map itself, leaving regulation.bin to the user's next save.
mod ownership;

use super::{
    game::{leaf, Game},
    manifest::{asset_id, Groups, Manifest},
};
use ed_param::{
    bank::{ParamBanks, ParamDoc},
    edit_core::{IfTaken, InsertRows, NewNames, Place, HISTORY},
};
use sb_contract::{AppError, DocId, Project, ProjectType, Result};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_params::{DetachedRow, Param, ParamDef};
use sb_project::project_model::containers_game;
use sb_settings::Assets;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub const PARAM: &str = "AssetEnvironmentGeometryParam";

// An ObjectParam's sound, hit effect and drop IDs refer to another game's definitions.
const COPIED: &[&str] = &[
    "hp",
    "defense",
    "breakStopTime",
    "isBreakByPlayerCollide",
    "isBreakByEnemyCollide",
    "isBreak_ByChrRide",
    "isBreakByHugeenemyCollide",
    "isDisableBreakForFirstAppear",
    "isDamageCover",
    "isAttackBacklash",
    "isLadder",
    "isMoveObj",
    "isBurn",
    "burnTime",
    "burnBraekRate",
    "isBreakOnPickUp",
    "navimeshFlag",
    "windEffectRate_0",
    "windEffectRate_1",
    "windEffectType_0",
    "windEffectType_1",
    "FragmentInvisibleWaitTime",
    "FragmentInvisibleTime",
];

pub fn doc(p: &Project) -> Result<&ParamDoc> {
    p.parts
        .get::<ParamBanks>()
        .ok()
        .and_then(|b| b.primary.get(PARAM))
        .filter(|d| !d.param().rows().is_empty())
        .ok_or_else(|| AppError::refused(format!("Load {PARAM} in the Param Editor to port objects.")))
}

pub struct Target {
    id: DocId,
    changes: u64,
    ids: BTreeSet<i32>,
}
impl Target {
    pub fn capture(p: &Project) -> Result<Self> {
        let d = doc(p)?;
        Ok(Self { id: d.id, changes: d.changes(), ids: d.param().rows().iter().map(|r| r.id).collect() })
    }

    pub fn groups(&self, first: i32, output: &Game) -> Groups {
        let mut groups = Groups::new(first, "/asset/aeg/aeg", &output.paths);
        groups.reserve_rows(&self.ids);
        groups.reserve_rows(&output.occupied_models.iter().filter_map(|name| asset_id(name)).collect());
        groups
    }

    fn current<'a>(&self, p: &'a Project) -> Result<&'a ParamDoc> {
        let d = doc(p)?;
        if self.id != d.id || self.changes != d.changes() {
            return Err(AppError::conflict(format!("{PARAM} changed while porting the map.")));
        }
        Ok(d)
    }
}

fn source(game: &Game, objects: bool) -> Result<Param> {
    let files = if objects {
        if let Some(bnd) = game.optional("/param/gameparam/gameparam.parambnd.dcx")? {
            game.binder(&bnd)?
        } else {
            sb_containers::decrypt_regulation(&game.read("/Data0.bdt")?, containers_game(game.kind)?, &game.options)?
                .0
                .files
        }
    } else if game.kind == ProjectType::DB_NT {
        game.binder(&game.read("/param/gameparam/gameparam_nt.parambnd.dcx")?)?
    } else {
        sb_containers::decrypt_regulation(&game.read("/regulation.bin")?, containers_game(game.kind)?, &game.options)?
            .0
            .files
    };
    let name = if objects { "ObjectParam" } else { PARAM };
    let file = files
        .iter()
        .find(|f| f.name.as_deref().is_some_and(|s| leaf(s).eq_ignore_ascii_case(name)))
        .ok_or_else(|| AppError::not_found(format!("Missing {name} in the source regulation.")))?;
    let mut param = Param::from_bytes(&file.bytes)?;
    let def = definition(game.kind, objects)?;
    param.apply_paramdef(def, 0)?;
    Ok(param)
}

fn definition(kind: ProjectType, objects: bool) -> Result<Arc<ParamDef>> {
    let xml = if objects {
        "ObjectParam"
    } else if kind == ProjectType::ER {
        "AssetGeometryParam"
    } else {
        PARAM
    };
    let path = Assets::path("PARAM").join(kind.folder()).join("Defs").join(format!("{xml}.xml"));
    let bytes = std::fs::read(&path).map_err(|e| AppError::from(e).with_details(path.display().to_string()))?;
    Ok(Arc::new(ParamDef::from_xml(&bytes, false)?))
}

struct Planned {
    model: String,
    source: i32,
    template: Option<i32>,
    copy: bool,
}

#[derive(Default)]
pub struct Rows(BTreeMap<i32, Planned>);

fn id(name: &str) -> Result<i32> {
    asset_id(name).ok_or_else(|| AppError::invalid(format!("Invalid asset name {name}.")))
}

impl Rows {
    pub fn object(&mut self, asset: &str, model: &str, broken: bool, copy: bool) -> Result<()> {
        let source = model
            .get(1..)
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| AppError::invalid(format!("Invalid object name {model}.")))?;
        self.0.insert(
            id(asset)?,
            Planned {
                source,
                model: format!("o{source:06}"),
                template: Some(if broken { 27025 } else { 27000 }),
                copy,
            },
        );
        Ok(())
    }
    pub fn asset(&mut self, asset: &str, model: &str) -> Result<()> {
        self.0.insert(id(asset)?, Planned { source: id(model)?, model: model.into(), template: None, copy: true });
        Ok(())
    }
    pub fn prepare(
        self,
        cx: &sb_contract::TaskContext,
        input: &Game,
        target: Option<Target>,
        manifest: &mut Manifest,
        notes: &mut Vec<String>,
    ) -> Result<Option<Plan>> {
        let Some(first) = self.0.values().next() else { return Ok(None) };
        let target = target.ok_or_else(|| AppError::internal("No asset param was selected."))?;
        let from = source(input, first.template.is_some())?;
        let rows = cx.read(|p| {
            let param = target.current(p)?.param();
            let rows = self.translate(input.kind, &from, param, &target.ids, notes)?;
            let keep_revisions = p.documents().is_unsaved(target.id) || p.docs_in_history().contains(&target.id);
            ownership::changes(param, rows, manifest, keep_revisions)
        })?;
        if !rows.is_empty() {
            notes.push(format!("Save the params to write {} asset row changes to regulation.bin.", rows.len()));
        }
        Ok(Some(Plan { target, rows }))
    }

    fn translate(
        self,
        game: ProjectType,
        source: &Param,
        target: &Param,
        ids: &BTreeSet<i32>,
        notes: &mut Vec<String>,
    ) -> Result<Vec<DetachedRow>> {
        let mut rows = Vec::new();
        let (mut values, mut skipped, mut missing) = (0, 0, 0);
        for (id, plan) in self.0 {
            let template = plan
                .template
                .or_else(|| ids.contains(&plan.source).then_some(plan.source))
                .or_else(|| ids.first().copied())
                .ok_or_else(|| AppError::invalid(format!("No available {PARAM} rows.")))?;
            let index = target
                .index_of_id(template)
                .ok_or_else(|| AppError::not_found(format!("Missing {PARAM} template {template} for {id}.")))?;
            let mut row = target.copy_row(index)?;
            row.id = id;
            row.name = Some(format!("{game} {}", plan.model));
            if let Some(i) = source.index_of_id(plan.source) {
                if plan.copy {
                    for col in source.columns() {
                        let Some(field) = source.field(col) else { continue };
                        let name = &field.internal_name;
                        if field.internal_type == "dummy8"
                            || (plan.template.is_some() && !COPIED.contains(&name.as_str()))
                        {
                            continue;
                        }
                        let Some(dest) = target.column(name) else {
                            skipped += 1;
                            continue;
                        };
                        let value = source.value(i, col)?;
                        if value
                            .convert(dest.display_type(), dest.is_bit_field())
                            .and_then(|v| dest.write(&mut row.data, target.big_endian, &v))
                            .is_ok()
                        {
                            values += 1
                        } else {
                            skipped += 1
                        }
                    }
                }
            } else {
                missing += 1
            }
            rows.push(row);
        }
        notes.push(format!("{PARAM}: {} rows checked, {values} values copied, {skipped} incompatible fields, {missing} models without a source row.",rows.len()));
        Ok(rows)
    }
}

pub struct Plan {
    target: Target,
    pub rows: Vec<DetachedRow>,
}
impl Plan {
    pub(super) fn check(&self, p: &Project) -> Result<()> {
        self.target.current(p).map(|_| ())
    }

    pub fn apply(self, p: &mut Project) -> Result<()> {
        let doc = self.target.current(p)?.id;
        let step = InsertRows::new(doc, self.rows, Place::ById(IfTaken::Replace), NewNames::Keep);
        p.execute(HISTORY, Box::new(step))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
