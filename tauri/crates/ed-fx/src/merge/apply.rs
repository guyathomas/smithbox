//! Recheck every local version, decide which renumbers can actually happen, and
//! build a single reversible step. Resource imports stay pending until the next save.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_core::merge::MergeKind;
use sb_fxmodel::fx_model::FxEffect;

use super::{
    chosen, effect,
    engine::{Change, Delta},
    resources::{self, Imports},
    side::binder_key,
    source::Context,
    Group, Plan,
};
use crate::core::{self, BinderRef, FxBank, FxEntry, NewEntry, RecordState, ResourceList};
use crate::edits::{FxChange, FxStep};
use crate::ui_list::FxViews;

pub(super) fn prepare(cx: &TaskContext, plan: &Plan) -> Result<()> {
    let Some(first) = plan.groups.first() else { return Ok(()) };
    let ctx = &first.of.target.ctx;
    for (i, group) in plan.groups.iter().enumerate().filter(|(_, g)| chosen(g)) {
        cx.progress(i, plan.groups.len())?;
        let Change::Effect(delta) = &group.items[0].of.change else { continue };
        if let Some(other) = delta.other.as_ref().filter(|_| !delta.membership) {
            let _ = delta.loaded.get_or_init(|| ctx.format.read(&other.bytes, false).map(Arc::new));
        }
    }
    resources::prepare(cx, ctx, plan)
}

fn keys(entry: &FxEntry) -> BTreeSet<String> {
    entry.binders().iter().map(|b| binder_key(b.path())).collect()
}

struct Chosen<'a> {
    delta: &'a Delta,
    id: i32,
    doc: Option<DocId>,
    restore: bool,
    binders: Vec<BinderRef>,
    remove: bool,
}

impl<'a> Chosen<'a> {
    fn checked(bank: &FxBank, group: &Group, delta: &'a Delta, messages: &mut Vec<String>) -> Result<Option<Self>> {
        let row = &group.items[0];
        let ctx = &group.of.target.ctx;
        let words = &ctx.words;
        let id = row.of.new_id.as_ref().and_then(|id| id.parse::<i32>().ok()).unwrap_or(delta.id);
        let moved = id != delta.id;
        let label = &row.of.name;
        let mut skip = |reason: &str| {
            messages.push(words.format(&format!("FX_Merge_Problem_{reason}"), &[label]));
            Ok(None)
        };
        if let Some(mine) = &delta.mine {
            let Some((doc, version)) = mine.local else { return skip("Stale") };
            let valid = bank.has(doc)
                && bank.entry(doc).is_ok_and(|entry| {
                    entry.revision() == version
                        && keys(entry) == mine.binders
                        && entry.resource_list().content == mine.list
                });
            if !valid {
                return skip("Stale");
            }
        }
        if moved && bank.is_id_taken(id) {
            return skip("Id_Taken");
        }
        if delta.mismatch && !moved {
            messages.push(format!("{label}: {}", words.get("FX_Merge_Reason_Version_Mismatch")));
            return Ok(None);
        }
        let mut doc = delta.mine.as_ref().and_then(|v| v.local).map(|(doc, _)| doc).filter(|_| !moved);
        let mut restore = false;
        if doc.is_none() && !moved {
            if bank.get(id).is_some() {
                return skip("Stale");
            }
            let deleted = bank.deleted().find(|entry| entry.effect_id() == id);
            if deleted.map(|e| (e.id(), e.revision())) != ctx.deleted.get(&id).copied() {
                return skip("Stale");
            }
            if let Some(entry) = deleted {
                if entry.versions().len() != 1 {
                    return skip("Stale");
                }
                doc = Some(entry.id());
                restore = true;
            }
        }
        let entry = doc.map(|doc| bank.entry(doc)).transpose()?;
        let mut places = BTreeSet::new();
        if entry.is_none() || restore {
            if let Some(other) = &delta.other {
                places.clone_from(&other.binders);
            }
            if places.is_empty() {
                if !delta.destination.is_empty() {
                    places.insert(delta.destination.clone());
                } else if moved {
                    if let Some(mine) = &delta.mine {
                        places.clone_from(&mine.binders);
                    }
                }
            }
        } else if let Some(mine) = &delta.mine {
            places.clone_from(&mine.binders);
            places.extend(delta.add.iter().cloned());
            if row.kind == MergeKind::Removed || delta.removals || (delta.membership && delta.add.is_empty()) {
                places.retain(|key| !delta.remove.contains(key));
            }
        }
        let remove = places.is_empty() && delta.membership && !delta.remove.is_empty();
        if remove && entry.is_some_and(|e| e.versions().len() != 1) {
            return skip("Version_Delete");
        }
        let stem = bank.stem_for(id);
        let binders = places
            .iter()
            .filter_map(|key| ctx.binders.get(key))
            .map(|b| match entry {
                Some(e) => bank.place_in(b, e),
                None => bank.new_place_in(b, &stem),
            })
            .collect::<Vec<_>>();
        if binders.is_empty() && !remove {
            return skip("No_Binder");
        }
        if !delta.membership {
            if let Some(Err(error)) = delta.loaded.get() {
                messages.push(words.format("FX_Merge_Problem_Unreadable_Effect", &[label, &error.message]));
                return Ok(None);
            }
        }
        for key in &delta.missing {
            messages.push(words.format("FX_Merge_Problem_Missing_Binder", &[label, key]));
        }
        Ok(Some(Self { delta, id, doc, restore, binders, remove }))
    }

