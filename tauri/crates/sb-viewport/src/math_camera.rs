//! What the renderer, the viewport and the editors calculate with: transforms, boxes, rays, projections, draw groups,
//! the input of a frame, and the camera. Package `renderer-math-camera` (tauri/docs/formats/renderer-math-camera.md).
//!
//! The view is left-handed: x is right, y is up, and the camera looks along z. Depth is reversed: 1 is near, 0 is far.
//! Y points up in clip space, as wgpu has it.

mod bounds;
mod camera;
mod camera_view;
mod color;
mod draw_group;
mod euler;
mod frustum;
mod input;
mod kinds;
mod map_boxes;
mod projection;
mod ray;
mod transform;
mod view_mode;
mod viewport_rect;

pub use bounds::BoundingBox;
pub use camera::{CameraUpdate, SettingsChange, ViewportCamera};
pub use camera_view::CameraView;
pub use color::{transparent, with_alpha};
pub use draw_group::{DisplayGroups, DisplayMask, DrawGroups};
pub use euler::{
    euler_to_quaternion, euler_xzy_to_quaternion, look_rotation, matrix_to_euler_xzy, quaternion_to_euler,
};
pub use frustum::Frustum;
pub use input::{Input, InputChange, InputFrame, MouseButton};
pub use kinds::{filters_overlap, ModelMarker, ResourceType, RENDER_FILTERS};
pub use map_boxes::{light_box, region_box};
pub use projection::{extract_scale, oblique, orthographic, perspective, FULL_SCREEN_QUAD};
pub use ray::Ray;
pub use transform::Transform;
pub use view_mode::{ObliquePreset, PresetView, ViewMode};
pub use viewport_rect::ViewportRect;
