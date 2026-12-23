//! What a drag with the default keys does, step by step. The sessions have the rest.

use sb_settings::{KeybindId, Keybinds};
use sb_viewport::*;

use crate::user::*;

const RECT: ViewportRect = ViewportRect::new(10, 20, 800, 600);

/// With the default keys Alt and the left button begin a box, and the left button ends it. So Alt counts as a key for
/// adding too, unless it is let go first.
#[test]
fn a_box_adds_unless_alt_is_let_go_first() {
    let mut user = User::new("map", RECT);
    assert_eq!(user.drag(ALT, &[(100.0, 100.0), (200.0, 150.0)]).unwrap().mode, SelectMode::Add);

    let mut let_go_first = |keys: &[InputChange]| {
        user.frame((100.0, 100.0), &[hold(ALT), PRESS]);
        user.frame((200.0, 150.0), &[]);
        user.frame((300.0, 300.0), keys);
        let (min, max) = user.boxes.outline(&RECT).unwrap();
        assert_eq!([min.x, min.y, max.x, max.y], [90.0, 80.0, 190.0, 130.0], "it stays as it is without its key");
        user.frame((300.0, 300.0), &[RELEASE]).0.unwrap().mode
    };
    assert_eq!(let_go_first(&[let_go(ALT)]), SelectMode::Replace);
    assert_eq!(let_go_first(&[let_go(ALT), hold(SHIFT)]), SelectMode::Add);
    assert_eq!(let_go_first(&[let_go(SHIFT), let_go(ALT), hold(CTRL)]), SelectMode::Replace, "Ctrl doesn't toggle");
}

#[test]
fn five_pixels_are_no_box() {
    let mut user = User::new("map", RECT);
    assert_eq!(user.drag(ALT, &[(100.0, 100.0), (103.0, 104.0)]), None);
    assert!(user.clicks.is_paused(user.now), "it is no click either");
    assert!(user.drag(ALT, &[(100.0, 100.0), (103.0, 104.1)]).is_some());
    assert!(user.drag(ALT, &[(100.0, 100.0), (105_f32.next_up(), 100.0)]).is_some());
    // Back where it began it is still a box
    assert!(user.drag(ALT, &[(100.0, 100.0), (200.0, 104.0), (100.0, 100.0)]).is_some());
}

#[test]
fn clicks_wait_until_the_box_is_over() {
    let mut user = User::new("map", RECT);
    user.frame((100.0, 100.0), &[hold(ALT), PRESS]);
    let (_, clicks) = user.frame((200.0, 150.0), &[]);
    assert_eq!((clicks, user.boxes.is_selecting()), (None, true));
    let (found, clicks) = user.frame((200.0, 150.0), &[RELEASE]);
    assert_eq!((found.is_some(), clicks), (true, None), "the button that ends the box isn't a click");
    for _ in 0..15 {
        assert_eq!(user.frame((200.0, 150.0), &[]).1, None);
    }
    let modes = [(CTRL, SelectMode::Toggle), (SHIFT, SelectMode::Add)];
    user.frame((200.0, 150.0), &[let_go(ALT)]);
    for (key, mode) in modes {
        let (_, clicks) = user.frame((200.0, 150.0), &[hold(key)]);
        assert_eq!(clicks, Some(Clicks { pick: None, mode }));
        user.frame((200.0, 150.0), &[let_go(key)]);
    }
    user.frame((200.0, 150.0), &[hold(SHIFT), hold(CTRL)]);
    let (_, clicks) = user.frame((200.0, 150.0), &[]);
    assert_eq!(clicks.unwrap().mode, SelectMode::Toggle, "Ctrl comes first");
}

/// The queue that a box searches, in each editor. The key for the overlays is Ctrl+Z.
#[test]
fn what_a_box_searches() {
    let z = Keybinds::default().keys.get(KeybindId::ModelEditor_Select_Primitives_Only)[0].key;
    let search = |editor: &str, keys: &[InputChange]| {
        let mut user = User::new(editor, RECT);
        user.frame((50.0, 50.0), keys);
        user.drag(ALT, &[(100.0, 100.0), (200.0, 150.0)]).map(|found| found.targets)
    };
    let overlay_keys = [hold(CTRL), hold(z)];
    for editor in ["model", "tae"] {
        assert_eq!(search(editor, &[]), Some(BoxTargets::Scene));
        assert_eq!(search(editor, &overlay_keys), Some(BoxTargets::Overlays));
    }
    assert_eq!(search("map", &overlay_keys), Some(BoxTargets::Scene));
    assert_eq!(search("gparam", &[]), None);
}
