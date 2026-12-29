//! Root motion is a path in the clip's own space, carried by the root
//! offset of the previous clip. The moving arrow samples the path even
//! when application of root motion to the model itself is disabled.
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4 as M, Vector3 as V};
use sb_render::{
    animation::ModelAnimator,
    debug_primitives::{Primitive, PrimitiveLook, PrimitiveProxy, Shape},
    viewport_host::Stage,
};
use sb_resources::animation_data::{Clip, RootMotion, RootMotionScale};
use std::sync::Arc;

const MAX_LINES: usize = 16_000;
const WIDTH: f32 = 0.15;

fn path(root: &RootMotion, scale: RootMotionScale) -> Vec<[V; 2]> {
    let points = root.path(scale);
    let mut result = vec![];
    let mut previous = None;
    for point in points {
        if let Some(p) = previous.filter(|&p| p != point) {
            result.push([p, point]);
            if result.len() >= MAX_LINES {
                break;
            }
        }
        previous = Some(point);
    }
    result
}

fn arrow(length: f32, cross: bool) -> Vec<[V; 2]> {
    let end = V::UNIT_Z * length;
    let mut lines = vec![[V::ZERO, end]];
    if cross {
        lines.push([-V::UNIT_X * WIDTH, V::UNIT_X * WIDTH])
    }
    for x in [-WIDTH, WIDTH] {
        lines.push([end, V::new(x, 0., length - WIDTH)])
    }
    lines
}

fn proxy(stage: &Stage, lines: Vec<[V; 2]>, color: [u8; 4]) -> Result<PrimitiveProxy> {
    let primitive =
        Primitive::new(&stage.card.resources, &Shape::lines(lines)).map_err(|e| AppError::refused(e.to_string()))?;
    let look = PrimitiveLook { can_be_clicked: false, visible: false, ..PrimitiveLook::new(color) };
    Ok(PrimitiveProxy::new(&stage.overlay, &primitive, look))
}

fn position(proxy: &Option<PrimitiveProxy>, at: Option<M>) {
    let Some(proxy) = proxy else { return };
    let old = proxy.look();
    if old.visible != at.is_some() || at.is_some_and(|m| m != old.world) {
        proxy.change(|look| {
            look.visible = at.is_some();
            if let Some(world) = at {
                look.world = world
            }
        })
    }
}

#[derive(Default)]
pub struct PathDisplay {
    source: Option<(Arc<Clip>, RootMotionScale)>,
    path: Option<PrimitiveProxy>,
    marker: Option<PrimitiveProxy>,
    target: Option<PrimitiveProxy>,
}

impl PathDisplay {
    /// The optional turn target is in degrees. Its arrow starts at the
    /// actual actor position including any applied root translation.
    pub fn show(&mut self, stage: &Stage, animator: &ModelAnimator, visible: bool, target: Option<f32>) -> Result<()> {
        if target.is_some() && self.target.is_none() {
            self.target = Some(proxy(stage, arrow(1.5, false), [0, 255, 255, 255])?);
        }
        position(
            &self.target,
            target.map(|angle| {
                M::from_rotation_y(angle.to_radians()) * M::from_translation(animator.root_motion().translation())
            }),
        );
        let clip = animator.clip().filter(|_| visible).and_then(|c| Some((c, c.root_motion.as_ref()?)));
        let Some((clip, root)) = clip else {
            position(&self.path, None);
            position(&self.marker, None);
            if !visible || animator.clip().is_none() {
                self.path = None;
                self.source = None;
            }
            return Ok(());
        };
        let movement = animator.movement();
        let scale = movement.scale;
        if self.source.as_ref().is_none_or(|(old, value)| !Arc::ptr_eq(old, clip) || *value != scale) {
            let lines = path(root, scale);
            self.path = if lines.is_empty() { None } else { Some(proxy(stage, lines, [50, 205, 50, 255])?) };
            self.source = Some((clip.clone(), scale));
        }
        if self.marker.is_none() {
            self.marker = Some(proxy(stage, arrow(0.6, true), [255; 4])?);
        }
        position(&self.path, Some(movement.offset));
        position(&self.marker, Some(root.sample(animator.time(), scale) * movement.offset));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_io::Vector4;
    #[test]
    fn static_samples_are_skipped_without_joining_across_turns() {
        let points = vec![Vector4::ZERO, Vector4::new(0., 0., 0., 1.), Vector4::new(0., 1., 2., 1.)];
        let root = RootMotion::new(points, 1., V::UNIT_Y);
        let changed = RootMotionScale { ground: 2., up: 3., turn: 0. };
        assert_eq!(path(&root, changed), vec![[V::ZERO, V::new(0., 3., 4.)]]);
        assert_eq!(arrow(1.5, false).len(), 3);
        assert_eq!(arrow(0.6, true).len(), 4);
    }
}
