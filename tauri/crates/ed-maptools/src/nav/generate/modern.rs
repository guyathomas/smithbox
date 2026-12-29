//! Generate one n/o pair, or regenerate every model placed by the map. A prepared mesh
//! and the HKX documents are entirely private until both sets have succeeded.

use super::{
    super::{
        data::{Edited, Game},
        extra,
        models::{Change, Destination},
        operation,
        stitch::Neighbours,
        Session,
    },
    geometry::Geometry,
    sources::Input,
    tiles::{Clip, Tile},
};
use indexmap::IndexSet;
use sb_contract::{AppError, Result, TaskContext};
use sb_navmesh::{
    nav_generate::{self, regenerate},
    nav_model::{edit, NavmeshSet},
};
use sb_settings::Localization;
use sb_viewport::BoundingBox;
use std::sync::Arc;

pub fn model(cx: &TaskContext, s: &Session, input: &mut Input, dest: Destination) -> Result<Change> {
    let text = cx.shared().get::<Localization>();
    let options = &s.generation.options;
    let old = s.source.modern()?;
    let bad_template = || AppError::invalid(text.get("MAP_Navigation_Generate_Error_Template"));
    let template = nav_generate::find_template(old).ok_or_else(bad_template)?;
    let mesh = |i: usize| old.file_of(&old.navmeshes()[i])?.mesh.as_ref();
    let has_o = old.profile.has_o_set;
    let target = match dest {
        Destination::Add { .. } => old.models().into_iter().find(|m| {
            mesh(m.n_entry).is_some_and(|n| !n.faces.is_empty())
                && (!has_o || m.o_entry.and_then(mesh).is_some_and(|o| !o.faces.is_empty()))
        }),
        Destination::Slot { n } | Destination::Replace { n } => {
            let available =
                if matches!(dest, Destination::Slot { .. }) { edit::free_slots(old) } else { edit::removable(old) };
            Some(
                available
                    .into_iter()
                    .find(|m| m.n_entry == n)
                    .ok_or_else(|| AppError::invalid(text.get("MAP_Navigation_Model_Error_Slot")))?,
            )
        }
    };
    let mut geometry = Geometry::read(cx, input, Game::Havok, false, false)?;
    let mut points = Vec::new();
    let mut missing = IndexSet::new();
    let mut blockers = Vec::new();
    let preferred = input.parts.iter().find(|p| !p.info.asset && !p.info.blocker).and_then(|p| p.info.model_id());
    for part in &input.parts {
        let transform = part.world * input.to_local;
        if part.info.blocker {
            let bounds = if let Some(b) = part.blocker_bounds() {
                Some(b)
            } else {
                geometry.get(cx, &input.model, part)?.and_then(|l| BoundingBox::from_points(l.vertices.iter().copied()))
            };
            if let Some(bounds) = bounds {
                blockers.push(extra::blocker(bounds, &transform, 0.));
                continue;
            }
        } else if let Some(local) = geometry.get(cx, &input.model, part)?.filter(|l| !l.vertices.is_empty()) {
            points.extend(local.vertices.iter().map(|p| p.transform(&transform)));
            continue;
        }
        missing.insert(part.info.model.clone());
    }
    super::missing(&text, missing);
    let mut pn = options.n.get()?;
    pn.links &= old.profile.has_mesh_user_edges;
    let mut po = options.o.get()?;
    po.links &= old.profile.has_mesh_user_edges;
    cx.progress(1, 4)?;
    let n =
        operation(cx, nav_generate::generate(&points, &pn, target.as_ref().and_then(|t| mesh(t.n_entry)), &blockers))?;
    cx.progress(2, 4)?;
    let o = if has_o {
        Some(operation(
            cx,
            nav_generate::generate(&points, &po, target.as_ref().and_then(|t| t.o_entry).and_then(mesh), &blockers),
        )?)
    } else {
        None
    };
    cx.progress(3, 4)?;
    let n_doc = Arc::new(nav_generate::build_file(template, &n.mesh)?.ok_or_else(bad_template)?);
    let o_doc = if let Some(o) = o.as_ref() {
        Some(Arc::new(nav_generate::build_file(template, &o.mesh)?.ok_or_else(bad_template)?))
    } else {
        None
    };
    let mut map = old.clone();
    let (edits, entry, id) = match dest {
        Destination::Add { id } => {
            let edits = operation(cx, edit::add(&mut map, id, &n_doc, o_doc.as_ref(), None))?;
            let (entry, _) = edits.added.ok_or_else(|| AppError::internal("Missing generated model"))?;
            (edits, entry, id)
        }
        Destination::Slot { .. } | Destination::Replace { .. } => {
            let model = target.ok_or_else(bad_template)?;
            let rename =
                if matches!(dest, Destination::Slot { .. }) && options.name_after_collision { preferred } else { None };
            let edits = operation(cx, edit::generate(&mut map, &model, &n_doc, o_doc.as_ref(), rename))?;
            (edits, model.n_entry, rename.unwrap_or(model.model_id))
        }
    };
    map.replace_files(&edits.files)?;
    let mut message = text.format(
        "MAP_Navigation_Generate_Done",
        &[&n.mesh.faces.len(), &o.as_ref().map_or(0, |o| o.mesh.faces.len()), &id, &(points.len() / 3)],
    );
    if pn.links || has_o && po.links {
        message.push(' ');
        message += &text.format(
            "MAP_Navigation_Generate_Done_Links",
            &[
                &n.stats.jump_links,
                &n.stats.fall_links,
                &o.as_ref().map_or(0, |o| o.stats.jump_links),
                &o.as_ref().map_or(0, |o| o.stats.fall_links),
            ],
        );
    }
    if pn.spill > 0. || has_o && po.spill > 0. {
        message.push(' ');
        message += &text.format(
            "MAP_Navigation_Generate_Done_Spill",
            &[&n.stats.spilled_vertices, &o.as_ref().map_or(0, |o| o.stats.spilled_vertices)],
        );
    }
    cx.progress(4, 4)?;
    Ok(Change { message, n: entry, data: Edited::Havok(Box::new(map)) })
}

