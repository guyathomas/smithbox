//! Evaluate a shot in its animation's local space, then apply the MQB
//! offset. A live camera and a disconnected capture share this calculation.
use super::{poses::bone_world, timing::Visibility};
use crate::core::{
    camera::{file_fov, vertical_fov, Axes, BaseCamera, CameraKeys, CameraPose},
    placement::{root_of, Placement},
};
use crate::ui::scene::Camera;
use sb_anim::QsTransform;
use sb_io::{Matrix4x4, Vector3};
use sb_resources::animation_data::SceneTrack;
use sb_settings::Settings;
use sb_viewport::{look_rotation, Transform, ViewportCamera};
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Shot {
    pub id: u32,
    pub key_id: Option<String>,
    pub name: String,
    pub parent: Option<u32>,
    pub keys: Option<Arc<CameraKeys>>,
    pub visible: Visibility,
    track: Option<Arc<SceneTrack>>,
    base: Option<Arc<SceneTrack>>,
}
impl From<&Camera<'_>> for Shot {
    fn from(c: &Camera<'_>) -> Self {
        Self {
            id: c.resource.id,
            key_id: c.key_id.clone(),
            name: c.resource.data.name.clone(),
            parent: c.resource.parent.id(),
            keys: c.keys.cloned(),
            visible: c.events.iter().copied().collect(),
            track: c.track.cloned(),
            base: c.base.cloned(),
        }
    }
}
pub(super) fn active(shots: &[Shot], frame: f32) -> Option<&Shot> {
    shots.iter().find(|c| c.visible.at(frame)).or_else(|| shots.first())
}
impl Shot {
    pub fn has_track(&self) -> bool {
        self.track.is_some()
    }
    pub fn keyed(&self) -> Option<&CameraKeys> {
        self.keys.as_deref().filter(|k| k.applies() && self.base.is_some())
    }
    pub fn base_pose(&self, frame: f32, settings: &Settings) -> Option<CameraPose> {
        let track = self.base.as_ref().or(self.track.as_ref())?;
        Some(BaseCamera::new(track, settings.viewport.Viewport_Camera_FOV.to_radians()).pose(frame))
    }
    pub fn pose(&self, frame: f32, settings: &Settings) -> Option<CameraPose> {
        match self.keyed() {
            Some(keys) => Some(keys.evaluate(frame, self.base_pose(frame, settings)?, &Axes::from_settings(settings))),
            None => Some(BaseCamera::new(self.track.as_ref()?, 0.).pose(frame)),
        }
    }
    pub fn root(&self, placements: &[Placement], frame: f32) -> Matrix4x4 {
        root_of(placements, self.parent, frame)
    }
    pub fn world(&self, placements: &[Placement], frame: f32, settings: &Settings) -> Matrix4x4 {
        let root = self.root(placements, frame);
        if self.keyed().is_some() {
            if let Some(pose) = self.pose(frame, settings) {
                return pose.bone.scale_matrix() * pose.bone.matrix() * root;
            }
        }
        self.track.as_ref().map_or(root, |track| bone_world(track, 0, frame) * root)
    }
    pub fn transform(&self, placements: &[Placement], frame: f32, settings: &Settings) -> Transform {
        view(self.world(placements, frame, settings), &Axes::from_settings(settings))
    }
    pub fn fov(&self, frame: f32, aspect: f32, settings: &Settings) -> f32 {
        vertical_fov(self.pose(frame, settings).map(|pose| pose.fov), aspect, settings)
    }
    pub fn place(
        &self,
        camera: &mut ViewportCamera,
        placements: &[Placement],
        frame: f32,
        settings: &Settings,
    ) -> bool {
        if self.track.is_none() {
            return false;
        }
        let transform = self.transform(placements, frame, settings);
        if !finite(transform.position) {
            return false;
        }
        camera.transform = transform;
        camera.fov_override = Some(self.fov(frame, aspect(camera), settings).to_degrees());
        true
    }
}

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}
pub(super) fn aspect(camera: &ViewportCamera) -> f32 {
    if camera.rect.width > 0 && camera.rect.height > 0 {
        camera.rect.width as f32 / camera.rect.height as f32
    } else {
        16. / 9.
    }
}
pub(super) fn view(world: Matrix4x4, axes: &Axes) -> Transform {
    let mut forward = axes.forward.transform_normal(&world).normalize();
    let mut up = axes.up.transform_normal(&world).normalize();
    if !finite(forward) || forward.length_squared() < 0.001 {
        forward = Vector3::UNIT_Z;
    }
    if !finite(up) || up.length_squared() < 0.001 || up.dot(forward).abs() > 0.999 {
        up = if forward.y.abs() < 0.9 { Vector3::UNIT_Y } else { Vector3::UNIT_Z };
    }
    Transform::new(world.translation(), look_rotation(forward, up).normalize(), Vector3::ONE)
}

