//! Interactions that need a live presenter for camera and pointer events.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use sb_render::presenter::protocol::{FrameRequest, InputEvent, Modifiers};
use sb_render::presenter::{Connection, FramePresenter, Viewports};
use sb_render::viewport_host::ViewportHandle;
use sb_viewport::ViewMode;

use super::*;

#[derive(Default)]
struct Pictures(AtomicU32);
impl FramePresenter for Pictures {
    fn present(&self, _: &[u8], _: &[u8]) -> std::io::Result<()> {
        self.0.fetch_add(1, Relaxed);
        Ok(())
    }
    fn stop(&self) {}
}

struct Panel<'a> {
    world: &'a World,
    id: ViewportId,
    handle: ViewportHandle,
    connection: Connection,
    input: AtomicU32,
}

impl Drop for Panel<'_> {
    fn drop(&mut self) {
        self.connection.close();
        let _ = self.world.host.edit_project(self.world.id, |p| editor::release(p, self.id));
    }
}

fn wait_for_frame(what: &str, mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(180);
    while !ready() {
        assert!(Instant::now() < end, "The viewport timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

impl<'a> Panel<'a> {
    fn open(world: &'a World) -> Self {
        let id = serde_json::from_value(world.call("map/viewport/open", json!({"view":0})).unwrap()).unwrap();
        let handle = read(world, |p| editor::state::<Scene>(p, id).unwrap().stage.viewport.clone());
        let pictures = Arc::new(Pictures::default());
        let connection = world.host.shared.get::<Viewports>().get(id).unwrap().connect(pictures.clone());
        let panel = Self { world, id, handle, connection, input: AtomicU32::new(0) };
        panel.sync();
        panel.send(vec![]);
        wait_for_frame("the first picture", || pictures.0.load(Relaxed) > 0);
        panel
    }
    fn sync(&self) {
        self.world.call("map/viewport/sync", json!({"viewport":self.id,"reload":false})).unwrap();
    }
    fn orb(&self) -> Option<Vector3> {
        let scene = read(self.world, |p| editor::state::<Scene>(p, self.id).unwrap());
        let held = scene.placement_orb.lock();
        let look = held.as_ref()?.look();
        assert!(look.visible && !look.can_be_clicked);
        assert!(look.filter == RenderFilter::Editor);
        Some(look.world.translation())
    }
    fn send(&self, events: Vec<InputEvent>) {
        let count = events.len() as u32;
        let input = self.input.fetch_add(count, Relaxed) + count;
        assert!(self.connection.request(FrameRequest { size: [200, 200], pictures: 100_000, events, input }));
    }
    fn looking_at(&self, point: Vector3) {
        wait_for_frame("the requested camera position", || {
            let camera = self.handle.camera().transform;
            let to = point - camera.position;
            (to.normalize() - Vector3::UNIT_Z.rotate(camera.rotation)).length() < 0.02 && to.length() < 60.0
        });
    }
}

#[test]
fn an_explicit_map_link_frames_once_and_only_in_the_focused_canvas() {
    let Some(gpu) = gpu() else { return };
    let (world, map) = with_card(&gpu);
    world.host.shared.update(|s: &mut Settings| {
        s.viewport.Viewport_Frame_Offset = sb_settings::Vector3 { x: 0.0, y: 0.0, z: 0.0 };
    });
    let panel = Panel::open(&world);
    let other = Panel::open(&world);
    world.call("map/viewport/focus", json!(panel.id)).unwrap();
    let first = object(&world, map, "o000100_0000");
    read(&world, |p| crate::scene::frame(p, 0, map, &[first]).unwrap());
    panel.looking_at(x(20.0) + MIDDLE);
    let jump = || edit(&world, |p| session::navigate(p, &["select", MAP, "Place", "Region"]));
    jump();
    other.sync();
    assert!(read(&world, |p| p.parts.get::<MapViews>().unwrap().needs_frame(0).is_some()));
    panel.sync();
    panel.looking_at(x(50.0));
    assert!(read(&world, |p| p.parts.get::<MapViews>().unwrap().needs_frame(0).is_none()));
    read(&world, |p| crate::scene::frame(p, 0, map, &[first]).unwrap());
    panel.looking_at(x(20.0) + MIDDLE);
    panel.sync();
    // A click supersedes another link before the viewport sync gets it.
    jump();
    edit(&world, |p| session::select(p, 0, &[first], sb_contract::list::SelectMode::Replace));
    assert!(read(&world, |p| p.parts.get::<MapViews>().unwrap().needs_frame(0).is_none()));
    panel.sync();
    panel.looking_at(x(20.0) + MIDDLE);
}

#[test]
fn the_camera_frames_selected_and_visible_objects() {
    let Some(gpu) = gpu() else { return };
    let (world, map) = with_card(&gpu);
    world.host.shared.update(|s: &mut Settings| {
        s.viewport.Viewport_Frame_Offset = sb_settings::Vector3 { x: 0.0, y: 0.0, z: 0.0 };
        s.map_editor.PlacementOrb_Distance = 7.0;
        s.map_editor.MapEditor_MapContentList_Show_Hidden_Selection = false;
    });
    let [piece, first, region] = ["m000100", "o000100_0000", "Place"].map(|name| object(&world, map, name));
    let panel = Panel::open(&world);
    read(&world, |p| crate::scene::frame(p, 0, map, &[first]).unwrap());
    panel.looking_at(x(20.0) + MIDDLE);

    edit(&world, |p| session::select(p, 0, &[region], sb_contract::list::SelectMode::Replace));
    panel.sync();
    world.call("map/viewport/frame", json!({"viewport":panel.id,"scope":"Selection"})).unwrap();
    panel.looking_at(x(50.0));
    read(&world, |p| crate::scene::frame(p, 0, map, &[piece, first]).unwrap());
    panel.looking_at(x(15.0) + MIDDLE);
    let position = read(&world, |p| crate::scene::placement(p, 0).unwrap());
    let camera = panel.handle.camera().transform;
    close_to(position, camera.position + Vector3::UNIT_Z.rotate(camera.rotation) * 7.0);

    let show = |object: Option<u32>, visible: bool| {
        world
            .call("map/contents/set-visible", json!({"view":0,"object":object,"sameType":false,"visible":visible}))
            .unwrap();
    };
    show(None, false);
    show(Some(piece), true);
    panel.sync();
    world.call("map/viewport/frame", json!({"viewport":panel.id,"scope":"All"})).unwrap();
    panel.looking_at(x(10.0) + MIDDLE);
}

#[test]
fn a_click_in_one_panel_selects_an_object_without_moving_the_other_camera() {
    let Some(gpu) = gpu() else { return };
    let (world, map) = with_card(&gpu);
    world
        .host
        .shared
        .update(|s: &mut Settings| s.viewport.Viewport_Frame_Offset = sb_settings::Vector3 { x: 0.0, y: 0.0, z: 0.0 });
    let first = object(&world, map, "o000100_0000");
    edit(&world, |p| session::select(p, 0, &[], sb_contract::list::SelectMode::Replace));
    let one = Panel::open(&world);
    read(&world, |p| crate::scene::frame(p, 0, map, &[first]).unwrap());
    one.looking_at(x(20.0) + MIDDLE);
    world.call("map/viewport/focus", json!(one.id)).unwrap();
    let original = read(&world, |p| crate::scene::placement(p, 0).unwrap());
    assert_eq!(one.orb(), None);
    world.host.shared.update(|s: &mut Settings| s.map_editor.DisplayPlacementOrb = true);
    world.host.emit(Event::SettingsChanged(SettingsChanged { keys: vec!["DisplayPlacementOrb".to_owned()] }));
    wait_for_frame("the placement orb", || one.orb().is_some());
    close_to(one.orb().unwrap(), original);
    let two = Panel::open(&world);
    world.call("map/viewport/look-as", json!({"viewport":two.id,"other":one.id,"view":"Top"})).unwrap();
    wait_for_frame("the top view", || {
        let camera = two.handle.camera();
        camera.view_mode == ViewMode::Orthographic
            && Vector3::UNIT_Z.rotate(camera.transform.rotation).distance(-Vector3::UNIT_Y) < 1e-3
    });
    assert_eq!(one.handle.camera().view_mode, ViewMode::Perspective);
    let camera = two.handle.camera();
    close_to(camera.transform.position - Vector3::UNIT_Y * camera.focus_distance, x(20.0) + MIDDLE);
    close_to(read(&world, |p| crate::scene::placement(p, 0).unwrap()), original);
    world.call("map/viewport/focus", json!(two.id)).unwrap();
    let distance = world.host.shared.get::<Settings>().map_editor.PlacementOrb_Distance;
    let top = read(&world, |p| crate::scene::placement(p, 0).unwrap());
    close_to(top, camera.transform.position - Vector3::UNIT_Y * distance);
    wait_for_frame("the orb in the top view alone", || two.orb().is_some() && one.orb().is_none());
    close_to(two.orb().unwrap(), top);
    world.host.shared.update(|s: &mut Settings| s.map_editor.PlacementOrb_Distance = distance + 2.0);
    world.host.emit(Event::SettingsChanged(SettingsChanged { keys: vec!["PlacementOrb_Distance".to_owned()] }));
    wait_for_frame("the new orb distance", || two.orb().is_some_and(|at| at.distance(top) > 1.0));
    close_to(two.orb().unwrap(), top - Vector3::UNIT_Y * 2.0);
    world.call("map/viewport/focus", json!(one.id)).unwrap();
    wait_for_frame("the orb back on the original camera", || one.orb().is_some() && two.orb().is_none());
    assert!(selection(&world).is_empty());
    wait_for_frame("a click on the first object's mesh", || {
        let settings = world.host.shared.get::<Settings>();
        let place = x(20.0) + Vector3::new(0.5, 0.5, 0.0);
        let (at, _) = one.handle.camera().view(&settings.viewport).world_to_screen(place);
        let (button, at, modifiers) = (0, [at.x, at.y], Modifiers { ctrl: false, shift: false, alt: false });
        one.send(vec![InputEvent::Down { button, at, modifiers }, InputEvent::Up { button, at, modifiers }]);
        selection(&world) == [first]
    });
    drop(two);
    world.host.shared.update(|s: &mut Settings| s.map_editor.DisplayPlacementOrb = false);
    world.host.emit(Event::SettingsChanged(SettingsChanged { keys: vec!["DisplayPlacementOrb".to_owned()] }));
    wait_for_frame("the hidden placement orb", || one.orb().is_none());
    assert!(one.handle.is_open());
    assert!(world.call("map/viewport/open", json!({"view":5})).is_err());
}

#[test]
fn detached_captures_leave_a_recovered_take_for_the_next_interactive_panel() {
    let Some(gpu) = gpu() else { return };
    let (world, _) = with_card(&gpu);
    let open_panel =
        || serde_json::from_value::<ViewportId>(world.call("map/viewport/open", json!({"view":0})).unwrap()).unwrap();
    let old = open_panel();
    world.call("preview/clips/start", json!(old)).unwrap();
    edit(&world, |project| {
        ed_preview::clips::preserve_recording(project, old);
        editor::release(project, old)
    });
    let capture = open_capture(&TaskContext::detached(&world.host, Some(world.id)), 0).unwrap();
    let replacement = open_panel();
    assert_eq!(world.call("preview/clips/status", json!(replacement)).unwrap()["mode"], "Unsaved");
    let other = open_panel();
    assert_eq!(world.call("preview/clips/status", json!(other)).unwrap()["mode"], "Idle");
    for id in [capture, replacement, other] {
        edit(&world, |p| editor::release(p, id));
    }
}

#[test]
fn overlapping_panels_leave_the_live_stage_available_and_close_with_the_view() {
    let Some(gpu) = gpu() else { return };
    let (world, _) = with_card(&gpu);
    let view = edit(&world, MapViews::open);
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let first = open_capture(&cx, view).unwrap();
    let second = open_capture(&cx, view).unwrap();
    let active = || read(&world, |p| crate::scene::stage(p, view).ok().and_then(|s| s.viewport.id()));
    assert_eq!(active(), Some(second));
    world.call("map/viewport/focus", json!(first)).unwrap();
    assert_eq!(active(), Some(first));
    assert_eq!(read(&world, |p| editor::lookup(p, EDITOR, view).unwrap()), first);
    world.call("map/viewport/focus", json!(second)).unwrap();
    assert_eq!(active(), Some(second));
    let separate = open_capture(&cx, 0).unwrap();
    assert!(world.call("map/viewport/look-as", json!({"viewport":first,"other":separate,"view":"Top"})).is_err());
    edit(&world, |p| editor::release(p, separate));
    // A worker can still own the scene after its panel has been released.
    let finishing = read(&world, |p| editor::state::<Scene>(p, second).unwrap());
    edit(&world, |p| editor::release(p, second));
    assert_eq!(active(), Some(first));
    assert_eq!(read(&world, |p| editor::lookup(p, EDITOR, view).unwrap()), first);
    assert!(world.call("map/viewport/focus", json!(second)).is_err());
    drop(finishing);
    let third = open_capture(&cx, view).unwrap();
    edit(&world, |p| MapViews::close(p, view));
    assert_eq!(edit(&world, MapViews::open), view);
    assert_eq!(active(), None);
    read(&world, |p| {
        for id in [first, second, third] {
            assert!(editor::state::<Scene>(p, id).is_err());
        }
    });
}
