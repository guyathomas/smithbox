//! A point is in world space until the user places a copy. The second click
//! on the marker confirms. A click elsewhere moves the marker.
use super::*;
use crate::capture;
use sb_contract::{
    event::{ViewChange, ViewChanged},
    Event,
};
use sb_maps::query_core::{Random, RandomSource};
use std::sync::atomic::Ordering;

pub(super) const TOOL: &str = "map-create-at-point";

pub(super) fn key(view: u32) -> String {
    format!("{TOOL}/{view}")
}

pub(super) fn changed(p: &Project, view: u32) {
    p.emit(Event::ViewChanged(ViewChanged { project: p.id, editor: "map".into(), view, change: ViewChange::Filter }));
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
pub(super) struct PointOptions {
    height: f32,
    keep: bool,
    auto_name: bool,
    // None on an axis leaves its existing rotation alone.
    angles: [Option<[f32; 2]>; 3],
}

impl Default for PointOptions {
    fn default() -> Self {
        Self { height: 0., keep: true, auto_name: true, angles: [None; 3] }
    }
}

pub(super) struct Placement {
    pub hook: Arc<input::Hook>,
    pub marker: Option<Vector3>,
    pub revision: u32,
    pub missed: bool,
    pub error: Option<String>,
    last: Option<String>,
    options: PointOptions,
}

#[derive(Serialize, TS)]
pub(super) struct PointStatus {
    pub armed: bool,
    point: Option<[f32; 3]>,
    options: PointOptions,
    missed: bool,
    error: Option<String>,
    last: Option<String>,
    revision: u32,
}

impl Placement {
    pub fn inherit(&mut self, old: &Self) {
        self.options = old.options;
        self.marker = old.marker;
        self.hook.armed.store(old.hook.armed.load(Ordering::Acquire), Ordering::Release);
    }

    pub fn new(view: u32, id: u32) -> Self {
        Self {
            hook: Arc::new(input::Hook::new(view, id)),
            marker: None,
            missed: false,
            error: None,
            last: None,
            revision: 0,
            options: PointOptions::default(),
        }
    }
    pub fn status(&self) -> PointStatus {
        PointStatus {
            armed: self.hook.armed.load(Ordering::Acquire),
            point: self.marker.map(|v| [v.x, v.y, v.z]),
            options: self.options,
            missed: self.missed,
            error: self.error.clone(),
            last: self.last.clone(),
            revision: self.revision,
        }
    }
    fn reset(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.error = None;
        self.missed = false;
    }
}

#[derive(Deserialize, TS)]
pub(super) struct PointRequest {
    target: CreationTarget,
    id: u32,
    revision: u32,
    action: PointCommand,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum PointCommand {
    Configure { options: PointOptions },
    Arm,
    Cancel,
    At { point: [f32; 3] },
    Orb,
    Clear,
    Place,
}

pub(super) fn stop(p: &mut Project, view: u32) {
    capture::release(p, view, TOOL);
    if let Ok(t) = template::get(p, view) {
        let id = t.id;
        t.placement.hook.armed.store(false, Ordering::Release);
        if let Ok(t) = template::current(p, view, id) {
            t.placement.marker = None;
            t.placement.reset();
        }
    }
    draw(p, view);
    changed(p, view);
}

pub(super) fn apply(p: &mut Project, req: PointRequest) -> Result<()> {
    let PointRequest { target, id, revision, action } = req;
    let view = target.view;
    target.check(p)?;
    let t = template::get(p, view)?;
    if t.target.map != target.map || t.id != id || t.placement.revision != revision {
        return Err(stale());
    }
    match action {
        PointCommand::Configure { options } => {
            if !options.height.is_finite()
                || options
                    .angles
                    .iter()
                    .flatten()
                    .any(|[a, b]| !a.is_finite() || !b.is_finite() || !(b - a).is_finite())
            {
                return Err(AppError::invalid("Use finite offsets and rotation ranges"));
            }
            let state = &mut template::current(p, view, id)?.placement;
            state.options = options;
            state.reset();
        }
        PointCommand::Arm => {
            capture::take(p, view, TOOL, stop);
            let state = &mut template::current(p, view, id)?.placement;
            state.reset();
            state.hook.armed.store(true, Ordering::Release);
        }
        PointCommand::Cancel => {
            stop(p, view);
            return Ok(());
        }
        PointCommand::At { point: [x, y, z] } => return mark(p, view, id, Some(Vector3::new(x, y, z))),
        PointCommand::Orb => return mark(p, view, id, Some(target.origin(p)?)),
        PointCommand::Clear => {
            let state = &mut template::current(p, view, id)?.placement;
            state.marker = None;
            state.reset();
        }
        PointCommand::Place => return place(p, target, id),
    }
    draw(p, view);
    changed(p, view);
    Ok(())
}

pub(super) fn mark(p: &mut Project, view: u32, id: u32, point: Option<Vector3>) -> Result<()> {
    let state = &mut template::current(p, view, id)?.placement;
    let marker = point.map(check_position).transpose()?;
    state.reset();
    state.missed = marker.is_none();
    state.last = None;
    if marker.is_some() {
        state.marker = marker;
    }
    draw(p, view);
    changed(p, view);
    Ok(())
}

pub(super) fn draw(p: &Project, view: u32) {
    if scene::stage(p, view).is_err() {
        return;
    }
    let mut overlay = scene::Overlay::default();
    if let Ok(t) = template::get(p, view) {
        if let Some(at) = t.placement.marker {
            let top = at + Vector3::new(0., t.placement.options.height, 0.);
            let color = [255, 209, 87, 255];
            for axis in [Vector3::new(0.25, 0., 0.), Vector3::new(0., 0.25, 0.), Vector3::new(0., 0., 0.25)] {
                overlay.front_lines.push((at - axis, at + axis, color));
            }
            if top != at && check_position(top).is_ok() {
                overlay.front_lines.push((at, top, [255, 246, 195, 240]));
                overlay.labels.push((top, t.class.clone()));
            }
        }
    }
    let _ = scene::set_overlay(p, view, TOOL, overlay);
}

fn wrap(degrees: f32) -> f32 {
    let angle = (degrees + 180.) % 360.;
    (if angle < 0. { angle + 360. } else { angle }) - 180.
}

fn rotate(entry: &mut dyn MapEntry, options: PointOptions, rng: &mut impl RandomSource) -> Result<()> {
    if options.angles.iter().all(Option::is_none) {
        return Ok(());
    }
    let Ok(Value::Vector3(mut rotation)) = sb_fields::get(entry, "Rotation") else { return Ok(()) };
    for (axis, range) in [&mut rotation.x, &mut rotation.y, &mut rotation.z].into_iter().zip(options.angles) {
        if let Some([a, b]) = range {
            let rolled = a + (rng.next_f64() as f32) * (b - a);
            *axis = wrap(*axis + rolled);
        }
    }
    sb_fields::set(entry, "Rotation", check_position(rotation)?.into())?;
    Ok(())
}

fn assign_name(entry: &mut dyn MapEntry, kind: EntityKind, class: &str, map: &OpenMap) -> Result<()> {
    let mut used = names(map);
    if kind == EntityKind::Part {
        let model = sb_fields::get(entry, "ModelName").ok();
        let model = model.as_ref().and_then(Value::as_str).filter(|name| !name.is_empty()).unwrap_or(class);
        return part_name(entry, model, &mut PartNumbers::of(map, &HashSet::new()), &mut used);
    }
    let base = if entry.name().is_empty() { class } else { entry.name() };
    let name = (0u32..)
        .map(|suffix| format!("{base}_{suffix:04}"))
        .find(|name| !used.contains(&to_lower_invariant(name)))
        .ok_or_else(stale)?;
    sb_fields::set(entry, "Name", name.into())?;
    Ok(())
}

pub(super) fn place(p: &mut Project, target: CreationTarget, id: u32) -> Result<()> {
    p.take_back()?;
    let view = target.view;
    let t = template::get(p, view)?;
    if t.id != id || t.target.map != target.map {
        return Err(stale());
    }
    let map = target.check(p)?;
    let point = t.placement.marker.ok_or_else(|| AppError::invalid("Pick a point before placing a copy"))?;
    let options = t.placement.options;
    let world = check_position(point + Vector3::new(0., options.height, 0.))?;
    let local = check_position(world.transform(&target.inverse(p, map)?))?;
    let mut copy = t.entry.copy_entry();
    let entry = writable(&mut copy)?;
    sb_fields::set(entry, "Position", local.into())?;
    rotate(entry, options, &mut Random::new())?;
    if options.auto_name {
        assign_name(entry, t.kind, &t.class, map)?;
    }
    let name = entry.name().to_owned();
    let kind = t.kind;
    insert(p, target, vec![object(kind, copy)], format!("Place {name}"))?;
    let state = &mut template::current(p, view, id)?.placement;
    state.marker = None;
    state.reset();
    state.last = Some(name);
    if !options.keep {
        state.hook.armed.store(false, Ordering::Release);
        capture::release(p, view, TOOL);
    }
    draw(p, view);
    changed(p, view);
    Ok(())
}

#[test]
fn rotations_wrap_as_in_csharp() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/create/placement.json")).unwrap();
    for item in data["turns"].as_array().unwrap() {
        assert_eq!(wrap(item["degrees"].as_f64().unwrap() as f32), item["angle"].as_f64().unwrap() as f32);
    }
}
