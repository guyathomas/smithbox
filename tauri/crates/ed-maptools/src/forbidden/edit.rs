use super::*;
use sb_contract::Description;
use sb_io::Vector2;
use sb_viewport::BoundingBox;

#[derive(Deserialize, TS)]
pub(super) struct Request {
    view: u32,
    revision: u32,
    action: Action,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum Action {
    Map { id: DocId },
    Select { index: usize },
    Create,
    NewType { multi: bool },
    Type { multi: bool },
    Center { point: [f32; 3] },
    Size { point: [f32; 3] },
    Rotate { point: [f32; 3] },
    Reset,
    Duplicate,
    Delete,
    FitGrid,
    Frame,
    InFront,
    Around,
    Edit { enabled: bool },
    Place,
}

pub(super) fn bounds(p: &Project, view: u32, map: &Map) -> Option<BoundingBox> {
    let selection = p.parts.get::<MapViews>().ok()?.get(view).ok()?.objects();
    if selection.is_empty() {
        return None;
    }
    let inverse = map.root.invert()?;
    scene::object_models(p, view, selection)
        .ok()?
        .into_iter()
        .filter_map(|m| m.bounds)
        .map(|b| b.transform(&inverse))
        .reduce(BoundingBox::combine)
}

fn point([x, y, z]: [f32; 3]) -> Result<Vector3> {
    if [x, y, z].iter().all(|v| v.is_finite()) {
        Ok(Vector3::new(x, y, z))
    } else {
        Err(AppError::invalid("A box coordinate must be finite"))
    }
}

fn invalid() -> AppError {
    AppError::conflict("Select a box in the current map")
}
fn stale() -> AppError {
    AppError::conflict("Forbidden regions or selection changed")
}

pub(super) fn replace(p: &mut Project, map: &Map, document: Mfr, name: &str) -> Result<()> {
    if !same(&mfr::get(p, map.id)?, &map.data) {
        return Err(stale());
    }
    if !(document.grid_size.is_finite() && xyz(document.origin).iter().all(|v| v.is_finite()))
        || document.entries.iter().any(|e| {
            let (a, b) = boxes::footprint(e);
            [a, b, e.center, e.half_extents, e.axis_x, e.axis_y, e.axis_z]
                .into_iter()
                .flat_map(xyz)
                .any(|n| !n.is_finite())
        })
    {
        return Err(AppError::invalid("The box exceeds the coordinate range"));
    }
    mfr::replace(p, map.id, document, Description::new(format!("{name} ({})", map.name)))?;
    Ok(())
}

pub(super) fn add(p: &mut Project, map: &Map, entry: Entry) -> Result<usize> {
    let mut document = map.data.as_deref().cloned().unwrap_or_default();
    let index = document.entries.len();
    document.entries.push(entry);
    replace(p, map, document, "Add forbidden region")?;
    Ok(index)
}

pub(super) fn from_world(map: &Map, world: Vector3, kind: EntryType, surface: bool) -> Result<Entry> {
    let inverse = map.root.invert().ok_or_else(|| AppError::invalid("Map transform is singular"))?;
    let center = world.transform(&inverse) + if surface { Vector3::UNIT_Y * 2. } else { Vector3::ZERO };
    Ok(Entry { r#type: kind, center, half_extents: Vector3::splat(2.), ..Default::default() })
}

pub(super) fn action(p: &mut Project, request: Request) -> Result<Info> {
    let Request { view, revision, action } = request;
    let hook = existing(p, view).ok_or_else(stale)?;
    let mut state = hook.state.lock();
    state.refresh(p, view)?;
    if revision != state.revision {
        return Err(stale());
    }
    state.missed = false;
    match action {
        Action::Map { id } => {
            if !state.maps.iter().any(|m| m.id == id) {
                return Err(stale());
            }
            state.select(id, None);
        }
        Action::NewType { multi } => state.multi = multi,
        Action::Edit { enabled } => {
            if enabled {
                scene::stage(p, view)?;
                state.editing = true;
            } else {
                state.stop();
            }
        }
        Action::Place => {
            scene::stage(p, view)?;
            if state.map().is_none() {
                return Err(invalid());
            }
            state.placing = !state.placing;
            state.editing = true;
        }
        _ => {
            let map = state.map().ok_or_else(invalid)?.clone();
            match action {
                Action::Select { index } => {
                    map.data.as_ref().and_then(|m| m.entries.get(index)).ok_or_else(invalid)?;
                    state.select(map.id, Some(index));
                }
                Action::Create => {
                    if map.data.is_some() {
                        return Err(AppError::conflict("A forbidden region file already exists"));
                    }
                    replace(p, &map, Mfr::default(), "Create forbidden region file")?;
                }
                Action::Frame => {
                    let entry = state.entry().ok_or_else(invalid)?;
                    let (lo, hi) = boxes::footprint(entry);
                    let bounds = BoundingBox::new(lo, hi).transform(&map.root);
                    sb_render::editor::frame(&scene::stage(p, view)?.viewport, bounds);
                }
                Action::InFront | Action::Around => {
                    let entry = if matches!(action, Action::Around) {
                        let b = bounds(p, view, &map).ok_or_else(|| AppError::refused("Select objects with bounds"))?;
                        boxes::from_bounds(b.min, b.max, state.new_type())
                    } else {
                        let camera = scene::stage(p, view)?.viewport.camera();
                        let rect = camera.rect;
                        let screen = Vector2::new(
                            rect.x as f32 + rect.width as f32 * 0.5,
                            rect.y as f32 + rect.height as f32 * 0.5,
                        );
                        let ray = camera.view(&p.shared.get::<Settings>().viewport).ray(screen);
                        from_world(&map, ray.origin + ray.direction.normalize() * 10., state.new_type(), false)?
                    };
                    let i = add(p, &map, entry)?;
                    state.select(map.id, Some(i));
                }
                Action::FitGrid => {
                    let mut data = map.data.as_deref().cloned().ok_or_else(invalid)?;
                    boxes::fit(&mut data);
                    replace(p, &map, data, "Fit grid to forbidden regions")?;
                }
                _ => {
                    let i = state.selected.ok_or_else(invalid)?;
                    let mut data = map.data.as_deref().cloned().ok_or_else(invalid)?;
                    let e = data.entries.get_mut(i).ok_or_else(invalid)?;
                    let mut select = Some(i);
                    let mut name = "Edit forbidden region";
                    match action {
                        Action::Type { multi } => {
                            e.r#type = if multi { EntryType::MULTIPLAY_LIMIT } else { EntryType::SAVE_LIMIT }
                        }
                        Action::Center { point: v } => e.center = point(v)?,
                        Action::Size { point: v } => e.half_extents = (point(v)? * 0.5).max(Vector3::splat(0.005)),
                        Action::Rotate { point: v } => boxes::set_euler(e, point(v)?),
                        Action::Reset => {
                            e.axis_x = Vector3::UNIT_X;
                            e.axis_y = Vector3::UNIT_Y;
                            e.axis_z = Vector3::UNIT_Z;
                        }
                        Action::Duplicate => {
                            let mut copy = e.clone();
                            copy.center += copy.axis_x * (copy.half_extents.x * 2. + 0.5);
                            select = Some(data.entries.len());
                            data.entries.push(copy);
                            name = "Duplicate forbidden region";
                        }
                        Action::Delete => {
                            data.entries.remove(i);
                            select = data.entries.len().checked_sub(1).map(|last| i.min(last));
                            name = "Delete forbidden region";
                        }
                        _ => unreachable!(),
                    }
                    replace(p, &map, data, name)?;
                    state.select(map.id, select);
                }
            }
        }
    }
    state.change();
    let editing = state.editing;
    drop(state);
    if editing {
        capture::take(p, view, TOOL, stop);
    } else {
        capture::release(p, view, TOOL);
    }
    page(p, view)
}
