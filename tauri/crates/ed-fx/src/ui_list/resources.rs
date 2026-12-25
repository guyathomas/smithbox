//! The textures and models that an effect uses, and those that wait to be saved (`FxResourcesTool.cs`).

use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{usage, FxContent, FxEffect, ItemId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use ts_rs::TS;

use super::views::FxViews;
use crate::core::{open_effect, FxBank, IndexedResource, PendingResource, ResourceKind};

pub(super) fn register(r: &mut Registry) {
    r.edit("fx/resources", |project, args: OfFxDocument| {
        let effect = open_effect(project, args.doc)?;
        resources_of(project, args.doc, &effect)
    });
    r.query("fx/resources/pending", |project, (): ()| Ok(pending(project.parts.get::<FxBank>()?)));
    r.edit("fx/resources/remove-pending", |project, args: RemovePendingFx| {
        let bank = project.parts.get_mut::<FxBank>()?;
        let gone = || AppError::not_found("The import isn't waiting any more");
        let resource = bank.pending_resources().find(|pending| is_it(pending, &args)).cloned().ok_or_else(gone)?;
        bank.remove_pending(&resource);
        project.update_unsaved();
        FxViews::announce(project);
        Ok(())
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OfFxDocument {
    doc: DocId,
}

/// A texture or model with the actions that use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxResource")]
pub struct Resource {
    /// `texture` or `model`.
    pub kind: String,
    pub id: i32,
    /// `s88610_a`, or as the binders have it.
    pub name: String,
    /// The file that the game loads. None if no binder has one.
    pub file: Option<String>,
    /// The paths of the binders with the file.
    pub binders: Vec<String>,
    /// Whether one of these has the effect too.
    pub is_near: bool,
    /// The first action that uses it.
    #[ts(type = "number")]
    pub action: ItemId,
    /// The names of the actions, each once.
    pub actions: Vec<String>,
}

/// A use of a texture or model in an action.
pub(crate) struct Use {
    kind: ResourceKind,
    pub id: i32,
    texture_type: Option<String>,
    pub action: ItemId,
    name: String,
}

pub(crate) fn uses_in(effect: &FxEffect) -> Vec<Use> {
    let actions = usage::actions(effect);
    let name_of = |type_id: i32, name: Option<&String>| name.cloned().unwrap_or_else(|| type_id.to_string());
    if let FxEffect::Fxr(fxr) = effect {
        let ids: HashMap<_, _> =
            (actions.iter()).filter_map(|action| Some((std::ptr::from_ref(fxr.action(action.id)?), action))).collect();
        // As in C#, an effect has none if one of its actions can't be read
        let resources = fxr.fxr().resources(fxr.schema(), fxr.game()).unwrap_or_default();
        let found = resources.into_iter().filter_map(|resource| {
            let action = ids.get(&std::ptr::from_ref(resource.action))?;
            Some(Use {
                kind: ResourceKind::from_schema(resource.kind)?,
                id: resource.id,
                texture_type: resource.texture_type.map(str::to_owned),
                action: action.id,
                name: name_of(action.type_id, action.name.as_ref()),
            })
        });
        return found.filter(|found| found.id > 0).collect();
    }
    let mut found = Vec::new();
    for action in &actions {
        for value in effect.values(action.id).unwrap_or_default() {
            let kind = value.resource.as_deref().and_then(ResourceKind::from_schema);
            let (Some(kind), FxContent::Numbers(numbers)) = (kind, &value.content) else { continue };
            // Those from 99990 on aren't files
            let Some(id) = numbers.first().filter(|id| **id > 0.0 && **id < 99990.0) else { continue };
            found.push(Use {
                kind,
                id: *id as i32,
                texture_type: value.texture_type,
                action: action.id,
                name: name_of(action.type_id, action.name.as_ref()),
            });
        }
    }
    found
}

fn kind_name(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Texture => "texture",
        ResourceKind::Model => "model",
        ResourceKind::Animation => "anibnd",
    }
}

/// The textures and models of an effect: first those that no binder has, then those that only other binders have.
pub fn resources_of(project: &Project, doc: DocId, effect: &FxEffect) -> Result<Vec<Resource>> {
    let bank = project.parts.get::<FxBank>()?;
    let entry = bank.entry(doc)?;
    let is_older = bank.format().is_ffx();
    let mut resources: Vec<Resource> = Vec::new();
    let mut known: HashMap<(&str, i32, Option<String>), usize> = HashMap::new();
    let uses = uses_in(effect).into_iter().filter(|found| found.kind != ResourceKind::Animation);
    for Use { kind, id, texture_type, action, name } in uses {
        let texture_type = texture_type.filter(|_| kind == ResourceKind::Texture);
        let key = (kind_name(kind), id, texture_type.clone());
        if let Some(index) = known.get(&key) {
            let actions = &mut resources[*index].actions;
            if !actions.contains(&name) {
                actions.push(name);
            }
            continue;
        }
        let index = bank.resources(kind);
        let plain = format!("s{id:05}");
        let typed = texture_type.as_ref().map(|of| format!("{plain}_{of}"));
        // The game loads the file with the type if there is one. The older games have other numbers of digits
        let file: Option<&IndexedResource> = match is_older {
            true => index.with_id(id),
            false => typed.as_ref().and_then(|name| index.get(name)).or_else(|| index.get(&plain)),
        };
        known.insert(key, resources.len());
        resources.push(Resource {
            kind: kind_name(kind).to_owned(),
            id,
            name: match file.filter(|_| is_older) {
                Some(file) => file.name.to_string(),
                None => typed.unwrap_or(plain),
            },
            file: file.map(|file| file.name.to_string()),
            binders: file.iter().flat_map(|file| file.places.iter()).map(|place| place.path().to_string()).collect(),
            is_near: file.is_some_and(|file| file.places.iter().any(|place| entry.is_in_binder(place.path()))),
            action,
            actions: vec![name],
        });
    }
    let order = |resource: &Resource| match resource.file {
        None => 0,
        Some(_) if !resource.is_near => 1,
        Some(_) => 2,
    };
    resources.sort_by(|a, b| (order(a), &a.kind, a.id).cmp(&(order(b), &b.kind, b.id)));
    Ok(resources)
}

/// An import that the next save writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "PendingFxResource")]
struct Pending {
    /// `texture`, `model` or `anibnd`.
    kind: String,
    /// `s12345_a.tpf`
    file: String,
    /// Whether a binder had a file with this name.
    replaces: bool,
    /// The names of the binders that get it.
    binders: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
struct RemovePendingFx {
    kind: String,
    file: String,
}

fn is_it(pending: &PendingResource, args: &RemovePendingFx) -> bool {
    kind_name(pending.kind) == args.kind && pending.file_name == args.file
}

fn pending(bank: &FxBank) -> Vec<Pending> {
    let pending = |resource: &std::sync::Arc<PendingResource>| Pending {
        kind: kind_name(resource.kind).to_owned(),
        file: resource.file_name.clone(),
        replaces: resource.is_replacing,
        binders: resource.binders().map(|binder| binder.name.clone()).collect(),
    };
    bank.pending_resources().map(pending).collect()
}
