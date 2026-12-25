//! What is done with whole effects (`FxEffectListDialogs.cs`). Each is one step of undo, and the files change with the save.

use sb_contract::{AppError, Changes, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{FxEffect, FxNodeKind, ItemId};
use sb_project::project_model::FileEntry;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use ts_rs::TS;

use super::views::FxViews;
use super::{alias_of, binders, can_revert, is_taken};
use crate::core::{
    close_unused, new_entry, BinderRef, EffectSource, FxBank, FxEntry, NewEntry, RecordState, ResourceList,
};
use crate::edits::{param_uses, restructure, started_by, text_of, FxChange, FxLookups, FxReferences, FxStep, ParamUse};

pub(super) fn register(r: &mut Registry) {
    r.query("fx/binders", |project, (): ()| {
        let binder = |binder: FileEntry| FxBinder { path: binder.path.to_string(), name: binder.name.clone() };
        Ok(binders(project)?.into_iter().map(binder).collect::<Vec<_>>())
    });
    r.query("fx/effects/id", |project, args: CheckFxId| check_id(project, args.id));
    r.query("fx/effects/names", |project, args: NameFx| {
        args.ids.iter().map(|id| check_id(project, *id)).collect::<Result<Vec<_>>>()
    });
    r.query("fx/effects/free-id", |project, args: CheckFxId| {
        Ok(project.parts.get::<FxBank>()?.free_id(args.id).unwrap_or(args.id))
    });
    r.query("fx/effects/in-binders", |project, args: OfFxEffects| in_binders(project, &args.docs));
    r.edit("fx/effects/uses", |project, args: OfFxEffects| uses(project, &args.docs));
    r.edit("fx/effects/duplicate", |project, args: Duplicate| duplicate(project, &args));
    r.edit("fx/effects/set-binders", |project, args: SetBinders| set_binders(project, &args));
    r.edit("fx/effects/delete", |project, args: ChangeFxEffects| delete(project, args.view, &args.docs));
    r.edit("fx/effects/revert", |project, args: ChangeFxEffects| revert(project, args.view, &args.docs));
    r.edit("fx/effects/change-id", |project, args: ChangeId| change_id(project, &args));
}

// ---- What the dialogs show ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct FxBinder {
    path: String,
    name: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct CheckFxId {
    id: i32,
}

#[derive(Debug, Clone, Deserialize, TS)]
struct NameFx {
    ids: Vec<i32>,
}

/// What an id that the user types means.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct FxIdInfo {
    /// The name of an effect with the id: `f000620400`.
    name: String,
    /// The effect that has it.
    doc: Option<DocId>,
    alias: String,
    /// Also when it was deleted and the project isn't saved since.
    is_taken: bool,
}

