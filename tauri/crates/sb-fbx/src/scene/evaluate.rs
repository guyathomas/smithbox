//! Where models are at a time.

use super::{FbxAnimationStack, FbxCurve, FbxScene};
use crate::euler;
use crate::numerics::{conjugate, negate, Matrix4x4};
use sb_io::Vector3;

const ZERO: Vector3 = Vector3::new(0.0, 0.0, 0.0);
const ONE: Vector3 = Vector3::new(1.0, 1.0, 1.0);

/// A property of a model in a take: for each axis a curve or a number.
pub(crate) struct Channel<'a>([Axis<'a>; 3]);

enum Axis<'a> {
    Curve(&'a FbxCurve),
    Value(f32),
}

impl Channel<'_> {
    pub fn at(&self, time: i64) -> Vector3 {
        let [x, y, z] = self.0.each_ref().map(|axis| match axis {
            Axis::Curve(curve) => curve.evaluate(time) as f32,
            Axis::Value(value) => *value,
        });
        Vector3::new(x, y, z)
    }
}

/// A model's transform in a take, with all that doesn't change looked up.
struct ModelTransform<'a> {
    translation: Channel<'a>,
    rotation: Channel<'a>,
    scale: Channel<'a>,
    rotation_order: i32,
    pre_rotation: Matrix4x4,
    post_rotation_inverse: Matrix4x4,
    rotation_offset: Vector3,
    rotation_pivot: Vector3,
    scale_offset: Vector3,
    scale_pivot: Vector3,
}

impl<'a> ModelTransform<'a> {
    fn new(scene: &'a FbxScene, index: usize, stack: Option<&FbxAnimationStack>) -> Self {
        let model = &scene.models[index];
        let vector = |name| model.properties.vector(name, ZERO);
        let channel = |name, default| scene.channel(index, name, model.properties.vector(name, default), stack);

        // As the FBX SDK and Blender read them, the order and the extra rotations only count if they are active
        let is_active = model.properties.number("RotationActive", 0.0) != 0.0;
        let extra_rotation = |name| euler::from_degrees(if is_active { vector(name) } else { ZERO }, 0);
        Self {
            translation: channel("Lcl Translation", ZERO),
            rotation: channel("Lcl Rotation", ZERO),
            scale: channel("Lcl Scaling", ONE),
            rotation_order: if is_active { model.properties.number("RotationOrder", 0.0) as i32 } else { 0 },
            pre_rotation: Matrix4x4::from_quaternion(extra_rotation("PreRotation")),
            post_rotation_inverse: Matrix4x4::from_quaternion(conjugate(extra_rotation("PostRotation"))),
            rotation_offset: vector("RotationOffset"),
            rotation_pivot: vector("RotationPivot"),
            scale_offset: vector("ScalingOffset"),
            scale_pivot: vector("ScalingPivot"),
        }
    }

    fn at(&self, time: i64) -> Matrix4x4 {
        let translation = Matrix4x4::from_translation;
        let rotation = euler::from_degrees(self.rotation.at(time), self.rotation_order);
        translation(negate(self.scale_pivot))
            * Matrix4x4::from_scale(self.scale.at(time))
            * translation(self.scale_pivot)
            * translation(self.scale_offset)
            * translation(negate(self.rotation_pivot))
            * self.post_rotation_inverse
            * Matrix4x4::from_quaternion(rotation)
            * self.pre_rotation
            * translation(self.rotation_pivot)
            * translation(self.rotation_offset)
            * translation(self.translation.at(time))
    }
}

/// The transforms of all models in a take.
pub(crate) struct SceneTransforms<'a> {
    scene: &'a FbxScene,
    models: Vec<ModelTransform<'a>>,
}

impl SceneTransforms<'_> {
    /// The world matrices of all models at a time.
    pub fn world_at(&self, time: i64) -> Vec<Matrix4x4> {
        let mut world = vec![Matrix4x4::IDENTITY; self.models.len()];
        for &model in &self.scene.parents_first {
            let local = self.models[model].at(time);
            world[model] = self.scene.models[model].parent.map_or(local, |parent| local * world[parent]);
        }
        world
    }
}

impl FbxScene {
    /// The transforms of all models in a take, or as the file has them without one.
    pub(crate) fn transforms<'a>(&'a self, stack: Option<&FbxAnimationStack>) -> SceneTransforms<'a> {
        let models = (0..self.models.len()).map(|model| ModelTransform::new(self, model, stack)).collect();
        SceneTransforms { scene: self, models }
    }

    /// A property of a model: its curves in the take, else the numbers that the take has for it, else `value`.
    pub(crate) fn channel<'a>(
        &'a self,
        model: usize,
        property: &str,
        value: Vector3,
        stack: Option<&FbxAnimationStack>,
    ) -> Channel<'a> {
        let node = stack.and_then(|s| s.base.get(&model)?.get(property)).map(|&index| &self.curve_nodes[index]);
        let axis = |axis: usize, value: f32| {
            let Some(node) = node else {
                return Axis::Value(value);
            };
            match node.curves[axis].map(|index| &self.curves[index]) {
                Some(curve) if !curve.keys.is_empty() => Axis::Curve(curve),
                _ => Axis::Value(node.defaults[axis].map_or(value, |default| default as f32)),
            }
        };
        Channel([axis(0, value.x), axis(1, value.y), axis(2, value.z)])
    }

    /// The world matrices of all models at a time of a take, or as the file has them without one. They are in the
    /// file's own space.
    pub fn world_at(&self, stack: Option<&FbxAnimationStack>, time: i64) -> Vec<Matrix4x4> {
        self.transforms(stack).world_at(time)
    }
}
