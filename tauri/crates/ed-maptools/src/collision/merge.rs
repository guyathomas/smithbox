//! The selection order belongs to the Map view. All active source bodies are
//! transformed into the first body's local coordinates before rebuilding.
use super::{
    data::{stale, Work},
    write::{self, Replacement},
    Claim, Session, View,
};
use ed_map::{
    actions,
    entities::Role,
    havok_banks::Layer,
    session::{select, EntityKind, MapSession, MapViews},
};
use sb_collision::shapes::Mesh;
use sb_contract::{list::SelectMode, AppError, Description, Project, Result, TaskContext};
use sb_fields::Value;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
pub struct Summary {
    parts: Vec<Part>,
    layers: Vec<Row>,
    problems: Vec<String>,
    shared: usize,
}
#[derive(Serialize, TS)]
struct Part {
    object: u32,
    name: String,
    model: String,
}
#[derive(Serialize, TS)]
struct Row {
    layer: Layer,
    host: String,
    sources: usize,
    prior: usize,
    triangles: usize,
}
struct Merge {
    host: usize,
    sources: Vec<usize>,
}
struct Plan {
    summary: Summary,
    merges: Vec<Merge>,
}

fn selected(project: &Project, view: u32) -> Result<Vec<Part>> {
    let views = project.parts.get::<MapViews>()?;
    let maps = project.parts.get::<MapSession>()?;
    let mut parts = Vec::new();
    for &object in views.get(view)?.objects() {
        let map = maps.map_of(object)?;
        if map.entity(object)?.role() == Some(Role::Collision) {
            let Value::String(model) = map.value(object, "ModelName")? else { return Err(stale()) };
            parts.push(Part { object, name: map.name_of(object).into_owned(), model });
        }
    }
    Ok(parts)
}

fn plan(project: &Project, work: &Work) -> Result<Plan> {
    work.stamp.verify(project)?;
    let view = work.stamp.view;
    let words = project.shared.get::<Localization>();
    let mut summary = Summary { parts: selected(project, view)?, problems: vec![], layers: vec![], shared: 0 };
    let mut merges = Vec::new();
    let Some((host, sources)) = summary.parts.split_first() else { return Ok(Plan { summary, merges }) };
    let files = |id| {
        work.pieces.iter().enumerate().filter_map(move |(i, p)| {
            let f = &work.files[p.file];
            (p.object == id && f.layer != Layer::FallProtection).then_some((i, f))
        })
    };
    if files(host.object).next().is_none() {
        summary.problems.push(words.format("MAP_CollisionEditor_Merge_No_Collision", &[&host.name]));
    }
    for (piece, file) in files(host.object) {
        if file.dirty() {
            summary.problems.push(words.format("MAP_CollisionEditor_Merge_Pending", &[&file.name]));
        }
        merges.push(Merge { host: piece, sources: vec![] });
    }
    for source in sources {
        if source.model.eq_ignore_ascii_case(&host.model) {
            summary.problems.push(words.format("MAP_CollisionEditor_Merge_Same_Model", &[&source.name, &host.model]));
            continue;
        }
        if files(source.object).next().is_none() {
            summary.problems.push(words.format("MAP_CollisionEditor_Merge_No_Collision", &[&source.name]));
        }
        for (piece, file) in files(source.object) {
            if file.dirty() {
                summary.problems.push(words.format("MAP_CollisionEditor_Merge_Pending", &[&file.name]));
            }
            if let Some(layer) = merges.iter_mut().find(|m| work.files[work.pieces[m.host].file].layer == file.layer) {
                layer.sources.push(piece);
            } else {
                summary.problems.push(words.format(
                    "MAP_CollisionEditor_Merge_Missing_Layer",
                    &[&source.name, &format!("{:?}", file.layer), &host.name],
                ));
            }
        }
    }
    let map = project.parts.get::<MapSession>()?.map_of(host.object)?;
    summary.shared=map.of_kind(EntityKind::Part).filter(|(id,e)|{
        e.role()==Some(Role::Collision)&&*id!=host.object&&!sources.iter().any(|p|p.object==*id)&&
            matches!(map.value(*id,"ModelName"),Ok(Value::String(model))if model.eq_ignore_ascii_case(&host.model))
    }).count();
    merges.retain(|m| !m.sources.is_empty());
    for merge in &merges {
        let file = &work.files[work.pieces[merge.host].file];
        let triangles = merge
            .sources
            .iter()
            .flat_map(|&s| &work.files[work.pieces[s].file].bodies)
            .map(|b| b.triangles().len())
            .sum();
        summary.layers.push(Row {
            layer: file.layer,
            host: file.name.clone(),
            sources: merge.sources.len(),
            prior: file.bodies[0].triangles().len(),
            triangles,
        });
    }
    if summary.problems.is_empty() && merges.is_empty() && !sources.is_empty() {
        summary.problems.push(words.get("MAP_CollisionEditor_Merge_Nothing").to_owned());
    }
    Ok(Plan { summary, merges })
}

