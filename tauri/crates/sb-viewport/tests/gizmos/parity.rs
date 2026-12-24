use sb_io::{Matrix4x4, Quaternion, Vector3, Vector4};
use sb_settings::{GizmosMode, GizmosOrigin, GizmosSpace, ViewportGridSet, ViewportGridSettings, ViewportSettings};
use sb_viewport::*;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::{is_near, is_same_turn, User};

macro_rules! lines {
    ($name:literal) => {
        lines(include_str!(concat!("../fixtures/gizmos/", $name, ".jsonl")))
    };
}

fn lines<T: DeserializeOwned>(text: &str) -> Vec<T> {
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))).collect()
}

fn vector(words: &[u32]) -> Vector3 {
    let [x, y, z] = *words else { panic!("not a vector") };
    Vector3::new(f32::from_bits(x), f32::from_bits(y), f32::from_bits(z))
}

fn place(words: &[u32]) -> Transform {
    let part = |number: usize| f32::from_bits(words[number]);
    let rotation = Quaternion::new(part(3), part(4), part(5), part(6));
    Transform::new(vector(&words[..3]), rotation, vector(&words[7..]))
}

fn matrix(words: &[u32]) -> Matrix4x4 {
    let part = |number: usize| f32::from_bits(words[number]);
    Matrix4x4::from_rows([0, 4, 8, 12].map(|row| Vector4::new(part(row), part(row + 1), part(row + 2), part(row + 3))))
}

