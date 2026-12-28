//! The checks of a material, with those that need the whole project (`MaterialEditorChecks.cs`).

use std::collections::HashMap;

use rayon::prelude::*;
use sb_contract::{Project, Registry, Result, TaskContext};
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{gone, Binder, MaterialBank, MaterialFile, VanillaMaterials};
use crate::material::{check, is_blank, name_key, same_name, short_name, Finding, Severity};
use crate::scans::{texture_name, TextureIndex};

pub fn register(r: &mut Registry) {
    r.task("material/check", |cx, args| check_materials(&cx, args));
}

/// Something wrong with a material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MaterialProblem {
    pub severity: Severity,
    pub text: String,
    /// The param, sampler, texture or field it is about, for the search above the properties. Can be empty.
    pub target: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum CheckScope {
    /// Those with unsaved changes.
    Unsaved,
    Binder {
        binder: sb_contract::DocId,
    },
    All,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct CheckMaterials {
    pub scope: CheckScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct CheckResults {
    /// How many materials were checked.
    pub checked: usize,
    pub errors: usize,
    /// The errors come first.
    pub problems: Vec<FileProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileProblem {
    pub file: u32,
    pub short_name: String,
    #[serde(flatten)]
    pub problem: MaterialProblem,
}

/// What is wrong with a material.
pub fn check_file(project: &Project, binder: &Binder, file: &MaterialFile) -> Result<Vec<MaterialProblem>> {
    let words = project.shared.get::<Localization>();
    let problem = |finding: Finding| {
        let arguments: Vec<_> = finding.args.iter().map(|argument| argument as &dyn Argument).collect();
        MaterialProblem {
            severity: finding.severity,
            text: words.format(&format!("MAT_Check_{}", finding.code), &arguments),
            target: finding.target,
        }
    };
    Ok(findings(project, binder, file)?.into_iter().map(problem).collect())
}

/// The complete findings with stable check codes, for protocol clients.
pub fn findings(project: &Project, binder: &Binder, file: &MaterialFile) -> Result<Vec<Finding>> {
    let bank = project.parts.get::<MaterialBank>()?;
    let Some(material) = file.material() else { return Ok(Vec::new()) };
    let mut findings = check(material);

    // Models find only one of several files with the same name
    let name = short_name(&file.key);
    if bank.binders_with_name(binder.source, name) > 1 {
        if let Some((winner, ..)) = bank.file_named(binder.source, name).and_then(|file| bank.find(file)) {
            findings.push(Finding::warning("Shared_Name", "", [&winner.name]));
        }
    }

    let textures = project.parts.get::<TextureIndex>()?;
    if !textures.has_scan() {
        return Ok(findings);
    }
    // The games' own materials name many textures that aren't there, so only a path that isn't the game's is looked for
    let vanilla = project.parts.get::<VanillaMaterials>()?.find(binder, file);
    let mut vanilla_paths = HashMap::new();
    for (_, _, entry) in vanilla.into_iter().flat_map(|vanilla| vanilla.entries()) {
        if let Some(path) = entry.path() {
            vanilla_paths.entry(entry.name()).or_insert(path);
        }
    }
    for (_, _, entry) in material.entries() {
        let Some(path) = entry.path().filter(|path| !is_blank(path)) else { continue };
        if vanilla_paths.get(entry.name()).is_some_and(|vanilla| same_name(vanilla, path)) {
            continue;
        }
        let texture = texture_name(path);
        if textures.containers(texture).next().is_none() {
            findings.push(Finding::warning("Texture_Not_Found", entry.name(), [entry.name(), texture]));
        }
    }
    Ok(findings)
}

fn check_materials(cx: &TaskContext, args: CheckMaterials) -> Result<CheckResults> {
    cx.read(|project| {
        let bank = project.parts.get::<MaterialBank>()?;
        let binders: Vec<_> = match args.scope {
            CheckScope::Binder { binder } => vec![bank.binder(binder).ok_or_else(gone)?],
            CheckScope::Unsaved | CheckScope::All => bank.binders().iter().collect(),
        };
        let files = binders.iter().flat_map(|binder| binder.files().iter().map(move |file| (*binder, file)));
        let is_wanted = |file: &MaterialFile| args.scope != CheckScope::Unsaved || file.is_modified();
        let files: Vec<_> = files.filter(|(_, file)| file.material().is_some() && is_wanted(file)).collect();
        let check = |(binder, file): &(&Binder, &MaterialFile)| {
            let problem = |problem| {
                let short_name = short_name(&file.key).to_owned();
                (name_key(&binder.name), FileProblem { file: file.id, short_name, problem })
            };
            Ok(check_file(project, binder, file)?.into_iter().map(problem).collect::<Vec<_>>())
        };
        let mut problems: Vec<_> = files.par_iter().map(check).collect::<Result<Vec<_>>>()?.concat();
        problems.sort_by(|(a_binder, a), (b_binder, b)| {
            let is_warning = |problem: &FileProblem| problem.problem.severity == Severity::Warning;
            is_warning(a).cmp(&is_warning(b)).then_with(|| a_binder.cmp(b_binder))
        });
        let problems: Vec<_> = problems.into_iter().map(|(_, problem)| problem).collect();
        let errors = problems.iter().filter(|problem| problem.problem.severity == Severity::Error).count();
        Ok(CheckResults { checked: files.len(), errors, problems })
    })
}