pub fn summary(project: &Project, args: View) -> Result<Summary> {
    let session = super::session(project, args.view).ok_or_else(stale)?;
    Ok(plan(project, &session.work)?.summary)
}

fn rebuild(cx: &TaskContext, work: &Work, merge: Merge) -> Result<Replacement> {
    let host = &work.pieces[merge.host];
    let file = &work.files[host.file];
    let body = file.bodies.first().ok_or_else(stale)?;
    let inverse = (*body.transform() * host.world).invert().ok_or_else(stale)?;
    let mut vertices = body.vertices().to_vec();
    let mut triangles = body.triangles().to_vec();
    let mut materials = body.materials().to_vec();
    for index in merge.sources {
        cx.check()?;
        let piece = &work.pieces[index];
        for source in &work.files[piece.file].bodies {
            let to_host = *source.transform() * piece.world * inverse;
            let det = to_host.determinant();
            if !det.is_finite() || det == 0. {
                return Err(AppError::invalid("Singular collision placement"));
            }
            let offset = i32::try_from(vertices.len()).map_err(|_| stale())?;
            vertices.extend(source.vertices().iter().map(|v| v.transform(&to_host)));
            i32::try_from(vertices.len()).map_err(|_| AppError::invalid("Too many vertices for a collision mesh"))?;
            for &[a, b, c] in source.triangles() {
                let indices = if det < 0. { [a, c, b] } else { [a, b, c] };
                triangles.push(indices.map(|i| i + offset));
            }
            materials.extend_from_slice(source.materials());
        }
    }
    let mut replacement = Replacement::new(file);
    let mesh = Mesh { vertices: &vertices, triangles: &triangles, materials: &materials };
    replacement.rebuild(body, mesh, body.keys(), false)?;
    Ok(replacement)
}

pub fn apply(cx: &TaskContext, guard: Claim, next: &Session, parts: Vec<u32>) -> Result<Vec<String>> {
    let view = guard.view;
    let work = &next.work;
    let Plan { summary, merges } = cx.read(|p| plan(p, work))?;
    if summary.parts.len() < 2 || !summary.parts.iter().map(|p| p.object).eq(parts.iter().copied()) {
        return Err(stale());
    }
    if !summary.problems.is_empty() {
        return Err(AppError::refused(summary.problems.join(" ")));
    }
    let Some((&host, sources)) = parts.split_first() else { return Err(stale()) };
    let mut changes = Vec::new();
    for merge in merges {
        changes.push(rebuild(cx, work, merge)?);
    }
    let words = cx.shared().get::<Localization>();
    let desc =
        Description::new(words.format("MAP_CollisionEditor_Merge_History", &[&parts.len(), &summary.parts[0].name]));
    write::save(cx, |project| {
        guard.check(project)?;
        if !selected(project, view)?.iter().map(|p| p.object).eq(parts.iter().copied()) {
            return Err(stale());
        }
        let changed = write::apply(project, &work.stamp, changes, Some(desc), |project| {
            actions::delete(project, sources, false)?.ok_or_else(stale)?.run(project)?;
            Ok(())
        })?;
        super::after_write(project, view, next, false);
        select(project, view, &[host], SelectMode::Replace)?;
        Ok(changed)
    })
}
