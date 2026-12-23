use std::sync::Arc;

use sb_io::Vector2;
use sb_settings::{Binding, KeybindId, Keybinds, MousebindId};

/// A button of the mouse. C#: Veldrid's `MouseButton`, whose numbers the mouse bindings use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left = 0,
    Middle = 1,
    Right = 2,
    /// The first side button
    Button1 = 3,
    /// The second side button
    Button2 = 4,
}

/// A key or button that went down or up. The numbers are those of `sb_settings::keybinds`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputChange {
    Key { key: i32, down: bool },
    Button { button: i32, down: bool },
}

/// What happened since the frame before. C#: the `InputSnapshot` of the window and `Sdl2Window.MouseDelta`.
#[derive(Debug, Clone, Default)]
pub struct InputFrame {
    /// Seconds
    pub dt: f32,
    /// Where the pointer is, in pixels of the rendered image, from the same corner as
    /// [`ViewportRect`](super::ViewportRect).
    pub pointer: Vector2,
    /// How far the mouse moved: the sum of all its events, also while the pointer is captured.
    pub motion: Vector2,
    /// Up is positive.
    pub wheel: f32,
    /// In the order they happened.
    pub changes: Vec<InputChange>,
}

/// The keyboard and the mouse in one frame, and what was held in the frame before. C#: `InputManager`.
///
/// Only the state at the end of a frame counts, as in C#: a key that goes down and up within one frame was never
/// pressed. Modifiers that a binding doesn't ask for don't matter.
#[derive(Debug, Clone, Default)]
pub struct Input {
    /// The user's bindings. Set them again when they changed.
    pub keybinds: Arc<Keybinds>,
    /// Only these keybinds work, such as those of the first person mode. C#: `ExclusiveActions`.
    pub exclusive: Option<Vec<KeybindId>>,
    /// These keybinds don't work. C#: `BlockedActions`.
    pub blocked: Vec<KeybindId>,
    pub dt: f32,
    pub pointer: Vector2,
    pub motion: Vector2,
    pub wheel: f32,
    now: Held,
    before: Held,
}

#[derive(Debug, Clone, Default)]
struct Held {
    keys: Vec<i32>,
    buttons: Vec<i32>,
}

impl Input {
    pub fn new(keybinds: Arc<Keybinds>) -> Self {
        Self { keybinds, ..Self::default() }
    }

    /// Goes on to the next frame. Values that aren't finite count as no change. C#: `InputManager.Update`.
    pub fn advance(&mut self, frame: &InputFrame) {
        let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
        self.dt = finite(frame.dt);
        self.motion = Vector2::new(finite(frame.motion.x), finite(frame.motion.y));
        self.wheel = finite(frame.wheel);
        if frame.pointer.x.is_finite() && frame.pointer.y.is_finite() {
            self.pointer = frame.pointer;
        }

        self.before.clone_from(&self.now);
        for change in &frame.changes {
            let (held, number, down) = match *change {
                InputChange::Key { key, down } => (&mut self.now.keys, key, down),
                InputChange::Button { button, down } => (&mut self.now.buttons, button, down),
            };
            if !down {
                held.retain(|other| *other != number);
            } else if !held.contains(&number) {
                held.push(number);
            }
        }
    }

    /// A frame in which everything is let go. For a page that loses the focus: it isn't told when keys go up, and may
    /// get no more animation frames. Update the camera with it, so that a captured pointer is freed.
    pub fn release_all(&mut self) {
        self.advance(&InputFrame { pointer: self.pointer, ..InputFrame::default() });
        self.now = Held::default();
    }

    pub fn is_down(&self, action: KeybindId) -> bool {
        self.is_enabled(action)
            && self.keybinds.keys.get(action).iter().any(|binding| self.is_key_binding_down(binding))
    }

    /// It is down, and its key wasn't in the frame before. A modifier that is pressed after the key doesn't count.
    pub fn is_pressed(&self, action: KeybindId) -> bool {
        self.is_enabled(action)
            && self
                .keybinds
                .keys
                .get(action)
                .iter()
                .any(|binding| self.is_key_binding_down(binding) && !self.before.keys.contains(&binding.key))
    }

    /// Its key was let go, whatever the modifiers are. (C# also says so for an action without a key, when a key that it
    /// doesn't know was let go.)
    pub fn is_released(&self, action: KeybindId) -> bool {
        self.is_enabled(action)
            && self.keybinds.keys.get(action).iter().any(|binding| {
                binding.key != 0 && !self.now.keys.contains(&binding.key) && self.before.keys.contains(&binding.key)
            })
    }

    pub fn is_mouse_down(&self, action: MousebindId) -> bool {
        self.keybinds.mouse.get(action).iter().any(|binding| self.is_mouse_binding_down(binding))
    }

    pub fn is_mouse_pressed(&self, action: MousebindId) -> bool {
        self.keybinds
            .mouse
            .get(action)
            .iter()
            .any(|binding| self.is_mouse_binding_down(binding) && !self.before.buttons.contains(&binding.key))
    }

    pub fn is_mouse_released(&self, action: MousebindId) -> bool {
        self.keybinds
            .mouse
            .get(action)
            .iter()
            .any(|binding| !self.now.buttons.contains(&binding.key) && self.before.buttons.contains(&binding.key))
    }

    /// For a key that is no setting, such as Escape to stop drawing. C#: `IsKeyPressed`.
    pub fn is_key_pressed(&self, key: i32) -> bool {
        self.now.keys.contains(&key) && !self.before.keys.contains(&key)
    }

    /// C#: `IsMouseDown` with a button
    pub fn is_button_down(&self, button: MouseButton) -> bool {
        self.now.buttons.contains(&(button as i32))
    }

    /// C#: `IsMousePressed` with a button
    pub fn is_button_pressed(&self, button: MouseButton) -> bool {
        self.is_button_down(button) && !self.before.buttons.contains(&(button as i32))
    }

    /// Either Ctrl key is held. C#: `HasCtrlDown`.
    pub fn ctrl(&self) -> bool {
        self.holds_either(3, 4)
    }

    /// C#: `HasShiftDown`
    pub fn shift(&self) -> bool {
        self.holds_either(1, 2)
    }

    /// C#: `HasAltDown`
    pub fn alt(&self) -> bool {
        self.holds_either(5, 6)
    }

    fn holds_either(&self, left: i32, right: i32) -> bool {
        self.now.keys.iter().any(|key| *key == left || *key == right)
    }

    fn is_enabled(&self, action: KeybindId) -> bool {
        self.exclusive.as_ref().is_none_or(|only| only.contains(&action)) && !self.blocked.contains(&action)
    }

    fn is_key_binding_down(&self, binding: &Binding) -> bool {
        // 0 is no key
        binding.key != 0 && self.now.keys.contains(&binding.key) && self.has_modifiers(binding)
    }

    fn is_mouse_binding_down(&self, binding: &Binding) -> bool {
        // 99 is no button
        binding.key != 99 && self.now.buttons.contains(&binding.key) && self.has_modifiers(binding)
    }

    fn has_modifiers(&self, binding: &Binding) -> bool {
        (!binding.ctrl || self.ctrl()) && (!binding.shift || self.shift()) && (!binding.alt || self.alt())
    }
}
