//! From what the page sends to the frames of input that the camera and the tools ask

use sb_io::Vector2;
use sb_settings::keybinds::key_from_code;
use sb_viewport::{InputChange, InputFrame};

use crate::presenter::protocol::{InputEvent, Modifiers};

/// Beside every canvas
const NOWHERE: Vector2 = Vector2::new(-1.0, -1.0);
/// The left and right key of each modifier, as numbers of `sb_settings::keybinds`
const SHIFT: [i32; 2] = [1, 2];
const CTRL: [i32; 2] = [3, 4];
const ALT: [i32; 2] = [5, 6];

/// One frame of input
#[derive(Debug, Clone, Default)]
pub struct Step {
    /// Its `dt` is for the host to set
    pub frame: InputFrame,
    /// Whether the canvas has the keyboard
    pub has_focus: bool,
    /// Everything is let go, see [`Input::release_all`](sb_viewport::Input::release_all). `frame` is empty then.
    pub releases: bool,
}

/// Reads the events of a page.
///
/// They come in batches, which take longer when the pictures do. [`Input`](sb_viewport::Input) only knows what is held at the
/// end of a frame, so a click within one batch would be lost: it becomes two frames, one with the button down and one with it up.
#[derive(Debug, Default)]
pub struct InputReader {
    pointer: Option<Vector2>,
    has_focus: bool,
    keys: Vec<i32>,
}

impl InputReader {
    /// At least one step, also without events
    pub fn read(&mut self, events: &[InputEvent]) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut now = self.step();
        for event in events {
            self.take(event, &mut now, &mut steps);
        }
        steps.push(now);
        steps
    }

    fn step(&self) -> Step {
        let frame = InputFrame { pointer: self.pointer.unwrap_or(NOWHERE), ..Default::default() };
        Step { frame, has_focus: self.has_focus, releases: false }
    }

    fn take(&mut self, event: &InputEvent, now: &mut Step, steps: &mut Vec<Step>) {
        match event {
            InputEvent::Down { button, at, modifiers } => {
                // The page gives the canvas the keyboard with it
                self.has_focus = true;
                now.has_focus = true;
                self.hold(modifiers, now, steps);
                self.end_after_button(now, steps);
                self.point(*at, now);
                self.change(InputChange::Button { button: i32::from(*button), down: true }, now, steps);
            }
            InputEvent::Up { button, at, modifiers } => {
                self.hold(modifiers, now, steps);
                self.end_after_button(now, steps);
                self.point(*at, now);
                self.change(InputChange::Button { button: i32::from(*button), down: false }, now, steps);
            }
            InputEvent::Move { at, by, modifiers } => {
                self.hold(modifiers, now, steps);
                self.end_after_button(now, steps);
                self.point(*at, now);
                now.frame.motion += Vector2::new(by[0], by[1]);
            }
            InputEvent::Wheel { steps: turned, at, modifiers } => {
                self.hold(modifiers, now, steps);
                self.end_after_button(now, steps);
                self.point(*at, now);
                now.frame.wheel += turned;
            }
            InputEvent::Leave => {
                self.end_after_button(now, steps);
                self.pointer = None;
                now.frame.pointer = NOWHERE;
            }
            InputEvent::KeyDown { code, modifiers } => {
                self.has_focus = true;
                now.has_focus = true;
                self.hold(modifiers, now, steps);
                self.key(code, true, now, steps);
            }
            InputEvent::KeyUp { code, modifiers } => {
                self.hold(modifiers, now, steps);
                self.key(code, false, now, steps);
            }
            InputEvent::Blur => {
                self.has_focus = false;
                self.keys.clear();
                let before = std::mem::replace(now, self.step());
                steps.extend([before, Step { releases: true, ..self.step() }]);
            }
        }
    }

    fn point(&mut self, [x, y]: [f32; 2], now: &mut Step) {
        let at = Vector2::new(x, y);
        self.pointer = Some(at);
        now.frame.pointer = at;
    }

    /// A button goes down and up where the pointer is then, not where it is at the end of the batch
    fn end_after_button(&self, now: &mut Step, steps: &mut Vec<Step>) {
        if now.frame.changes.iter().any(|change| matches!(change, InputChange::Button { .. })) {
            steps.push(std::mem::replace(now, self.step()));
        }
    }

    /// The page says with each event which modifiers are held. The canvas isn't told of a key that went down before it had the
    /// keyboard, and on macOS another key may count as one.
    fn hold(&mut self, modifiers: &Modifiers, now: &mut Step, steps: &mut Vec<Step>) {
        for (is_held, keys) in [(modifiers.shift, SHIFT), (modifiers.ctrl, CTRL), (modifiers.alt, ALT)] {
            let down: Vec<i32> = keys.into_iter().filter(|key| self.keys.contains(key)).collect();
            if is_held && down.is_empty() {
                self.press(keys[0], true, now, steps);
            } else if !is_held {
                down.into_iter().for_each(|key| self.press(key, false, now, steps));
            }
        }
    }

    fn key(&mut self, code: &str, down: bool, now: &mut Step, steps: &mut Vec<Step>) {
        // Keys that no shortcut can have don't matter
        if let Some(key) = key_from_code(code) {
            self.press(key, down, now, steps);
        }
    }

    fn press(&mut self, key: i32, down: bool, now: &mut Step, steps: &mut Vec<Step>) {
        if self.keys.contains(&key) == down {
            return;
        }
        if down {
            self.keys.push(key);
        } else {
            self.keys.retain(|held| *held != key);
        }
        self.change(InputChange::Key { key, down }, now, steps);
    }

    fn change(&self, change: InputChange, now: &mut Step, steps: &mut Vec<Step>) {
        let is_same = |other: &InputChange| match (*other, change) {
            (InputChange::Key { key: a, .. }, InputChange::Key { key: b, .. }) => a == b,
            (InputChange::Button { button: a, .. }, InputChange::Button { button: b, .. }) => a == b,
            _ => false,
        };
        if now.frame.changes.iter().any(is_same) {
            steps.push(std::mem::replace(now, self.step()));
        }
        now.frame.changes.push(change);
    }
}

