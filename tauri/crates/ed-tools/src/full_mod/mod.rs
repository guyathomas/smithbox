//! Review and build whole mod folders. Editors supply individual file mergers.
//! A revision number binds every choice and final publication to a reviewed plan.
mod binder;
mod choices;
mod folders;
mod material;
mod plan;
mod publish;
mod review;
mod services;

use sb_contract::{AppError, Part, Project, Registry, Result, TaskContext};
use serde::Deserialize;
use std::sync::Arc;
use ts_rs::TS;

use plan::{Analysis, Options};
use review::{Query, Resolve, State};

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "AnalyseFullMod")]
struct Analyse {
    sources: Vec<String>,
    options: Options,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "BuildFullMod")]
struct Build {
    id: u32,
    folder: String,
    report: bool,
}

struct Active {
    id: u32,
    result: Option<Arc<Analysis>>,
}
impl Part for Active {}

fn stale() -> AppError {
    AppError::conflict("This full mod merge review is no longer current")
}

fn current(project: &Project, id: u32) -> Result<&Arc<Analysis>> {
    project
        .parts
        .get::<Active>()
        .ok()
        .filter(|active| active.id == id)
        .and_then(|active| active.result.as_ref())
        .ok_or_else(stale)
}

fn analyse(cx: TaskContext, args: Analyse) -> Result<u32> {
    let id = cx.edit(|project| {
        let id = project.new_id();
        project.parts.insert(Active { id, result: None });
        Ok(id)
    })?;
    let plan = Analysis::analyse(&cx, &args.sources, args.options)?;
    cx.edit(|project| {
        plan.check(project)?;
        let active = project.parts.get_mut::<Active>()?;
        if active.id != id {
            return Err(stale());
        }
        active.result = Some(Arc::new(plan));
        Ok(id)
    })
}

fn state(project: &Project, query: Query) -> Result<State> {
    let plan = current(project, query.id)?;
    Ok(review::state(plan, &query, plan.check(project).is_err()))
}

fn checked(project: &Project, id: u32) -> Result<Arc<Analysis>> {
    let plan = current(project, id)?;
    plan.check(project)?;
    Ok(plan.clone())
}

fn choose(cx: TaskContext, args: Resolve) -> Result<u32> {
    let old = args.id;
    let mut plan = cx.read(|p| checked(p, old))?;
    review::resolve(&cx, Arc::make_mut(&mut plan), args)?;
    cx.check()?;
    cx.edit(|p| {
        checked(p, old)?;
        let id = p.new_id();
        p.parts.insert(Active { id, result: Some(plan) });
        Ok(id)
    })
}

fn build(cx: TaskContext, args: Build) -> Result<String> {
    let plan = cx.read(|p| checked(p, args.id))?;
    let output = plan.build(&cx, &args.folder, args.report)?;
    cx.read(|p| {
        checked(p, args.id)?;
        output.commit(&plan.folders.roots)
    })
}

pub fn register(r: &mut Registry) {
    r.task("project/full-mod/analyse", analyse);
    r.query("project/full-mod/state", state);
    r.task("project/full-mod/choose", choose);
    r.task("project/full-mod/build", build);
    r.edit("project/full-mod/forget", |p, id: u32| {
        if p.parts.get::<Active>().is_ok_and(|a| a.id == id) {
            p.parts.remove::<Active>();
        }
        Ok(())
    });
}
