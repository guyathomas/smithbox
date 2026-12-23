use std::time::Instant;

use sb_io::Vector2;
use sb_settings::{KeybindId, MousebindId, ViewportSettings};

use super::{ClickSelection, SelectMode};
use crate::math_camera::{BoundingBox, CameraView, Input, ViewportRect};

/// The line around the box: red, green, blue and alpha from 0 to 1.
pub const BOX_LINE_COLOR: [f32; 4] = [0.5, 0.5, 1.0, 1.0];
/// What the box is filled with, over the line.
pub const BOX_FILL_COLOR: [f32; 4] = [0.0, 0.5, 1.0, 0.15];
/// In pixels, around the edge of the box.
pub const BOX_LINE_WIDTH: f32 = 2.0;

/// The pointer has to be more than this many pixels from where it went down. Until then it isn't a box.
const DRAG_THRESHOLD: f32 = 5.0;

/// Selecting with a box that is drawn over the viewport. C#: `BoxSelection`.
#[derive(Debug, Clone)]
pub struct BoxSelection {
    searches: Searches,
    drag: Option<Drag>,
}

/// What the boxes of an editor select. C#: the `FocusManager` questions in `SelectObjectsInDragArea`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Searches {
    Scene,
    /// The overlays while the key for them is held.
    SceneOrOverlays,
    /// The box is drawn, but selects nothing.
    Nothing,
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    /// Both as [`Input::pointer`].
    start: Vector2,
    end: Vector2,
    is_box: bool,
}

/// Where the objects are that a box selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxTargets {
    /// C#: `OpaqueRenderables`
    Scene,
    /// Only the overlays: while the key `ModelEditor_Select_Primitives_Only` is held. C#: `OverlayRenderables`.
    Overlays,
}

/// What an object is, for the settings that say what a box selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    MapPiece,
    /// An asset or object part, also its dummies, and a prefab.
    Asset,
    /// Also its dummies.
    Enemy,
    Player,
    /// A collision or connect collision part.
    Collision,
    Region,
    /// A light of a BTL.
    Light,
    /// A mesh of a FLVER2 model in the Model or Time Act Editor.
    Mesh,
    /// Anything else, such as navmesh parts, the warp collisions of Dark Souls 2, dummy points and bones.
    Other,
}

/// A box that was let go. Look for the objects with [`find`](Self::find), and give them to
/// [`Selection::select`](super::Selection::select) with `mode`, also when there are none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FinishedBox {
    pub targets: BoxTargets,
    /// `Add` while Shift or Alt is held. With the default keys that is so unless Alt is let go before the button.
    pub mode: SelectMode,
    /// The corners, in pixels from the top left corner of the viewport. They can lie outside it.
    min: Vector2,
    max: Vector2,
}

impl BoxSelection {
    /// `editor` is the id of the editor that the viewport is in.
    pub fn new(editor: &str) -> Self {
        let searches = match editor {
            "map" => Searches::Scene,
            "model" | "tae" => Searches::SceneOrOverlays,
            _ => Searches::Nothing,
        };
        Self { searches, drag: None }
    }

    /// Whether a box is drawn. The camera, the tools and clicks do nothing meanwhile. C#: `IsBoxSelecting`.
    pub fn is_selecting(&self) -> bool {
        self.drag.is_some_and(|drag| drag.is_box)
    }

    /// Call it in every frame, before [`ClickSelection::update`]. It gives the box when the button is let go.
    ///
    /// `is_enabled` is the setting `Viewport_Enable_Box_Selection`, but false while a gizmo is dragged or walls are
    /// painted. A drag that was begun is then forgotten. So it is also false in the frame of [`Input::release_all`]:
    /// otherwise the box ends there and selects.
    pub fn update(
        &mut self,
        input: &Input,
        viewport: &ViewportRect,
        is_enabled: bool,
        now: Instant,
        clicks: &mut ClickSelection,
    ) -> Option<FinishedBox> {
        if !is_enabled {
            self.drag = None;
            return None;
        }
        // While only the modifier is let go, the box stays as it is
        let is_down = input.is_mouse_down(MousebindId::MapEditor_Box_Drag_Start);
        match &mut self.drag {
            None if is_down && viewport.has_pointer(input.pointer) => {
                self.drag = Some(Drag { start: input.pointer, end: input.pointer, is_box: false });
            }
            Some(drag) if is_down => {
                drag.end = input.pointer;
                drag.is_box |= drag.start.distance(drag.end) > DRAG_THRESHOLD;
            }
            Some(drag) if input.is_mouse_released(MousebindId::MapEditor_Box_Drag_End) => {
                let drag = *drag;
                self.drag = None;
                // Also after a drag that was no box
                clicks.pause(now);
                return drag.is_box.then(|| self.finish(drag, input, viewport)).flatten();
            }
            _ => {}
        }
        None
    }