#[track_caller]
fn assert_place(what: &str, ours: &Transform, theirs: &[u32], reach: f32) {
    let theirs = place(theirs);
    let is_same = is_near(ours.position, theirs.position, theirs.position.length().max(reach))
        && is_same_turn(ours.rotation, theirs.rotation)
        && is_near(ours.scale, theirs.scale, theirs.scale.length() * 10.0);
    assert!(is_same, "{what}: {ours:?} {theirs:?}");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TheirHandle {
    name: String,
    drawn: Vec<u32>,
}

#[test]
fn handles_have_the_triangles_of_the_original() {
    let handles: Vec<TheirHandle> = lines!("handles");
    assert_eq!(handles.len(), 12);
    for theirs in handles {
        let (mode, axis) = theirs.name.split_once(' ').unwrap();
        let mode = MODES.iter().find(|(name, _)| *name == mode).unwrap().1;
        let (_, ours) = HandleShape::all(mode).iter().find(|(ours, _)| format!("{ours:?}") == axis).unwrap();
        let points: Vec<_> = theirs.drawn.as_chunks::<3>().0.iter().map(|point| vector(point)).collect();
        // Each of theirs is one of ours, in whatever order, also of the points
        let mut rest = ours.drawn.clone();
        assert_eq!(rest.len() * 3, points.len(), "{}", theirs.name);
        for triangle in points.chunks(3) {
            let is_same = |ours: &[Vector3; 3]| {
                let has = |points: &[Vector3], point: &Vector3| points.iter().any(|other| is_near(*point, *other, 1.0));
                ours.iter().all(|point| has(triangle, point)) && triangle.iter().all(|point| has(ours, point))
            };
            let found = rest.iter().position(is_same).unwrap_or_else(|| panic!("{}: {triangle:?}", theirs.name));
            rest.swap_remove(found);
        }
    }
}

const MODES: [(&str, GizmosMode); 3] =
    [("Translate", GizmosMode::Translate), ("Rotate", GizmosMode::Rotate), ("Scale", GizmosMode::Scale)];

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Session {
    mode: i32,
    size: f32,
    step: f32,
    fov: f32,
    view: String,
    height: f32,
    camera: Vec<u32>,
    place: Vec<u32>,
    can_be_scaled: bool,
    grid: Option<ViewportGridSettings>,
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Frame {
    ray: Vec<u32>,
    held: bool,
    ctrl: bool,
    can_start: bool,
    is_active: bool,
    shown: Option<String>,
    world: Option<Vec<u32>>,
    hovered: Option<String>,
    is_dragging: bool,
    told: Option<Told>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Told {
    from: Vec<u32>,
    to: Vec<u32>,
    mode: String,
    is_over: bool,
}

impl Session {
    /// How many drags it had
    fn play(&self) -> usize {
        let mut user = User::new(ViewportSettings {
            Viewport_Gizmo_Mode: GizmosMode(self.mode),
            Viewport_Gizmo_Size_Distance_Scale: self.size,
            Viewport_Gizmo_Snap_Rotation_Step: self.step,
            Viewport_Camera_FOV: self.fov,
            ..Default::default()
        });
        user.camera.view_mode = ViewMode::ALL.into_iter().find(|mode| format!("{mode:?}") == self.view).unwrap();
        user.camera.orthographic_size = self.height;
        user.camera.transform.position = vector(&self.camera);
        let mut target = GizmoTarget { what: 7, place: place(&self.place), can_be_scaled: self.can_be_scaled };
        let mut gizmo = Gizmo::default();
        let mut drags = 0;
        for (number, theirs) in self.frames.iter().enumerate() {
            user.hold(theirs.held, theirs.ctrl);
            let frame = GizmoFrame {
                is_active: theirs.is_active,
                can_start: theirs.can_start,
                snap_grid: self.grid.as_ref(),
                ..user.frame(Ray::new(vector(&theirs.ray[..3]), vector(&theirs.ray[3..])))
            };
            let told = gizmo.update(&frame, Some(target));
            // A drag along a line that the pointer nearly looks along goes far, and so do its errors
            let reach = 200.0;
            assert_eq!(told.is_some(), theirs.told.is_some(), "frame {number}");
            if let (Some(ours), Some(theirs)) = (&told, &theirs.told) {
                assert_eq!(
                    (format!("{:?}", mode_name(ours.mode)), ours.is_over),
                    (format!("{:?}", theirs.mode), theirs.is_over)
                );
                assert_eq!(ours.what, 7);
                assert_place("from", &ours.from, &theirs.from, reach);
                assert_place(&format!("frame {number}"), &ours.to, &theirs.to, reach);
                if ours.is_over {
                    // From here on without what rounding made of the drag
                    target.place = place(&theirs.to);
                    drags += 1;
                }
            }
            assert_eq!(gizmo.is_dragging(), theirs.is_dragging, "frame {number}");
            let view = gizmo.view();
            assert_eq!(view.map(|view| mode_name(view.mode)), theirs.shown.as_deref(), "frame {number}");
            if let (Some(view), Some(world)) = (view, &theirs.world) {
                let world = matrix(world);
                for (ours, theirs) in view.world.rows().iter().zip(world.rows()) {
                    assert!(is_near(ours.xyz(), theirs.xyz(), reach), "frame {number}: {view:?} {world:?}");
                }
                // They look for a handle once more in the frame that ends a drag
                if !told.is_some_and(|drag| drag.is_over) {
                    let hovered = view.hovered.map(|axis| format!("{axis:?}"));
                    assert_eq!(hovered, theirs.hovered, "frame {number}");
                }
            }
        }
        drags
    }
}

fn mode_name(mode: GizmosMode) -> &'static str {
    MODES.iter().find(|(_, other)| *other == mode).unwrap().0
}

#[test]
fn drags_do_what_they_do_in_the_original() {
    let sessions: Vec<Session> = lines!("sessions");
    let mut drags = 0;
    for (number, session) in sessions.iter().enumerate() {
        let run = std::panic::AssertUnwindSafe(|| session.play());
        match std::panic::catch_unwind(run) {
            Ok(count) => drags += count,
            Err(error) => {
                eprintln!("session {number}, {} {}", session.mode, session.view);
                std::panic::resume_unwind(error);
            }
        }
    }
    assert!(drags > 100, "{drags}");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Selected {
    origin: i32,
    space: i32,
    objects: Vec<Object>,
    selected: Vec<usize>,
    moved: Vec<usize>,
    handles: Option<Vec<u32>>,
    own: Option<Vec<u32>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Object {
    place: Vec<u32>,
    middle: Option<Vec<u32>>,
    parent: i32,
}

#[test]
fn a_selection_has_the_handles_where_the_original_has_them() {
    for theirs in lines!("selections") as Vec<Selected> {
        let choice = GizmoChoice {
            mode: GizmosMode::Translate,
            space: GizmosSpace(theirs.space),
            origin: GizmosOrigin(theirs.origin),
        };
        let own = GizmoChoice { space: GizmosSpace::Local, ..choice };
        for (choice, theirs_place) in [(choice, &theirs.handles), (own, &theirs.own)] {
            let objects = theirs.selected.iter().map(|number| &theirs.objects[*number]);
            let objects = objects.map(|object| (place(&object.place), object.middle.as_deref().map(vector)));
            let ours = selection_place(objects, choice);
            assert_eq!(ours.is_some(), theirs_place.is_some());
            if let (Some(ours), Some(theirs)) = (ours, theirs_place) {
                assert_place("handles", &ours, theirs, 100.0);
            }
        }
        let parent = |number: usize| usize::try_from(theirs.objects[number].parent).ok();
        assert_eq!(without_children(&theirs.selected, parent), theirs.moved);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    what: String,
    kind: usize,
    to: Vec<u32>,
    current: usize,
    is_moving: bool,
    place: Option<Vec<u32>>,
    grids: Vec<GridNow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GridNow {
    display: bool,
    position: Vec<u32>,
    rotation: Vec<u32>,
}

#[test]
fn the_grid_tool_works_as_in_the_original() {
    let read = |v: sb_settings::Vector3| Vector3::new(v.x, v.y, v.z);
    for steps in lines!("tools") as Vec<Vec<Step>> {
        let (mut tool, mut grids) = (GridTool::default(), ViewportGridSet::default());
        for step in steps {
            let kind = GridKind::ALL[step.kind];
            let to = place(&step.to);
            let mut drag = |mode, is_over| {
                tool.drag(&mut grids, &Drag { what: (), mode, from: Transform::default(), to, is_over });
            };
            match step.what.as_str() {
                "translate" => drag(GizmosMode::Translate, false),
                "rotate" => drag(GizmosMode::Rotate, true),
                "scale" => drag(GizmosMode::Scale, false),
                "select" => tool.select(kind),
                "show" => tool.set_visible(&mut grids, kind, true),
                "hide" => tool.set_visible(&mut grids, kind, false),
                "move" => tool.toggle_moving(&mut grids),
                "reset position" => set_grid_place(tool.current().of_mut(&mut grids), Some(Vector3::ZERO), None),
                "reset rotation" => {
                    set_grid_place(tool.current().of_mut(&mut grids), None, Some(&Transform::default()))
                }
                other => panic!("{other}"),
            }
            let what = &step.what;
            assert_eq!((tool.current(), tool.is_moving()), (GridKind::ALL[step.current], step.is_moving), "{what}");
            let ours = tool.moving_place(&grids);
            assert_eq!(ours.is_some(), step.place.is_some(), "{what}");
            if let (Some(ours), Some(theirs)) = (ours, &step.place) {
                assert_place(what, &ours, theirs, 1.0);
            }
            for (kind, theirs) in GridKind::ALL.into_iter().zip(&step.grids) {
                let grid = kind.of(&grids);
                assert_eq!(grid.Display, theirs.display, "{what}");
                assert!(is_near(read(grid.Position), vector(&theirs.position), 1.0), "{what}");
                assert!(is_near(read(grid.Rotation), vector(&theirs.rotation), 180.0), "{what}: {:?}", grid.Rotation);
            }
        }
    }
}
