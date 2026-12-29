//! A transient two-point ruler. The view owns the points, so hiding the
//! tool or rebuilding a scene cannot write anything to the map or undo log.
mod viewport;

use super::*;
use crate::capture;
use std::sync::{atomic::AtomicBool, Arc};

const OWNER: &str = "maptools/ruler";

pub(super) fn register(r: &mut Registry) {
    r.query("map/ruler/page", page);
    r.edit("map/ruler/change", change);
}

fn hook(view: u32) -> String {
    format!("{OWNER}/{view}")
}

#[derive(Default)]
struct Rulers(HashMap<u32, Arc<Session>>);
impl Part for Rulers {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
enum Endpoint {
    Start,
    End,
}

#[derive(Clone, Default)]
struct Session {
    view: u32,
    instance: u32,
    version: u32,
    start: Option<Vector3>,
    end: Option<Vector3>,
    placing: Option<Endpoint>,
    both: bool,
    selected: Option<Endpoint>,
    missed: bool,
    swallow: Arc<AtomicBool>,
}

#[derive(Serialize, TS)]
struct Ruler {
    instance: u32,
    version: u32,
    active: bool,
    start: Option<[f32; 3]>,
    end: Option<[f32; 3]>,
    placing: Option<Endpoint>,
    selected: Option<Endpoint>,
    missed: bool,
    selection: bool,
}

#[derive(Deserialize, TS)]
struct Measurement {
    view: u32,
    instance: u32,
    version: u32,
    action: RulerAction,
}

#[derive(Deserialize, TS)]
enum RulerAction {
    Measure,
    Place(Endpoint),
    Cancel,
    Clear,
    Set(Endpoint, [f32; 3]),
    FromSelection(Endpoint),
    Gizmo(Endpoint),
    Show,
}

fn vector(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}
fn finite(v: Vector3) -> bool {
    vector(v).into_iter().all(f32::is_finite)
}

fn selection(p: &Project, view: u32) -> Result<Option<Vector3>> {
    let maps = p.parts.get::<MapSession>()?;
    let mut sum = Vector3::ZERO;
    let mut count = 0;
    for &id in p.parts.get::<MapViews>()?.get(view)?.objects() {
        let map = maps.map_of(id)?;
        if map.entity(id)?.kind().has_transform() {
            sum += Places::of(p, map).world_matrix(id)?.translation();
            count += 1;
        }
    }
    Ok((count > 0 && finite(sum)).then(|| sum / count as f32))
}

fn instance(p: &Project, view: u32) -> Result<u32> {
    Ok(p.parts.get::<MapViews>()?.get(view)?.instance())
}

fn current(p: &Project, view: u32) -> Option<&Arc<Session>> {
    let item = p.parts.get::<Rulers>().ok()?.0.get(&view)?;
    (instance(p, view).ok()? == item.instance).then_some(item)
}

fn page(p: &Project, view: u32) -> Result<Ruler> {
    let item = current(p, view).map(Arc::as_ref);
    Ok(Ruler {
        instance: instance(p, view)?,
        version: item.map_or(0, |s| s.version),
        active: item.is_some() && capture::current(p, view) == Some(OWNER),
        start: item.and_then(|s| s.start).map(vector),
        end: item.and_then(|s| s.end).map(vector),
        placing: item.and_then(|s| s.placing),
        selected: item.and_then(|s| s.selected),
        missed: item.is_some_and(|s| s.missed),
        selection: selection(p, view)?.is_some(),
    })
}

impl Session {
    fn point(&self, which: Endpoint) -> Option<Vector3> {
        match which {
            Endpoint::Start => self.start,
            Endpoint::End => self.end,
        }
    }
    fn set(&mut self, which: Endpoint, v: Vector3) -> Result<()> {
        if !finite(v) {
            return Err(AppError::invalid("Choose a finite ruler position"));
        }
        match which {
            Endpoint::Start => self.start = Some(v),
            Endpoint::End => self.end = Some(v),
        }
        self.missed = false;
        Ok(())
    }
    fn place(&mut self, which: Endpoint, both: bool) {
        self.placing = Some(which);
        self.both = both;
        self.missed = false;
    }
    fn cancel(&mut self) {
        self.placing = None;
        self.both = false;
        self.missed = false;
    }
    fn picked(&mut self, position: Option<Vector3>) -> Result<()> {
        let Some(which) = self.placing else { return Ok(()) };
        let Some(v) = position else {
            self.missed = true;
            return Ok(());
        };
        self.set(which, v)?;
        if which == Endpoint::Start && self.both {
            self.place(Endpoint::End, false);
        } else {
            self.cancel();
        }
        Ok(())
    }
    fn apply(&mut self, action: RulerAction, selected: Option<Vector3>) -> Result<()> {
        match action {
            RulerAction::Measure => self.place(Endpoint::Start, true),
            RulerAction::Place(which) => self.place(which, false),
            RulerAction::Cancel => self.cancel(),
            RulerAction::Clear => {
                self.cancel();
                self.selected = None;
                self.start = None;
                self.end = None;
            }
            RulerAction::Set(which, [x, y, z]) => self.set(which, Vector3::new(x, y, z))?,
            RulerAction::FromSelection(which) => {
                self.set(which, selected.ok_or_else(|| AppError::refused("Select an object with a position"))?)?
            }
            RulerAction::Gizmo(side) => {
                if self.point(side).is_none() {
                    return Err(AppError::refused("Place the ruler point first"));
                }
                self.selected = (self.selected != Some(side)).then_some(side);
            }
            RulerAction::Show => {}
        }
        Ok(())
    }
}

fn notify(p: &Project, view: u32) {
    p.emit(Event::ViewChanged(ViewChanged { project: p.id, editor: "map".into(), view, change: ViewChange::Filter }));
}

fn stop(p: &mut Project, view: u32) {
    scene::remove_tools(p, view, &hook(view));
    let _ = scene::set_overlay(p, view, OWNER, Overlay::default());
    if let Some(old) = current(p, view) {
        let mut next = old.as_ref().clone();
        next.cancel();
        next.selected = None;
        next.swallow = Default::default();
        next.version = p.new_id();
        p.parts.get_or_default::<Rulers>().0.insert(view, Arc::new(next));
        notify(p, view);
    }
}

fn publish(p: &mut Project, mut next: Session) -> Result<()> {
    let view = next.view;
    next.version = p.new_id();
    if next.start.is_none() && next.end.is_none() && next.placing.is_none() {
        capture::release(p, view, OWNER);
        scene::remove_tools(p, view, &hook(view));
        if scene::stage(p, view).is_ok() {
            scene::set_overlay(p, view, OWNER, Overlay::default())?;
        }
        p.parts.get_or_default::<Rulers>().0.remove(&view);
    } else {
        next.draw(p)?;
        capture::take(p, view, OWNER, stop);
        let active = Arc::new(next);
        scene::set_tools(p, view, &hook(view), active.clone());
        p.parts.get_or_default::<Rulers>().0.insert(view, active);
    }
    notify(p, view);
    Ok(())
}

fn change(p: &mut Project, args: Measurement) -> Result<()> {
    let view = args.view;
    let mut next = current(p, view).map(|s| s.as_ref().clone()).unwrap_or(Session {
        view,
        instance: instance(p, view)?,
        ..Default::default()
    });
    if next.instance != args.instance || next.version != args.version {
        return Err(AppError::refused("The ruler changed. Try again with the current points."));
    }
    let selected = if matches!(args.action, RulerAction::FromSelection(_)) { selection(p, view)? } else { None };
    next.apply(args.action, selected)?;
    publish(p, next)
}

pub(super) fn sync(p: &Project, view: u32) -> Result<()> {
    if capture::current(p, view) == Some(OWNER) {
        if let Some(s) = current(p, view) {
            s.draw(p)?;
        }
    }
    Ok(())
}

#[derive(Serialize, TS)]
pub(super) struct DistanceLabel {
    position: [f32; 3],
    distance: f32,
}

pub(super) fn label(p: &Project, view: u32) -> Option<DistanceLabel> {
    if capture::current(p, view) != Some(OWNER) {
        return None;
    }
    let s = current(p, view)?;
    let (start, end) = (s.start?, s.end?);
    let distance = (end - start).length();
    distance.is_finite().then_some(DistanceLabel { distance, position: vector(start + (end - start) * 0.5) })
}

#[test]
fn measuring_retries_misses_and_cancel_preserves_first_point() {
    use Endpoint::*;
    let mut s = Session::default();
    s.apply(RulerAction::Measure, None).unwrap();
    s.picked(None).unwrap();
    assert!(s.missed && s.both);
    s.picked(Some(Vector3::UNIT_Y)).unwrap();
    assert!(!s.missed);
    assert_eq!(s.placing, Some(End));
    s.apply(RulerAction::Cancel, None).unwrap();
    assert_eq!(s.placing, None);
    assert_eq!(s.start, Some(Vector3::UNIT_Y));
    s.apply(RulerAction::Place(End), None).unwrap();
    s.picked(Some(Vector3::UNIT_X)).unwrap();
    assert_eq!(s.placing, None);
    assert_eq!(s.end, Some(Vector3::UNIT_X));
    s.apply(RulerAction::Gizmo(Start), None).unwrap();
    assert_eq!(s.selected, Some(Start));
    s.apply(RulerAction::Gizmo(Start), None).unwrap();
    assert_eq!(s.selected, None);
    s.apply(RulerAction::Clear, None).unwrap();
    assert_eq!((s.start, s.end), (None, None));
    assert!(s.apply(RulerAction::Gizmo(Start), None).is_err());
    assert!(s.apply(RulerAction::Set(Start, [f32::NAN, 0., 1.]), None).is_err());
    assert!(s.apply(RulerAction::FromSelection(End), None).is_err());
}
