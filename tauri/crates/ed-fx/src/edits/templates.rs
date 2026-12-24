//! Nodes that the user keeps with the project to add them to other effects (`FxTemplates.cs`). Each is an effect of its
//! own, `.smithbox/Project/FX/Templates/<game>/<name>.fxr`, whose root has the node as its only child.

use chrono::Local;
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_fx::fxr3::{Fxr, FxrAction, FxrNode, FxrState, FxrVersion};
use sb_fxmodel::fx_model::{FxEffect, FxrEffect, ItemId};
use sb_io::SoulsFile;
use sb_project::project_model::names::culture_key;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use std::collections::BTreeMap;

use super::{nodes, text_of};
use crate::core::{open_effect, FxBank};

const STARTER: &str = "Starter - ";

/// A template, and the number of states that its effect had.
#[derive(Debug, Clone)]
pub struct Template {
    pub node: FxrNode,
    pub states: usize,
}

fn unsupported() -> AppError {
    AppError::unsupported("Only the effects from Dark Souls III on have templates")
}

fn folder(project: &Project) -> Result<VfsPath> {
    // The names of C#'s `FxrGame`
    let game = match project.parts.get::<ProjectModel>()?.descriptor.project_type {
        ProjectType::DS3 => "DS3",
        ProjectType::SDT => "SDT",
        ProjectType::ER => "ER",
        ProjectType::AC6 => "AC6",
        ProjectType::NR => "NR",
        _ => return Err(unsupported()),
    };
    VfsPath::new(&format!("/.smithbox/Project/FX/Templates/{game}"))
}

fn files(project: &Project) -> Result<&ProjectFiles> {
    Ok(&project.parts.get::<ProjectModel>()?.files)
}

/// The names of the templates for the project's game. None for the older games.
pub fn names(project: &Project) -> Result<Vec<String>> {
    let Ok(folder) = folder(project) else { return Ok(Vec::new()) };
    let listed = files(project)?.project().list(&folder)?;
    let name = |name: String| {
        let end = name.len().checked_sub(4).filter(|end| name.is_char_boundary(*end))?;
        name[end..].eq_ignore_ascii_case(".fxr").then(|| name[..end].to_owned())
    };
    let mut names: Vec<_> =
        listed.into_iter().filter(|file| !file.is_folder).filter_map(|file| name(file.name)).collect();
    names.sort_by_cached_key(|name| culture_key(name));
    Ok(names)
}

/// The name with `_` for what Windows doesn't allow in the name of a file. None if nothing is left.
pub fn clean(name: &str) -> Option<String> {
    let is_invalid = |c: char| c < ' ' || r#""<>|:*?\/"#.contains(c);
    let clean: String = name.trim().chars().map(|c| if is_invalid(c) { '_' } else { c }).collect();
    (!clean.is_empty()).then_some(clean)
}

/// Whether a template would be written over.
pub fn exists(project: &Project, name: &str) -> Result<bool> {
    let Some(name) = clean(name) else { return Ok(false) };
    Ok(files(project)?.project().exists(&folder(project)?.join(&format!("{name}.fxr"))?))
}

fn write(project: &Project, name: &str, source: &FxrEffect, states: &[FxrState], node: &FxrNode) -> Result<VfsPath> {
    let mut effect = Fxr::new(source.game(), 0);
    if !states.is_empty() {
        effect.states = states.iter().map(FxrState::as_new).collect();
    }
    effect.root.children.push(node.as_new());
    if effect.version == FxrVersion::Sekiro {
        effect.rebuild_references();
    }
    let path = folder(project)?.join(&format!("{name}.fxr"))?;
    files(project)?.write(&path, &effect.to_bytes()?, &WriteOptions::NO_COPIES)?;
    Ok(path)
}

/// Keeps a node as a template, over one with the name. Gives the name that it has.
pub fn save(project: &mut Project, doc: DocId, node: ItemId, name: &str) -> Result<String> {
    let text = text_of(project);
    let name = clean(name).ok_or_else(|| AppError::invalid(text("FX_Edit_Template_No_Name", &[])))?;
    let effect = open_effect(project, doc)?;
    let FxEffect::Fxr(effect) = &*effect else { return Err(unsupported()) };
    let gone = || AppError::not_found("This part of the effect isn't there any more");
    let node = effect.node(node).ok_or_else(gone)?;
    let path = write(project, &name, effect, &effect.fxr().states, node)
        .map_err(|error| failed(text("FX_Template_Failed_Save", &[&name]), error))?;
    tracing::info!("{}", text("FX_Template_Saved", &[&name, path.relative()]));
    Ok(name)
}

fn failed(message: String, error: AppError) -> AppError {
    AppError { message, ..error.clone().with_details(error.message) }
}

pub fn load(project: &Project, name: &str) -> Result<Template> {
    let read = || {
        let data = files(project)?.project().read(&folder(project)?.join(&format!("{name}.fxr"))?)?;
        let (effect, _) = sb_containers::read_file::<Fxr>(&data)?;
        let states = effect.states.len();
        let node = effect.root.children.into_iter().next();
        let node = node.ok_or_else(|| AppError::invalid("The effect of the template has no node"))?;
        Ok(Template { node, states })
    };
    read().map_err(|error| failed(text_of(project)("FX_Template_Failed_Load", &[name]), error))
}