/// Undo the offset and the file's camera axes before authoring keys.
pub(super) fn local(camera: &ViewportCamera, root: Matrix4x4, settings: &Settings) -> Option<CameraPose> {
    let (transform, inverse) = (camera.transform, root.invert()?);
    let forward = Vector3::UNIT_Z.rotate(transform.rotation).transform_normal(&inverse).normalize();
    let up = Vector3::UNIT_Y.rotate(transform.rotation).transform_normal(&inverse).normalize();
    let rotation = Axes::from_settings(settings).from_view(forward, up);
    let translation = transform.position.transform(&inverse);
    let fov = camera.fov_override.unwrap_or(settings.viewport.Viewport_Camera_FOV).to_radians();
    let fov = file_fov(fov, aspect(camera), settings);
    if !finite(translation) || !rotation.length_squared().is_finite() || !fov.is_finite() {
        return None;
    }
    Some(CameraPose { bone: QsTransform { translation, rotation, ..QsTransform::IDENTITY }, fov })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_io::Quaternion;

    #[test]
    fn parallel_or_degenerate_axes_still_make_a_view() {
        let axes = Axes { forward: Vector3::UNIT_Y, up: Vector3::UNIT_Y };
        for scale in [1., 0.] {
            let t = view(Matrix4x4::from_scale(Vector3::ONE * scale), &axes);
            assert!((t.rotation.length_squared() - 1.).abs() < 1e-5);
            let expected = if scale == 0. { Vector3::UNIT_Z } else { Vector3::UNIT_Y };
            assert!((Vector3::UNIT_Z.rotate(t.rotation) - expected).length() < 1e-5);
        }
    }
    #[test]
    fn inverse_of_a_cut_camera_agrees_for_mixed_axes_and_an_offset() {
        let settings = Settings::default();
        let axes = Axes::from_settings(&settings);
        let transform = QsTransform {
            translation: Vector3::new(1., 2., 3.),
            rotation: axes.from_angles(Vector3::new(10., 20., 30.)),
            scale: Vector3::ONE,
        };
        let offset = Matrix4x4::from_quaternion(Quaternion::from_axis_angle(Vector3::UNIT_Y, 1.3))
            * Matrix4x4::from_translation(Vector3::UNIT_X * 33.);
        let mut camera = ViewportCamera::new(Default::default(), &settings.viewport);
        camera.transform = view(transform.matrix() * offset, &axes);
        camera.fov_override = Some(vertical_fov(Some(0.8), aspect(&camera), &settings).to_degrees());
        let pose = local(&camera, offset, &settings).unwrap();
        assert!((pose.bone.translation - transform.translation).length() < 1e-4);
        assert!((pose.fov - 0.8).abs() < 1e-4);
        for v in [axes.forward, axes.up] {
            assert!((v.rotate(pose.bone.rotation) - v.rotate(transform.rotation)).length() < 1e-4);
        }
        assert!(local(&camera, Matrix4x4::from_scale(Vector3::ZERO), &settings).is_none());
    }
}