fn check_id(project: &Project, id: i32) -> Result<FxIdInfo> {
    let bank = project.parts.get::<FxBank>()?;
    let entry = bank.get(id);
    Ok(FxIdInfo {
        name: entry.map_or_else(|| bank.stem_for(id), |entry| entry.stem().to_owned()),
        doc: entry.map(FxEntry::id),
        alias: entry.map(|_| alias_of(project, id)).unwrap_or_default(),
        is_taken: bank.is_id_taken(id),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
struct OfFxEffects {
    docs: Vec<DocId>,
}

/// How many of some effects are in a binder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FxInBinder")]
pub struct InBinder {
    pub path: String,
    pub count: usize,
}

fn in_binders(project: &Project, docs: &[DocId]) -> Result<Vec<InBinder>> {
    let bank = project.parts.get::<FxBank>()?;
    let mut counts: Vec<InBinder> = Vec::new();
    for doc in docs {
        for place in bank.entry(*doc)?.binders() {
            let path = place.path().as_str();
            match counts.iter_mut().find(|known| known.path == path) {
                Some(known) => known.count += 1,
                None => counts.push(InBinder { path: path.to_owned(), count: 1 }),
            }
        }
    }
    Ok(counts)
}

/// What would miss an effect that is deleted or gets another id.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct FxUses {
    doc: DocId,
    id: i32,
    name: String,
    alias: String,
    binders: usize,
    /// The names of the effects that start it, but for those that were asked for. Null before `fx/lookups/scan` ran.
    started_by: Option<Vec<String>>,
    /// Null while the params aren't loaded.
    params: Option<Vec<ParamUse>>,
    /// The time acts and maps, as the last scan found them. Null if there was none.
    others: Option<Vec<String>>,
}

fn uses(project: &mut Project, docs: &[DocId]) -> Result<Vec<FxUses>> {
    let entries: Vec<_> = {
        let bank = project.parts.get::<FxBank>()?;
        docs.iter().map(|doc| bank.entry(*doc).map(FxEntry::effect_id)).collect::<Result<_>>()?
    };
    let params = param_uses(project, &entries)?;
    let has_scan = FxReferences::scan_info(project)?.is_some();
    let mut uses = Vec::new();
    for (doc, id) in docs.iter().zip(&entries) {
        let others = match has_scan {
            true => Some(FxReferences::uses(project, *id)?.into_iter().map(|found| found.source).collect()),
            false => None,
        };
        let started_by = match FxLookups::of(project) {
            Some(_) => Some(started_by(project, *id)?),
            None => None,
        };
        let bank = project.parts.get::<FxBank>()?;
        let entry = bank.entry(*doc)?;
        let name_of = |id: i32| bank.get(id).map_or_else(|| bank.stem_for(id), |entry| entry.stem().to_owned());
        uses.push(FxUses {
            doc: *doc,
            id: *id,
            name: entry.stem().to_owned(),
            alias: alias_of(project, *id),
            binders: entry.binders().len(),
            started_by: started_by
                .map(|hosts| hosts.into_iter().filter(|host| !entries.contains(host)).map(name_of).collect()),
            params: params.as_ref().map(|uses| uses.iter().filter(|found| found.effect == *id).cloned().collect()),
            others,
        });
    }
    Ok(uses)
}

// ---- New effects ----

/// A copy of a file, whose items have ids of their own.
fn copy_of(project: &Project, source: &EffectSource) -> Result<FxEffect> {
    let ignore_asserts = project.shared.get::<sb_settings::Settings>().program.System_Ignore_Read_Asserts;
    project.parts.get::<FxBank>()?.format().read(&source.to_bytes()?, ignore_asserts)
}

/// What a new effect is made of, but for where it goes.
pub(super) struct Contents {
    pub id: i32,
    pub effect: FxEffect,
    pub resource_list: ResourceList,
    /// The effect whose record in the tables of Dark Souls II it gets, or the commonest one.
    pub record_from: Option<i32>,
}

/// Makes the entry of an effect for these binders. Unknown ones are left out.
fn make_entry(project: &mut Project, contents: Contents, paths: &[String]) -> Result<DocId> {
    let Contents { id, effect, resource_list, record_from } = contents;
    let (bank, text) = (project.parts.get::<FxBank>()?, text_of(project));
    if id < 0 || bank.is_id_taken(id) {
        return Err(is_taken(&text));
    }
    let stem = bank.stem_for(id);
    let wanted = |binder: &FileEntry| paths.iter().any(|path| binder.path.as_str().eq_ignore_ascii_case(path));
    let binders: Vec<BinderRef> = (binders(project)?.iter())
        .filter(|binder| wanted(binder))
        .map(|binder| bank.new_place_in(binder, &stem))
        .collect();
    let record = match bank.table_binders().is_empty() {
        true => RecordState::default(),
        false => RecordState::needed(record_from),
    };
    let alias = alias_of(project, id);
    new_entry(project, NewEntry { effect_id: id, effect, binders, resource_list, record, alias })
}

/// Puts a new effect in the bank, after other changes of the same step, and selects it.
pub(super) fn add_effect(
    project: &mut Project,
    view: u32,
    name: &str,
    contents: Contents,
    paths: &[String],
    changes: impl FnOnce(&mut Project) -> Result<Vec<FxChange>>,
) -> Result<Changes> {
    project.take_back()?;
    let id = contents.id;
    let created = make_entry(project, contents, paths)?;
    let step = |project: &mut Project| {
        let mut changes = changes(project)?;
        changes.push(FxChange::Add(created));
        FxStep::new(text_of(project)(name, &[]), changes).run(project, view)
    };
    let result = step(project);
    if result.is_err() {
        close_unused(project)?;
    }
    let changes = result?;
    FxViews::jump(project, view, id)?;
    Ok(changes)
}

/// A copy of an effect with another id.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DuplicateFx")]
pub struct Duplicate {
    pub view: u32,
    /// In the list. If the view shows another version of it, that is copied.
    pub doc: DocId,
    pub id: i32,
    /// The paths of the binders it goes into.
    pub binders: Vec<String>,
}

pub fn duplicate(project: &mut Project, args: &Duplicate) -> Result<Changes> {
    project.take_back()?;
    let doc = FxViews::version_in(project, args.view, args.doc)?;
    let bank = project.parts.get::<FxBank>()?;
    let entry = bank.entry(doc)?;
    let (stem, source_id) = (entry.stem().to_owned(), entry.effect_id());
    let contents = Contents {
        id: args.id,
        effect: copy_of(project, &bank.source(doc)?)?,
        resource_list: ResourceList { content: entry.resource_list().content.clone(), ..ResourceList::default() },
        record_from: Some(source_id),
    };
    let changes =
        add_effect(project, args.view, "FX_EffectList_Duplicate", contents, &args.binders, |_| Ok(Vec::new()))?;
    let bank = project.parts.get::<FxBank>()?;
    if let Some(created) = bank.get(args.id) {
        let count = created.binders().len().to_string();
        tracing::info!("{}", text_of(project)("FX_EffectList_Duplicate_Done", &[&stem, created.stem(), &count]));
    }
    Ok(changes)
}

/// Gives an effect another id.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ChangeFxId")]
pub struct ChangeId {
    pub view: u32,
    pub doc: DocId,
    pub id: i32,
    /// Whether the effects that start it start it with the new id. Needs `fx/lookups/scan`.
    pub updates_callers: bool,
}

/// A new effect with the contents in the same binders, and the old one deleted. Params are left to the user.
pub fn change_id(project: &mut Project, args: &ChangeId) -> Result<Changes> {
    project.take_back()?;
    let text = text_of(project);
    let bank = project.parts.get::<FxBank>()?;
    let entry = bank.entry(args.doc)?;
    if entry.versions().len() > 1 {
        return Err(AppError::refused(text("FX_EffectList_Versions_TT", &[])));
    }
    let (from, stem) = (entry.effect_id(), entry.stem().to_owned());
    let paths: Vec<_> = entry.binders().iter().map(|place| place.path().to_string()).collect();
    let contents = Contents {
        id: args.id,
        effect: copy_of(project, &bank.source(args.doc)?)?,
        resource_list: ResourceList { content: entry.resource_list().content.clone(), ..ResourceList::default() },
        record_from: Some(from),
    };
    let hosts: Vec<DocId> = match args.updates_callers {
        true if FxLookups::of(project).is_none() => {
            return Err(AppError::not_loaded(text("FX_Edit_Not_Scanned", &[])));
        }
        true => {
            let hosts = started_by(project, from)?;
            hosts.iter().filter_map(|host| bank.get(*host)).flat_map(|host| host.versions().to_vec()).collect()
        }
        false => Vec::new(),
    };
    let mut updated = 0;
    let changes = add_effect(project, args.view, "FX_EffectList_Change_Id", contents, &paths, |project| {
        let mut changes = vec![FxChange::Remove(args.doc)];
        for host in hosts {
            let (count, change) = restructure(project, host, |effect| retarget(effect, from, args.id))?;
            if count > 0 {
                changes.push(change);
                updated += count;
            }
        }
        Ok(changes)
    })?;
    let created = project.parts.get::<FxBank>()?.stem_for(args.id);
    tracing::info!("{}", text("FX_EffectList_Change_Id_Done", &[&stem, &created, &updated.to_string()]));
    Ok(changes)
}

/// Lets an effect start another one instead. Gives the number of places.
fn retarget(effect: &mut FxEffect, from: i32, to: i32) -> Result<usize> {
    let proxies = match effect {
        FxEffect::Dlse(effect) => return Ok(effect.retarget_calls(from, to)),
        FxEffect::Fxr1(effect) => return Ok(effect.retarget_calls(from, to)),
        FxEffect::Fxr(_) => proxies(effect, from),
    };
    let FxEffect::Fxr(effect) = effect else { return Ok(0) };
    for action in &proxies {
        let _change = effect.edit_action(*action, |action| {
            action.fields1[0] = to as u32;
            Ok(())
        })?;
    }
    Ok(proxies.len())
}

/// The actions that start an effect.
fn proxies(effect: &FxEffect, target: i32) -> Vec<ItemId> {
    let mut found = Vec::new();
    let mut stack = Vec::from_iter(effect.root());
    while let Some(node) = stack.pop().and_then(|id| effect.node(id)) {
        if node.kind == FxNodeKind::Proxy && node.target_effect == Some(target) {
            let action = node.actions.iter().copied().find(|id| {
                effect.action(*id).is_some_and(|action| action.type_id == i32::from(crate::edits::PROXY_ACTION))
            });
            found.extend(action);
        }
        stack.extend(node.children);
    }
    found
}

// ---- Binders ----

/// Sets which binders have some effects.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetFxBinders")]
pub struct SetBinders {
    pub view: u32,
    pub docs: Vec<DocId>,
    /// The paths of the binders that get all of them.
    pub all: Vec<String>,
    /// Those that keep the ones they have. No other binder has any of them afterwards.
    pub kept: Vec<String>,
}

/// None if nothing is to change. An effect that would be in no binder stays as it is, which is in the log.
pub fn set_binders(project: &mut Project, args: &SetBinders) -> Result<Option<Changes>> {
    project.take_back()?;
    let text = text_of(project);
    let bank = project.parts.get::<FxBank>()?;
    let binders = binders(project)?;
    let has =
        |paths: &[String], binder: &FileEntry| paths.iter().any(|path| binder.path.as_str().eq_ignore_ascii_case(path));
    let mut changes = Vec::new();
    for doc in &args.docs {
        let entry = bank.entry(*doc)?;
        if entry.versions().len() > 1 {
            return Err(AppError::refused(text("FX_EffectList_Versions_TT", &[])));
        }
        let is_wanted =
            |binder: &&FileEntry| has(&args.all, binder) || has(&args.kept, binder) && entry.is_in_binder(&binder.path);
        let places: Vec<_> = binders.iter().filter(is_wanted).map(|binder| bank.place_in(binder, entry)).collect();
        if places.is_empty() {
            tracing::warn!("{}", text("FX_EffectList_Binders_Kept", &[entry.stem()]));
            continue;
        }
        let is_same =
            places.len() == entry.binders().len() && places.iter().all(|place| entry.is_in_binder(place.path()));
        if !is_same {
            changes.push(FxChange::Binders(*doc, places));
        }
    }
    if changes.is_empty() {
        return Ok(None);
    }
    FxStep::new(text("FX_EffectList_Binders", &[]).trim_end_matches('.'), changes).run(project, args.view).map(Some)
}

// ---- Deleting and reverting ----

#[derive(Debug, Clone, Deserialize, TS)]
struct ChangeFxEffects {
    view: u32,
    docs: Vec<DocId>,
}

/// Deletes effects with all their versions.
pub fn delete(project: &mut Project, view: u32, docs: &[DocId]) -> Result<Changes> {
    project.take_back()?;
    let bank = project.parts.get::<FxBank>()?;
    let mut mains: Vec<DocId> = Vec::new();
    for doc in docs {
        let main = bank.versions_of(bank.entry(*doc)?).next().map_or(*doc, FxEntry::id);
        if !mains.contains(&main) {
            mains.push(main);
        }
    }
    let (count, text) = (mains.len().to_string(), text_of(project));
    let step = FxStep::new(text("FX_EffectList_Delete", &[]), mains.into_iter().map(FxChange::Remove).collect());
    let changes = step.run(project, view)?;
    tracing::info!("{}", text("FX_EffectList_Delete_Done", &[&count]));
    Ok(changes)
}

/// Gives effects the contents that they have in the game: every version that has others. None if there is none.
pub fn revert(project: &mut Project, view: u32, docs: &[DocId]) -> Result<Option<Changes>> {
    project.take_back()?;
    let bank = project.parts.get::<FxBank>()?;
    let (mut seen, mut changes) = (HashSet::new(), Vec::new());
    for doc in docs {
        for version in bank.versions_of(bank.entry(*doc)?) {
            if !can_revert(project, version) || !seen.insert(version.id()) {
                continue;
            }
            if let Some(vanilla) = bank.vanilla_source(version.id())? {
                changes.push(FxChange::Effect(version.id(), Arc::new(copy_of(project, &vanilla)?)));
            }
        }
    }
    if changes.is_empty() {
        return Ok(None);
    }
    let (count, text) = (changes.len().to_string(), text_of(project));
    let changes = FxStep::new(text("FX_EffectList_Revert", &[]), changes).run(project, view)?;
    seen.into_iter().for_each(|doc| FxViews::forget_items(project, doc));
    tracing::info!("{}", text("FX_EffectList_Revert_Done", &[&count]));
    Ok(Some(changes))
}
