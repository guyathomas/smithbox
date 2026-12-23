//! Somebody with a mouse and a keyboard in front of a viewport.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_io::Vector2;
use sb_settings::Keybinds;
use sb_viewport::*;

pub const CTRL: i32 = 3;
pub const SHIFT: i32 = 1;
pub const ALT: i32 = 5;
const LEFT: i32 = MouseButton::Left as i32;

pub struct User {
    pub input: Input,
    pub now: Instant,
    pub rect: ViewportRect,
    pub boxes: BoxSelection,
    pub clicks: ClickSelection,
    /// A gizmo is dragged.
    pub is_busy: bool,
}

impl User {
    pub fn new(editor: &str, rect: ViewportRect) -> Self {
        Self {
            input: Input::new(Arc::new(Keybinds::default())),
            now: Instant::now(),
            rect,
            boxes: BoxSelection::new(editor),
            clicks: ClickSelection::default(),
            is_busy: false,
        }
    }

    /// The next frame, 16 ms later. What a box found, and what clicks do.
    pub fn frame(&mut self, to: (f32, f32), changes: &[InputChange]) -> (Option<FinishedBox>, Option<Clicks>) {
        self.now += Duration::from_millis(16);
        let pointer = Vector2::new(to.0, to.1);
        self.input.advance(&InputFrame { pointer, changes: changes.to_vec(), ..InputFrame::default() });
        let found = self.boxes.update(&self.input, &self.rect, !self.is_busy, self.now, &mut self.clicks);
        (found, self.clicks.update(&self.input, self.now, &self.boxes).filter(|_| !self.is_busy))
    }

    /// Holds this key and drags with the left button.
    pub fn drag(&mut self, key: i32, path: &[(f32, f32)]) -> Option<FinishedBox> {
        let [from, .., to] = path else { panic!("not a drag") };
        self.frame(*from, &[hold(key), PRESS]);
        for at in &path[1..] {
            self.frame(*at, &[]);
        }
        let (found, _) = self.frame(*to, &[RELEASE]);
        self.frame(*to, &[let_go(key)]);
        found
    }
}

pub const PRESS: InputChange = InputChange::Button { button: LEFT, down: true };
pub const RELEASE: InputChange = InputChange::Button { button: LEFT, down: false };

pub fn hold(key: i32) -> InputChange {
    InputChange::Key { key, down: true }
}

pub fn let_go(key: i32) -> InputChange {
    InputChange::Key { key, down: false }
}