#[cfg(test)]
mod tests {
    use sb_settings::{KeybindId, Keybinds, MousebindId};
    use sb_viewport::{Input, MouseButton};

    use super::*;

    const NONE: Modifiers = Modifiers { ctrl: false, shift: false, alt: false };

    fn down(button: u8, at: [f32; 2]) -> InputEvent {
        InputEvent::Down { button, at, modifiers: NONE }
    }

    fn up(button: u8, at: [f32; 2]) -> InputEvent {
        InputEvent::Up { button, at, modifiers: NONE }
    }

    fn to(at: [f32; 2], by: [f32; 2], modifiers: Modifiers) -> InputEvent {
        InputEvent::Move { at, by, modifiers }
    }

    fn key(code: &str, is_down: bool, modifiers: Modifiers) -> InputEvent {
        let code = code.to_owned();
        if is_down {
            InputEvent::KeyDown { code, modifiers }
        } else {
            InputEvent::KeyUp { code, modifiers }
        }
    }

    #[test]
    fn a_click_in_one_batch_is_seen() {
        let mut input = Input::new(Keybinds::default().into());
        let picks = MousebindId::Viewport_Picking_Action;
        let steps = InputReader::default().read(&[
            to([3.0, 4.0], [3.0, 4.0], NONE),
            down(0, [5.0, 6.0]),
            up(0, [5.0, 6.0]),
            to([9.0, 9.0], [4.0, 3.0], NONE),
        ]);
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].frame.motion, Vector2::new(3.0, 4.0));
        input.advance(&steps[0].frame);
        assert!(input.is_button_down(MouseButton::Left) && input.pointer == Vector2::new(5.0, 6.0));
        input.advance(&steps[1].frame);
        assert!(input.is_mouse_released(picks) && input.pointer == Vector2::new(5.0, 6.0));
        input.advance(&steps[2].frame);
        assert!(!input.is_mouse_released(picks) && input.pointer == Vector2::new(9.0, 9.0));
        assert_eq!(input.motion, Vector2::new(4.0, 3.0));
    }

    #[test]
    fn a_key_that_is_tapped_is_seen_and_held_modifiers_are_known() {
        let mut input = Input::new(Keybinds::default().into());
        let mut reader = InputReader::default();
        let steps = reader.read(&[key("KeyW", true, NONE), key("KeyW", false, NONE)]);
        assert_eq!(steps.len(), 2);
        assert!(steps[0].has_focus);
        input.advance(&steps[0].frame);
        assert!(input.is_down(KeybindId::MoveForward));
        input.advance(&steps[1].frame);
        assert!(!input.is_down(KeybindId::MoveForward));

        // Ctrl went down while another part of the page had the keyboard
        let ctrl = Modifiers { ctrl: true, ..NONE };
        let run = |input: &mut Input, steps: Vec<Step>| steps.iter().for_each(|step| input.advance(&step.frame));
        run(&mut input, reader.read(&[to([1.0, 1.0], [1.0, 1.0], ctrl)]));
        assert!(input.ctrl() && !input.shift());
        // The key itself, with another one of the same modifier held
        run(&mut input, reader.read(&[key("ControlRight", true, ctrl), key("ControlLeft", false, ctrl)]));
        assert!(input.ctrl());
        run(&mut input, reader.read(&[key("ControlRight", false, NONE)]));
        assert!(!input.ctrl());
        // A key that no shortcut has
        assert!(reader.read(&[key("LaunchMail", true, NONE)])[0].frame.changes.is_empty());
    }

    #[test]
    fn everything_is_let_go_when_the_keyboard_is_lost() {
        let mut reader = InputReader::default();
        assert!(!reader.read(&[])[0].has_focus);
        reader.read(&[down(2, [1.0, 1.0]), key("ShiftLeft", true, Modifiers { shift: true, ..NONE })]);
        let steps = reader.read(&[InputEvent::Blur]);
        assert_eq!(steps.iter().map(|step| step.releases).collect::<Vec<_>>(), [false, true, false]);
        assert!(!steps[2].has_focus && steps[2].frame.pointer == Vector2::new(1.0, 1.0));
        // Shift is still held, so it goes down again
        let steps = reader.read(&[to([2.0, 1.0], [1.0, 0.0], Modifiers { shift: true, ..NONE })]);
        assert_eq!(steps[0].frame.changes, [InputChange::Key { key: 1, down: true }]);
        assert!(!steps[0].has_focus);

        let steps = reader.read(&[InputEvent::Leave]);
        assert_eq!(steps[0].frame.pointer, NOWHERE);
        assert_eq!(reader.read(&[])[0].frame.pointer, NOWHERE);
    }
}
