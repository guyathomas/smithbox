//! Where C# has a mistake and Rust doesn't: that it is still so in C#, and what happens here.

use std::time::Duration;

use sb_contract::*;
use sb_edit::*;
use sb_io::Vector3;
use sb_settings::ViewportSettings;
use sb_viewport::*;
use serde::Deserialize;

use crate::fixture;
use crate::maps::*;
use crate::user::{hold, let_go, User, ALT, PRESS, RELEASE};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Quirks {
    click_after_gizmo: [bool; 2],
    box_after_gizmo: [f32; 2],
    lost_pause: bool,
    window_offset: i32,
    empty_compound: Empty,
    failed_compound: Failed,
    same_value: [i32; 3],
    attach_bone: [(i32, bool); 3],
    colors: Colors,
    cooldown: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Empty {
    undo: Vec<String>,
    redo: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Failed {
    left: Vec<String>,
    undo: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Colors {
    line: Vec<[i32; 4]>,
    filling: Vec<[i32; 4]>,
    line_width: f32,
}

fn csharp() -> Quirks {
    serde_json::from_slice(&std::fs::read(fixture("quirks.json")).unwrap()).unwrap()
}

const RECT: ViewportRect = ViewportRect::new(100, 50, 800, 600);

/// Somebody who dragged a gizmo with Alt held. The box begins in the frame in which the gizmo takes the mouse.
fn after_gizmo() -> User {
    let mut user = User::new("map", RECT);
    user.frame((300.0, 300.0), &[hold(ALT), PRESS]);
    user.is_busy = true;
    user.frame((340.0, 300.0), &[]);
    user.frame((340.0, 300.0), &[RELEASE]);
    user.is_busy = false;
    user.frame((340.0, 300.0), &[let_go(ALT)]);
    user
}

/// C#: the box that began with the gizmo is never let go, so it swallows the next click, or begins where the gizmo was.
#[test]
fn after_a_gizmo_that_was_dragged_with_alt() {
    let csharp = csharp();
    assert_eq!(csharp.click_after_gizmo, [false, true]);
    let mut user = after_gizmo();
    user.frame((600.0, 400.0), &[PRESS]);
    let (_, clicks) = user.frame((600.0, 400.0), &[RELEASE]);
    assert_eq!(clicks.unwrap().pick, Some(PickTargets::All));

    assert_eq!(csharp.box_after_gizmo, [200.0, 250.0]);
    let mut user = after_gizmo();
    user.frame((600.0, 400.0), &[hold(ALT), PRESS]);
    user.frame((650.0, 450.0), &[]);
    let (min, max) = user.boxes.outline(&RECT).unwrap();
    assert_eq!([min.x, min.y, max.x, max.y], [500.0, 350.0, 550.0, 400.0]);
}

/// C#: a pause that a menu asks for is lost when the last one ran out since the viewport's last frame.
#[test]
fn a_pause_right_after_a_pause() {
    let csharp = csharp();
    assert_eq!((csharp.lost_pause, csharp.cooldown), (false, 0.25));
    let mut user = User::new("map", RECT);
    let at = |user: &User, milliseconds| user.now + Duration::from_millis(milliseconds);
    user.clicks.pause(user.now);
    user.clicks.pause(at(&user, 100));
    assert!(user.clicks.is_paused(at(&user, 249)));
    assert!(!user.clicks.is_paused(at(&user, 250)), "the second pause doesn't make the first one longer");
    user.clicks.pause(at(&user, 250));
    assert!(user.clicks.is_paused(at(&user, 499)));
    assert!(!user.clicks.is_paused(at(&user, 500)));
}

/// C#: the image is 3 pixels below the top of its window, and a box counts from the window. So it selects what is 3
/// pixels beside it.
#[test]
fn a_box_selects_what_it_touches_on_the_screen() {
    assert_eq!(csharp().window_offset, -3);
    let image = ViewportRect::new(RECT.x, RECT.y + 3, RECT.width, RECT.height - 3);
    let settings = ViewportSettings::default();
    let mut camera = ViewportCamera::new(image, &settings);
    camera.view_mode = ViewMode::Orthographic;
    camera.transform.position = Vector3::new(0.0, 0.0, -50.0);
    camera.orthographic_size = image.height as f32 / 10.0;
    let view = camera.view(&settings);
    let lowest = image.y as f32 + view.world_to_screen(Vector3::new(0.0, -1.0, 0.0)).0.y.round_ties_even();
    let touches = |distance: i32| {
        let from = (480.0, lowest + distance as f32);
        let found = User::new("map", image).drag(ALT, &[from, (from.0 + 50.0, from.1 + 50.0)]).unwrap();
        let object = (1, BoundingBox::new(-Vector3::ONE, Vector3::ONE), ObjectKind::MapPiece);
        found.find(&view, &settings, [object]).count() == 1
    };
    assert_eq!((-10..=10).filter(|distance| touches(*distance)).max(), Some(0));
}

#[test]
fn colors() {
    let csharp = csharp().colors;
    let bytes = |color: [f32; 4]| color.map(|part| (part * 255.0).round() as i32);
    assert_eq!((csharp.line, csharp.filling), (vec![bytes(BOX_LINE_COLOR)], vec![bytes(BOX_FILL_COLOR)]));
    assert_eq!(csharp.line_width, BOX_LINE_WIDTH);
}

/// C#: a step called "Edit" that does nothing, and what could be redone is gone.
#[test]
fn a_compound_without_actions() {
    let csharp = csharp().empty_compound;
    assert_eq!((csharp.undo, csharp.redo), (vec!["Edit".to_owned()], vec![]));
    with_maps(|project| {
        assert!(viewport_compound(project, None, [None, None]).is_none());
        assert!(viewport_compound(project, Some(Description::new("label")), []).is_none());
    });
}

/// C#: what ran before the failure stays, without a step to undo it.
#[test]
fn a_compound_that_fails() {
    let csharp = csharp().failed_compound;
    assert_eq!((csharp.left, csharp.undo), (vec!["a".to_owned()], vec![]));
    with_maps(|project| {
        let set = |name: &str, object| Some(Box::new(SetValues::new(name, &[(object, 1)])) as Box<dyn Action>);
        project.execute(HISTORY, set("before", 1).unwrap()).unwrap();
        project.undo(HISTORY).unwrap();
        let action = viewport_compound(project, None, [set("a", 0), set("b", 99)]).unwrap();
        assert_eq!(project.execute(HISTORY, action).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(maps(project).values, [0; 9]);
        assert_eq!(names(project), [vec![], vec!["before (done)".to_owned()]]);
    });
}

/// Sets the first number, and reads the old one when it is made, as `PropChangeAction` does.
struct Change {
    old: i32,
    new: i32,
}

impl Action for Change {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        maps(project).values[0] = self.new;
        Ok(Changes::default())
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        maps(project).values[0] = self.old;
        Ok(Changes::default())
    }
    fn describe(&self) -> Description {
        Description::default()
    }
}

/// The value after the step, after its undo and after its redo. The action that reads the old value when it runs finds the
/// one between them.
#[test]
fn a_compound_that_changes_a_value_twice() {
    with_maps(|project| {
        maps(project).values[0] = 1;
        let mut through = |actions: [Box<dyn Action>; 2]| {
            let action = viewport_compound(project, None, actions.map(Some)).unwrap();
            project.execute(HISTORY, action).unwrap();
            let done = maps(project).values[0];
            project.undo(HISTORY).unwrap();
            let undone = maps(project).values[0];
            project.redo(HISTORY).unwrap();
            let redone = maps(project).values[0];
            maps(project).values[0] = 1;
            [done, undone, redone]
        };
        let made_before = [2, 3].map(|new| Box::new(Change { old: 1, new }) as Box<dyn Action>);
        assert_eq!(through(made_before), csharp().same_value);
        let read_later = [2, 3].map(|new| Box::new(SetValues::new("a", &[(0, new)])) as Box<dyn Action>);
        assert_eq!(through(read_later), [3, 1, 3]);
    });
}

/// C#: undo takes the first action back first. The Model Editor gives a dummy the values of the game with two actions,
/// and the second one also changes what the first one did. After undo the dummy no longer follows its bone.
#[test]
fn an_action_that_changes_what_an_earlier_one_did() {
    assert_eq!(csharp().attach_bone, [(5, true), (-1, false), (5, false)]);
    with_maps(|project| {
        let bone_and_follows = |project: &mut Project| (maps(project).values[0], maps(project).values[1] == 1);
        maps(project).values[..2].copy_from_slice(&[5, 1]);
        let actions = [SetValues::new("follows", &[(1, 0)]), SetValues::new("bone", &[(0, -1), (1, 0)])];
        let step = viewport_compound(project, None, actions.map(|action| Some(Box::new(action) as Box<dyn Action>)));
        project.execute(HISTORY, step.unwrap()).unwrap();
        assert_eq!(bone_and_follows(project), (-1, false));
        project.undo(HISTORY).unwrap();
        assert_eq!(bone_and_follows(project), (5, true));
    });
}