#[derive(Default)]
struct Counts {
    collisions: usize,
    assets: usize,
    cuts: usize,
    barriers: usize,
    stealth: usize,
    unplaced: usize,
    related: Option<String>,
}

fn input_for(cx: &TaskContext, s: &Session, source: &mut Input) -> Result<(regenerate::Input, Counts)> {
    let options = &s.generation.options;
    let links = s.source.modern()?.profile.has_mesh_user_edges;
    let mut input = regenerate::Input {
        n: options.n.get()?,
        o: options.o.get()?,
        seeds: std::mem::take(&mut source.seeds),
        keep_links: links && options.keep_links,
        seed_from_current: options.seed_from_current,
        keep_models: options.keep_models,
        current_face_height: options.current_face_height,
        keep_face_data: options.keep_face_data,
        derive_face_data: options.derive_face_data,
        stitch_neighbours: options.stitch_neighbours,
        snap_borders: options.snap_borders,
        ..Default::default()
    };
    input.n.links = links && options.regen_links_n;
    input.o.links = links && options.regen_links_o;
    let mut geometry = Geometry::read(cx, source, Game::Havok, options.high, true)?;
    let mut counts = Counts { unplaced: geometry.unplaced, ..Default::default() };
    let mut missing = IndexSet::new();
    for part in source.parts.iter().filter(|p| !p.info.asset) {
        let Some(id) = part.info.model_id() else { continue };
        let Some(local) = geometry.get(cx, &source.model, part)? else {
            missing.insert(part.info.model.clone());
            continue;
        };
        input.add(&local.place(&(part.world * source.to_local)), id, &local.materials);
        counts.collisions += 1;
    }
    let clip = Clip::of(&input.triangles);
    for part in source.parts.iter().filter(|p| p.info.asset && p.doc == s.source.id) {
        if options.skip_runtime_cuts && part.info.flag != 0 {
            counts.cuts += 1;
            continue;
        }
        let local = geometry.get(cx, &source.model, part)?;
        let stealth = local.is_some_and(|l| l.stealth);
        counts.stealth += usize::from(stealth);
        let Some(local) = local.filter(|l| !l.vertices.is_empty()) else {
            if !stealth {
                missing.insert(part.info.model.clone());
            }
            continue;
        };
        if local.barrier {
            counts.barriers += 1;
            continue;
        }
        input.add(&local.place(&(part.world * source.to_local)), -1, &[]);
        counts.assets += 1;
    }
    let text = cx.shared().get::<Localization>();
    super::missing(&text, missing);
    if let Some(tile) = Tile::small(&s.source.name).filter(|_| options.related_tiles) {
        let mut used = Vec::new();
        let mut added = 0usize;
        let mut skipped = 0usize;
        for (id, transform) in &source.related {
            let before = added;
            let mut name = "";
            for part in source.parts.iter().filter(|p| p.doc == *id) {
                name = &part.info.map;
                if options.skip_runtime_cuts && part.info.flag != 0 {
                    skipped += 1;
                    continue;
                }
                let Some(local) = geometry.get(cx, &source.model, part)?.filter(|l| !l.barrier) else { continue };
                let clipped = clip.triangles(&local.place(&(part.world * *transform)));
                if !clipped.is_empty() {
                    added += 1;
                    input.add(&clipped, -1, &[])
                }
            }
            if added > before {
                used.push(format!("{name} ({})", added - before))
            }
        }
        let mut absent: Vec<_> = source
            .model
            .locator
            .files()
            .iter()
            .filter(|file| {
                &*file.extension == "msb"
                    && tile.related(&file.name) == Some(true)
                    && !source.parents.contains(&*file.name)
            })
            .map(|file| file.name.to_string())
            .collect();
        absent.sort();
        absent.dedup();
        let names = if used.is_empty() { "-".to_owned() } else { used.join(", ") };
        let mut message = text.format("MAP_Navigation_Regenerate_Related_Done", &[&added, &names, &skipped]);
        if !absent.is_empty() {
            message.push(' ');
            message += &text.format("MAP_Navigation_Regenerate_Related_Not_Loaded", &[&absent.join(", ")]);
        }
        counts.related = Some(message);
    }
    if input.triangles.is_empty() {
        return Err(AppError::invalid(text.get("MAP_Navigation_Regenerate_Error_Input")));
    }
    Ok((input, counts))
}