/// Moves a template to the folder `.archive` beside it.
pub fn archive(project: &Project, name: &str) -> Result<()> {
    let run = || {
        let (files, folder) = (files(project)?, folder(project)?);
        move_to(files, &folder, &format!("{name}.fxr"), &format!(".archive/{name}"), ".fxr", false)
    };
    run().map_err(|error| failed(text_of(project)("FX_Template_Failed_Remove", &[name]), error))
}

/// Puts a file of the project somewhere else in its folder: with the time in its name if there is one already, or
/// always. Nothing happens if there is no file.
pub(super) fn move_to(
    files: &ProjectFiles,
    folder: &VfsPath,
    name: &str,
    to: &str,
    extension: &str,
    is_dated: bool,
) -> Result<()> {
    let from = folder.join(name)?;
    let Some(data) = files.project().try_read(&from)? else { return Ok(()) };
    let mut target = folder.join(&format!("{to}{extension}"))?;
    if is_dated || files.project().exists(&target) {
        target = folder.join(&format!("{to}_{}{extension}", Local::now().format("%Y%m%d_%H%M%S")))?;
    }
    files.write(&target, &data, &WriteOptions::NO_COPIES)?;
    files.remove(&from).map(drop)
}

// ---- Starters ----

/// The numbers that a branch stores, and one for each action and curve.
fn size(node: &FxrNode) -> usize {
    let of_action = |action: &FxrAction| {
        let lists: usize = action.section10s.iter().map(Vec::len).sum();
        let curves = action.properties1.iter().chain(&action.properties2);
        let of_curves: usize = curves
            .map(|curve| {
                let of_modifiers = curve.modifiers.iter().map(|modifier| {
                    let inner: usize = modifier.properties.iter().map(|curve| 1 + curve.fields.len()).sum();
                    1 + modifier.fields.len() + inner
                });
                1 + curve.fields.len() + of_modifiers.sum::<usize>()
            })
            .sum();
        1 + action.fields1.len() + action.fields2.len() + lists + of_curves
    };
    node.walk().flat_map(FxrNode::all_actions).map(of_action).sum()
}

/// What a node is an example of.
fn kind(effect: &FxrEffect, node: &FxrNode) -> Option<String> {
    match node.r#type {
        nodes::BASIC if node.children.is_empty() => {
            let mut actions = node.configs.first()?.actions.iter();
            let schema = effect.schema();
            let appearance = actions.find_map(|action| schema.action(action.r#type.into()).filter(|a| a.is_appearance));
            Some(appearance?.name.clone())
        }
        nodes::EMITTER if !node.children.is_empty() => Some("Node Emitter".to_owned()),
        nodes::LEVELS_OF_DETAIL if !node.children.is_empty() => Some("Levels of Detail".to_owned()),
        _ => None,
    }
}

/// Makes a template of each kind of node from the simplest that the project's effects have, so that none of the game's
/// data comes with the program. Gives their number.
pub fn build_starters(cx: &TaskContext) -> Result<usize> {
    let (sources, text) = cx.read(|project| {
        folder(project)?;
        let bank = project.parts.get::<FxBank>()?;
        bank.check_indexed()?;
        let sources = bank.effects().map(|entry| bank.source(entry.id())).collect::<Result<Vec<_>>>()?;
        Ok((sources, text_of(project)))
    })?;
    let mut best: BTreeMap<String, (usize, FxrEffect, FxrNode)> = BTreeMap::new();
    for (done, source) in sources.iter().enumerate() {
        cx.progress(done, sources.len())?;
        let Ok(effect) = source.read() else { continue };
        let FxEffect::Fxr(effect) = &*effect else { continue };
        if effect.fxr().states.len() != 1 {
            continue;
        }
        for node in &effect.fxr().root.children {
            let Some(kind) = kind(effect, node) else { continue };
            let size = size(node);
            if best.get(&kind).is_none_or(|(known, ..)| size < *known) {
                // Without its other nodes, as only its states and format are needed
                let mut rest = Fxr::new(effect.game(), 0);
                rest.states.clone_from(&effect.fxr().states);
                let rest = FxrEffect::new(rest, effect.schema().clone(), effect.game());
                best.insert(kind, (size, rest, node.clone()));
            }
        }
    }
    cx.read(|project| {
        for (kind, (_, source, node)) in &best {
            let name = clean(&format!("{STARTER}{kind}")).unwrap_or_default();
            write(project, &name, source, &source.fxr().states, node)
                .map_err(|error| failed(text("FX_Template_Failed_Save", &[&name]), error))?;
        }
        tracing::info!(
            "{}",
            text("FX_Template_Starters_Built", &[&best.len().to_string(), folder(project)?.relative()])
        );
        Ok(best.len())
    })
}