    /// The box to draw, as its top left and bottom right corner in pixels from the top left corner of the viewport. It
    /// ends at the edges of the viewport.
    pub fn outline(&self, viewport: &ViewportRect) -> Option<(Vector2, Vector2)> {
        let drag = self.drag.filter(|drag| drag.is_box)?;
        let (min, max) = corners(drag, viewport);
        let size = size_of(viewport);
        Some((min.clamp(Vector2::ZERO, size), max.clamp(Vector2::ZERO, size)))
    }

    fn finish(&self, drag: Drag, input: &Input, viewport: &ViewportRect) -> Option<FinishedBox> {
        let targets = match self.searches {
            Searches::Nothing => return None,
            Searches::SceneOrOverlays if input.is_down(KeybindId::ModelEditor_Select_Primitives_Only) => {
                BoxTargets::Overlays
            }
            Searches::Scene | Searches::SceneOrOverlays => BoxTargets::Scene,
        };
        let mode = if input.shift() || input.alt() { SelectMode::Add } else { SelectMode::Replace };
        let (min, max) = corners(drag, viewport);
        Some(FinishedBox { targets, mode, min, max })
    }
}

fn size_of(viewport: &ViewportRect) -> Vector2 {
    Vector2::new(viewport.width as f32, viewport.height as f32)
}

fn corners(drag: Drag, viewport: &ViewportRect) -> (Vector2, Vector2) {
    let corner = Vector2::new(viewport.x as f32, viewport.y as f32);
    (drag.start.min(drag.end) - corner, drag.start.max(drag.end) - corner)
}

impl FinishedBox {
    /// The ids of those `objects` that the box touches, in the same order. An object that has several meshes can be
    /// there more than once.
    ///
    /// Leave out what is hidden with its eye in a list. C# selects what the viewport's filters or the display groups hide,
    /// and what is behind something.
    pub fn find<'a>(
        self,
        view: &'a CameraView,
        settings: &ViewportSettings,
        objects: impl IntoIterator<Item = (u32, BoundingBox, ObjectKind)> + 'a,
    ) -> impl Iterator<Item = u32> + 'a {
        let is_wanted = self.wanted_kinds(settings);
        let is_found = move |bounds, kind| is_wanted(kind) && self.touches(view, bounds);
        objects.into_iter().filter(move |(_, bounds, kind)| is_found(*bounds, *kind)).map(|(id, ..)| id)
    }

    fn wanted_kinds(self, settings: &ViewportSettings) -> impl Fn(ObjectKind) -> bool {
        let map_piece = settings.Viewport_Enable_Box_Selection_MapPiece;
        let asset = settings.Viewport_Enable_Box_Selection_Asset;
        let enemy = settings.Viewport_Enable_Box_Selection_Enemy;
        let player = settings.Viewport_Enable_Box_Selection_Player;
        let collision = settings.Viewport_Enable_Box_Selection_Collision;
        let region = settings.Viewport_Enable_Box_Selection_Region;
        let light = settings.Viewport_Enable_Box_Selection_Light;
        move |kind| match kind {
            _ if self.targets == BoxTargets::Overlays => kind != ObjectKind::Mesh,
            ObjectKind::MapPiece => map_piece,
            ObjectKind::Asset => asset,
            ObjectKind::Enemy => enemy,
            ObjectKind::Player => player,
            ObjectKind::Collision => collision,
            ObjectKind::Region => region,
            ObjectKind::Light => light,
            ObjectKind::Mesh | ObjectKind::Other => true,
        }
    }

    /// Whether the box around an object's corners on the screen touches this one. C#: `IsObjectInSelectionBox`.
    ///
    /// In a perspective view a corner beside the image counts as far off to the top left
    /// ([`CameraView::world_to_screen`]). So an object that is partly beside the image is found from the top left corner
    /// of the viewport to its last corner in the image, as in C#.
    fn touches(&self, view: &CameraView, bounds: BoundingBox) -> bool {
        let mut in_front = 0;
        let mut min = Vector2::splat(f32::MAX);
        let mut max = Vector2::splat(f32::MIN);
        for corner in bounds.corners() {
            let (at, is_in_front) = view.world_to_screen(corner);
            if is_in_front {
                in_front += 1;
                min = min.min(at);
                max = max.max(at);
            }
        }
        if in_front < 3 {
            return false;
        }
        let min = min.max(Vector2::ZERO);
        let max = max.min(size_of(&view.rect));
        !(max.x < self.min.x || min.x > self.max.x || max.y < self.min.y || min.y > self.max.y)
    }
}
