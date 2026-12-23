//! Whole sessions of somebody who selects things: 550 frames each, with everything that is there after each of them.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_io::{Vector2, Vector3};
use sb_settings::{Binding, Keybinds, MousebindId, ViewportSettings};
use sb_viewport::*;
use serde::Deserialize;

use crate::{camera_view, lines, read};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Header {
    editor: String,
    #[serde(default)]
    other_keys: bool,
    frames: usize,
    #[serde(default)]
    mode: usize,
    #[serde(default)]
    is_slicing: bool,
    rect: [i32; 4],
    view: [f32; 16],
    projection: [f32; 16],
    scene: Vec<Object>,
    overlays: Vec<Object>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Object {
    id: u32,
    kind: String,
    #[serde(default)]
    is_there: bool,
    r#box: [f32; 6],
}

/// What happened in a frame, and what C# has after it. The class `Sessions.Frame` says more.
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Frame {
    dt: u64,
    pointer: Option<[f32; 2]>,
    changes: Vec<i32>,
    busy: bool,
    locked: bool,
    switches: Option<[bool; 8]>,
    menu: bool,
    gizmo: bool,
    answer: Option<i64>,

    pick: Option<String>,
    dragging: bool,
    selecting: bool,
    paused: bool,
    outline: Option<[f32; 4]>,
    selected: Option<BTreeSet<u32>>,
}

/// What the frames did, to see that they did something.
#[derive(Debug, Default)]
struct Seen {
    picks: usize,
    picks_of_overlays: usize,
    answers_with_ctrl: usize,
    boxes: [usize; 2],
    added_by_a_box: usize,
    changes: usize,
}

#[test]
fn sessions() {
    let lines = lines("sessions.jsonl");
    let mut lines = lines.iter();
    let (mut count, mut seen) = (0, Seen::default());
    while let Some(line) = lines.next() {
        let header: Header = read(line);
        let frames: Vec<Frame> = lines.by_ref().take(header.frames).map(|line| read(line)).collect();
        assert_eq!(frames.len(), header.frames);
        session(count, &header, &frames, &mut seen);
        count += 1;
    }
    assert_eq!(count, 9);
    let least = seen.picks > 80 && seen.picks_of_overlays > 5 && seen.answers_with_ctrl > 5 && seen.changes > 100;
    assert!(least && seen.boxes.iter().all(|boxes| *boxes > 5) && seen.added_by_a_box > 20, "{seen:?}");
}

fn session(number: usize, header: &Header, frames: &[Frame], seen: &mut Seen) {
    let [x, y, width, height] = header.rect;
    let rect = ViewportRect::new(x, y, width, height);
    let camera = camera_view(header.mode, header.is_slicing, rect, header.view, header.projection);
    let mut input = Input::new(Arc::new(keybinds(header.other_keys)));
    let mut settings = ViewportSettings::default();
    let mut selection = Selection::default();
    let mut boxes = BoxSelection::new(&header.editor);
    let mut clicks = ClickSelection::default();
    let mut frame_of_input = InputFrame::default();
    let mut now = Instant::now();
    let mut is_asked = false;
    let mut answer = None;
    let mut before = BTreeSet::new();
    let mut looks_selected = BTreeSet::new();
    for (index, frame) in frames.iter().enumerate() {
        let at = format!("session {number}, frame {index}");
        now += Duration::from_millis(frame.dt);
        frame_of_input.dt = frame.dt as f32 / 1000.0;
        if let Some([x, y]) = frame.pointer {
            frame_of_input.pointer = Vector2::new(x, y);
        }
        frame_of_input.changes = frame.changes.iter().map(|change| read_change(*change)).collect();
        input.advance(&frame_of_input);
        if let Some(switches) = frame.switches {
            switch(&mut settings, switches);
        }
        if let Some(id) = frame.answer {
            (is_asked, answer) = (false, Some(u32::try_from(id).ok()));
        }

        // The order in a frame of VulkanViewport
        if frame.menu {
            clicks.pause(now);
        }
        let mut changes = Vec::new();
        let is_enabled = settings.Viewport_Enable_Box_Selection && !frame.busy;
        if let Some(found) = boxes.update(&input, &rect, is_enabled, now, &mut clicks) {
            let objects = match found.targets {
                BoxTargets::Scene => &header.scene,
                BoxTargets::Overlays => &header.overlays,
            };
            seen.boxes[usize::from(found.targets == BoxTargets::Overlays)] += 1;
            let objects = objects.iter().filter(|object| object.is_there);
            let objects = objects.map(|object| (object.id, bounds(object.r#box), kind(&object.kind)));
            changes.push(selection.select(found.mode, found.find(&camera, &settings, objects)));
            seen.added_by_a_box += changes.last().map_or(0, |change| change.selected.len());
        }
        if frame.gizmo {
            clicks.pause(now);
        }
        let mut pick = None;
        if !frame.busy && !frame.locked && rect.has_pointer(input.pointer) {
            if let Some(clicks) = clicks.update(&input, now, &boxes) {
                pick = clicks.pick.filter(|_| !is_asked);
                is_asked |= pick.is_some();
                if let Some(found) = answer.take() {
                    seen.answers_with_ctrl += usize::from(clicks.mode == SelectMode::Toggle && found.is_some());
                    changes.push(selection.select(clicks.mode, found));
                }
            }
        }
        seen.picks += usize::from(pick.is_some());
        seen.picks_of_overlays += usize::from(pick == Some(PickTargets::Overlays));

        assert_eq!(pick.map(|pick| format!("{pick:?}")), frame.pick, "{at}: what is asked");
        assert_eq!(boxes.is_selecting(), frame.selecting, "{at}: a box is drawn");
        assert_eq!(clicks.is_paused(now), frame.paused, "{at}: clicks do nothing");
        assert_eq!(boxes.outline(&rect).map(|(min, max)| [min.x, min.y, max.x, max.y]), frame.outline, "{at}");
        assert!(frame.dragging || !frame.selecting);

        for change in &changes {
            // The renderer has to change only what looks different
            assert!(change.selected.iter().all(|id| looks_selected.insert(*id)), "{at}: {change:?}");
            assert!(change.deselected.iter().all(|id| looks_selected.remove(id)), "{at}: {change:?}");
        }
        let selected: BTreeSet<u32> = selection.iter().collect();
        assert_eq!(looks_selected, selected, "{at}: what looks selected");
        assert_eq!(selected.len(), selection.len());
        assert_eq!(&selected, frame.selected.as_ref().unwrap_or(&before), "{at}: what is selected");
        seen.changes += usize::from(selected != before);
        before = selected;
    }
}

/// `Sessions.Bind`
fn keybinds(other_keys: bool) -> Keybinds {
    let mut keybinds = Keybinds::default();
    if other_keys {
        let [left, middle, right] =
            [MouseButton::Left, MouseButton::Middle, MouseButton::Right].map(|button| button as i32);
        let [side, other_side] = [MouseButton::Button1, MouseButton::Button2].map(|button| button as i32);
        let bindings = |all: [(i32, bool, bool, bool); 2]| {
            all.map(|(button, ctrl, shift, alt)| Binding::new(button, ctrl, shift, alt)).to_vec()
        };
        let mouse = &mut keybinds.mouse;
        let start = bindings([(right, false, true, false), (side, false, false, false)]);
        mouse.set(MousebindId::MapEditor_Box_Drag_Start, start);
        let end = bindings([(right, false, false, false), (other_side, true, false, false)]);
        mouse.set(MousebindId::MapEditor_Box_Drag_End, end);
        let picking = bindings([(left, false, false, false), (middle, false, false, true)]);
        mouse.set(MousebindId::Viewport_Picking_Action, picking);
    }
    keybinds
}

fn read_change(change: i32) -> InputChange {
    const BUTTONS: i32 = 65536;
    let down = change % 2 == 1;
    if change < BUTTONS {
        InputChange::Key { key: change / 2, down }
    } else {
        InputChange::Button { button: (change - BUTTONS) / 2, down }
    }
}

fn switch(settings: &mut ViewportSettings, switches: [bool; 8]) {
    [
        settings.Viewport_Enable_Box_Selection,
        settings.Viewport_Enable_Box_Selection_MapPiece,
        settings.Viewport_Enable_Box_Selection_Asset,
        settings.Viewport_Enable_Box_Selection_Enemy,
        settings.Viewport_Enable_Box_Selection_Player,
        settings.Viewport_Enable_Box_Selection_Collision,
        settings.Viewport_Enable_Box_Selection_Region,
        settings.Viewport_Enable_Box_Selection_Light,
    ] = switches;
}

fn bounds([a, b, c, d, e, f]: [f32; 6]) -> BoundingBox {
    BoundingBox::new(Vector3::new(a, b, c), Vector3::new(d, e, f))
}

fn kind(name: &str) -> ObjectKind {
    match name {
        "MapPiece" => ObjectKind::MapPiece,
        "Asset" => ObjectKind::Asset,
        "Enemy" => ObjectKind::Enemy,
        "Player" => ObjectKind::Player,
        "Collision" => ObjectKind::Collision,
        "Region" => ObjectKind::Region,
        "Light" => ObjectKind::Light,
        "Mesh" => ObjectKind::Mesh,
        "Other" => ObjectKind::Other,
        _ => panic!("{name}"),
    }
}
