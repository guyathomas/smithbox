use std::time::{Duration, Instant};

use sb_settings::{KeybindId, MousebindId};

use super::{BoxSelection, SelectMode};
use crate::math_camera::Input;

/// C#: `CooldownInterval`
const PAUSE: Duration = Duration::from_millis(250);

/// Selecting with a click. C#: `ClickSelection`.
///
/// The renderer finds what is under the pointer and answers some frames later. [`update`](Self::update) says when to ask,
/// and what to do with an answer that is there.
#[derive(Debug, Clone, Default)]
pub struct ClickSelection {
    paused_until: Option<Instant>,
}

/// What clicks do in a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clicks {
    /// Ask the renderer what is under the pointer, unless it still works on the last question.
    pub pick: Option<PickTargets>,
    /// If an answer is there, take it and give it to [`Selection::select`](super::Selection::select) with this mode. It
    /// follows the keys that are held now, not those at the time of the click.
    pub mode: SelectMode,
}

/// What a click can hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickTargets {
    /// The scene and the overlays.
    All,
    /// Only the overlays, such as bones and dummy points: while the key `ModelEditor_Select_Primitives_Only` is held.
    Overlays,
}

impl ClickSelection {
    /// Clicks do nothing for the next 0.25 s. For the end of a drag, and for a menu that lies over the viewport: the
    /// button that is let go there would change the selection. A pause that is running isn't made longer. C#:
    /// `TriggerCooldown` and `DelayPicking`.
    pub fn pause(&mut self, now: Instant) {
        if !self.is_paused(now) {
            self.paused_until = now.checked_add(PAUSE);
        }
    }

    pub fn is_paused(&self, now: Instant) -> bool {
        self.paused_until.is_some_and(|end| now < end)
    }

    /// Call it in every frame in which the viewport has the pointer, takes edits, and no gizmo or tool uses the mouse.
    /// `None` when clicks do nothing now. An answer of the renderer then stays where it is until they do again. C#:
    /// `HandlePickingRequest`.
    pub fn update(&self, input: &Input, now: Instant, boxes: &BoxSelection) -> Option<Clicks> {
        if boxes.is_selecting() || self.is_paused(now) {
            return None;
        }
        let pick = input.is_mouse_released(MousebindId::Viewport_Picking_Action).then(|| {
            if input.is_down(KeybindId::ModelEditor_Select_Primitives_Only) {
                PickTargets::Overlays
            } else {
                PickTargets::All
            }
        });
        Some(Clicks { pick, mode: SelectMode::of_click(input) })
    }
}
