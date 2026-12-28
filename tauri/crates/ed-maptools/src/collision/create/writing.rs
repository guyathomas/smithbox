use super::super::{
    after_write,
    write::{self, Replacement},
    Claim, Session, Sessions,
};
use super::{
    fall::{self, Protection},
    parts, stale, CreateFile, Draft, Drafts,
};
use ed_map::{
    entities::Role,
    havok_banks::{read_template, CollisionReview, Layer},
};
use sb_collision::{fall_shapes, naming::Naming, shapes};
use sb_contract::{AppError, Result, TaskContext};
use sb_project::project_model::containers_game;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct Finish {
    view: u32,
    version: u32,
    token: u32,
    overwrite: bool,
}

#[derive(Serialize, TS)]
pub(super) struct Created {
    object: u32,
    model: String,
    files: Vec<String>,
    saved: Vec<String>,
    triangles: usize,
    walls: Option<fall::Stats>,
}

fn change(cx: &TaskContext, draft: &Draft, file: &CreateFile, fall: Option<&Protection>) -> Result<Replacement> {
    let map = draft.target.map;
    let layer = file.layer;
    let is_fall = layer == Layer::FallProtection;
    let problem = || AppError::refused(format!("Cannot build collision for {}", file.name));
    let mut document = if file.exists {
        draft.originals.get(&file.name).ok_or_else(stale)?.document().clone()
    } else {
        read_template(cx, map, layer, |doc| {
            if is_fall {
                fall_shapes::is_template(doc).unwrap_or(false)
            } else {
                shapes::template_body(&doc.objects).ok().flatten().is_some()
            }
        })?
        .ok_or_else(|| AppError::refused(format!("There is no usable template for {}", file.name)))?
    };

    let graph = &mut document.objects;
    let spec = &draft.spec;
    if is_fall {
        fall.ok_or_else(stale)?.write(&mut document, spec.stamp.game)?;
    } else if file.exists {
        // Existing collision may have a custom body name, filter and material table.
        // Replace only its supported shape. A whole-mesh overwrite retains no
        // Sekiro triangle keys, so Replacement's empty mapping clears the marks.
        let old = shapes::template_body(graph)?.ok_or_else(problem)?;
        let built =
            shapes::build_mesh(graph, old.shape.ok_or_else(problem)?, draft.mesh.mesh())?.ok_or_else(problem)?;
        if built.keys.iter().all(Option::is_none) || !shapes::set_shape(graph, old.at, built.shape)? {
            return Err(problem());
        }
    } else {
        let naming = Naming::new(containers_game(spec.stamp.game)?);
        let body = naming.body_name(&layer.letter().to_string(), &spec.number);
        if !shapes::make_new_collision(graph, &spec.number, draft.mesh.mesh(), Some(&body))? {
            return Err(problem());
        }
    }
    Ok(Replacement {
        map,
        name: file.name.clone(),
        model: spec.model.clone(),
        document,
        original: None,
        keys: Default::default(),
    })
}

fn apply(cx: &TaskContext, request: &Finish, guard: Claim, session: &Session) -> Result<Created> {
    let view = request.view;
    let (draft, world, place) = cx.read(|p| {
        guard.check(p)?;
        let draft = Draft::current(p, view, request.token)?;
        if draft.spec.overwrite != request.overwrite {
            return Err(AppError::refused("Review the existing files and parts before overwriting this collision"));
        }
        let (world, place) = draft.spec.placement(p)?;
        Ok((draft, world, place))
    })?;
    let spec = &draft.spec;
    let game = spec.stamp.game;
    let fall = spec
        .fall
        .map(|options| Protection::build(cx, &spec.stamp, &spec.model, &draft.mesh, &world, options))
        .transpose()?;
    let mut changes = Vec::new();
    for file in &spec.files {
        if file.layer == Layer::FallProtection && fall.as_ref().is_none_or(|w| w.walls.bodies.is_empty()) {
            continue;
        }
        cx.check()?;
        changes.push(change(cx, &draft, file, fall.as_ref())?);
    }
    if changes.is_empty() {
        return Err(AppError::refused("No fall protection walls matched these options"));
    }
    for change in &changes {
        cx.check()?;
        if let Some(review) = draft.originals.get(&change.name) {
            review.check(cx)?;
        } else {
            CollisionReview::check_new(cx, change.map, &change.name)?;
        }
    }
    let files = changes.iter().map(|f| f.name.clone()).collect();
    let mut object = spec.placed.first().copied();
    let saved = write::save(cx, |p| {
        guard.check(p)?;
        Draft::current(p, view, draft.token)?;
        if let Some(check) = fall.as_ref().and_then(|f| f.check.as_ref()) {
            check.verify(p, &spec.stamp, &spec.model)?;
        }
        let added = if let Some(place) = place {
            let map = spec.target.open(p)?;
            let naming = Naming::new(containers_game(game)?);
            let part = parts::prepare(map, naming, &spec.model, place, Role::Collision, |_| Ok(()))?;
            Some(parts::add(p, map, part, place)?)
        } else {
            None
        };
        for change in &mut changes {
            if let Some(review) = draft.originals.get(&change.name) {
                change.original = Some(review.original(p)?);
            }
        }
        let changed = write::apply(p, &spec.stamp, changes, None, |p| {
            if let Some(added) = added {
                object = Some(*added.objects.first().ok_or_else(stale)?);
                added.step.run(p)?;
            }
            Ok(())
        })?;
        p.parts.get_or_default::<Drafts>().plans.remove(&view);
        after_write(p, view, session, false);
        Ok(changed)
    })?;
    Ok(Created {
        object: object.ok_or_else(stale)?,
        model: spec.model.clone(),
        triangles: draft.mesh.triangles.len(),
        walls: fall.as_ref().map(|f| f.info(game)),
        files,
        saved,
    })
}

pub(super) fn commit(cx: TaskContext, request: Finish) -> Result<Created> {
    let (guard, next, _) = Claim::begin(&cx, request.view, request.version)?;
    let result = apply(&cx, &request, guard, &next);
    if result.is_err() {
        let _ = cx.uncancellable().edit(|p| {
            guard.check(p)?;
            p.parts.get_or_default::<Sessions>().requests.remove(&request.view);
            Ok(())
        });
    }
    result
}