pub fn regenerate(cx: &TaskContext, s: &Session, source: &mut Input) -> Result<(Edited, String)> {
    let (input, c) = input_for(cx, s, source)?;
    let map = s.source.modern()?;
    let neighbours = Neighbours::read(cx, map, input.stitch_neighbours, false)?;
    cx.progress(1, 3)?;
    let prepared = operation(cx, regenerate::prepare(map, &input))?;
    cx.progress(2, 3)?;
    let result = operation(cx, regenerate::apply(prepared, Some(&|id| neighbours.get(id))))?;
    source.stamp.neighbours = Some(neighbours);
    cx.progress(3, 3)?;
    let text = cx.shared().get::<Localization>();
    let empty = regenerate::SetReport::default();
    let n = result.sets.get(&NavmeshSet::N).unwrap_or(&empty);
    let o = result.sets.get(&NavmeshSet::O).unwrap_or(&empty);
    let mut message = text.format(
        "MAP_Navigation_Regenerate_Done",
        &[
            &c.collisions,
            &c.assets,
            &c.cuts,
            &input.seeds.len(),
            &n.kept,
            &n.generated,
            &o.kept,
            &o.generated,
            &result.replaced,
            &result.added,
            &result.removed,
            &result.connections,
            &result.cross_map_connections,
            &result.gates,
            &(n.links + o.links),
            &result.node_bank_faces_kept,
            &result.node_bank_faces_dropped,
            &(n.links_kept + o.links_kept),
            &c.unplaced,
        ],
    );
    let mut add = |s: String| {
        message.push(' ');
        message.push_str(&s);
    };
    if c.barriers > 0 {
        add(text.format("MAP_Navigation_Regenerate_Barriers_Done", &[&c.barriers]))
    }
    if c.stealth > 0 {
        add(text.format("MAP_Navigation_Regenerate_Stealth_Done", &[&c.stealth]))
    }
    if !result.skipped.is_empty() {
        add(text.format(
            "MAP_Navigation_Regenerate_Skipped",
            &[&result.skipped.iter().map(i32::to_string).collect::<Vec<_>>().join(", ")],
        ))
    }
    if let Some(related) = c.related {
        add(related)
    }
    if input.snap_borders {
        add(text.format(
            "MAP_Navigation_Regenerate_Borders_Done",
            &[&n.borders, &n.border_vertices, &o.borders, &o.border_vertices],
        ))
    }
    if !result.neighbours_not_loaded.is_empty() {
        add(text.format("MAP_Navigation_Regenerate_Neighbours_Not_Loaded", &[&result.neighbours_not_loaded.join(", ")]))
    }
    Ok((Edited::Havok(Box::new(result.map)), message))
}