    fn incoming(&self, ctx: &Context, redirects: &BTreeMap<i32, i32>) -> Result<Arc<FxEffect>> {
        let parsed =
            self.delta.loaded.get().ok_or_else(|| AppError::internal("An effect was not prepared"))?.clone()?;
        let mut effect = if redirects.is_empty() {
            parsed
        } else {
            Arc::new(effect::retarget(&ctx.format, (*parsed).clone(), redirects))
        };
        if effect.effect_id() != self.id {
            Arc::make_mut(&mut effect).set_effect_id(self.id);
        }
        Ok(effect)
    }

    fn append(
        self,
        project: &mut Project,
        ctx: &Context,
        redirects: &BTreeMap<i32, i32>,
        edits: &mut Vec<FxChange>,
    ) -> Result<()> {
        let list = self.delta.other.as_ref().and_then(|v| v.list.clone());
        if let Some(doc) = self.doc {
            if self.remove {
                edits.push(FxChange::Remove(doc));
                return Ok(());
            }
            if self.restore {
                edits.push(FxChange::Add(doc));
            }
            if !self.delta.membership {
                edits.push(FxChange::Effect(doc, self.incoming(ctx, redirects)?));
            }
            if self.delta.takes_list() {
                edits.push(FxChange::ResourceList(
                    doc,
                    ResourceList { content: list, is_replacing: true, copy_of: None },
                ));
            }
            let entry = project.parts.get::<FxBank>()?.entry(doc)?;
            let changed = entry.binders().len() != self.binders.len()
                || self.binders.iter().any(|b| !entry.is_in_binder(b.path()));
            if changed {
                edits.push(FxChange::Binders(doc, self.binders));
            }
        } else {
            let has_tables = !project.parts.get::<FxBank>()?.table_binders().is_empty();
            let effect = self.incoming(ctx, redirects)?;
            let created = core::new_entry(
                project,
                NewEntry {
                    effect_id: self.id,
                    effect: (*effect).clone(),
                    binders: self.binders,
                    resource_list: ResourceList { content: list, ..Default::default() },
                    record: if has_tables { self.delta.record.clone() } else { RecordState::default() },
                    alias: String::new(),
                },
            )?;
            edits.push(FxChange::Add(created));
        }
        Ok(())
    }
}

pub(super) fn apply(project: &mut Project, view: u32, plan: &Plan) -> Result<Vec<String>> {
    let Some(group) = plan.groups.first() else { return Ok(Vec::new()) };
    let ctx = &group.of.target.ctx;
    project.parts.get::<FxViews>()?.get(view)?;
    let bank = project.parts.get::<FxBank>()?;
    if !Arc::ptr_eq(bank.format(), &ctx.format) {
        return Err(sb_core::merge::is_outdated(project));
    }
    bank.check_indexed()?;
    let mut effects = Vec::new();
    let mut imports = Imports::default();
    let mut messages = Vec::new();
    let mut redirects = BTreeMap::new();
    let mut used = BTreeSet::new();
    for group in plan.groups.iter().filter(|g| chosen(g)) {
        match &group.items[0].of.change {
            Change::Resource(import) => imports.add(bank, ctx, import, &mut messages)?,
            Change::Effect(delta) => {
                if let Some(change) = Chosen::checked(bank, group, delta, &mut messages)? {
                    if !used.insert((change.id, change.doc)) {
                        return Err(AppError::conflict(format!("Choose one incoming version of f{}", change.id)));
                    }
                    if change.id != delta.id && redirects.insert(delta.id, change.id).is_some() {
                        return Err(AppError::conflict(format!("Choose one new ID for f{}", delta.id)));
                    }
                    effects.push(change);
                } else if group.items[0].of.new_id.as_deref().is_some_and(|id| !id.is_empty()) {
                    // A skipped move leaves no redirect for its incoming callers. Publishing
                    // those proxies could send them to an unrelated effect at the old ID.
                    let problem = messages.pop().unwrap_or_else(|| ctx.words.get("MERGE_Outdated").to_owned());
                    return Err(AppError::conflict(problem));
                }
            }
        }
    }
    imports.validate(bank)?;
    let mut edits = Vec::new();
    let mut count = 0usize;
    for effect in effects {
        let n = edits.len();
        let moved = effect
            .delta
            .uses
            .targets
            .iter()
            .filter_map(|id| redirects.get(id).map(|to| format!("f{id} → f{to}")))
            .collect::<Vec<_>>();
        if !moved.is_empty() {
            messages.push(
                ctx.words.format("FX_Merge_Problem_Retargeted", &[&format!("f{}", effect.id), &moved.join(", ")]),
            );
        }
        if let Err(error) = effect.append(project, ctx, &redirects, &mut edits) {
            core::close_unused(project)?;
            return Err(error);
        }
        count += usize::from(edits.len() != n);
    }
    if !edits.is_empty() {
        if let Err(error) = FxStep::new(ctx.words.get("FX_Merge_Header"), edits).run(project, view) {
            core::close_unused(project)?;
            return Err(error);
        }
    }
    let staged = imports.stage(project)?;
    messages.insert(0, ctx.words.format("FX_Merge_Report_Applied", &[&count, &staged, &plan.source]));
    Ok(messages)
}
