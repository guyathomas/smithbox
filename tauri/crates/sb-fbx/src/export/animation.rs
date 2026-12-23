//! The takes of an exported file and their curves.

use super::{property, root_motion_of, stop_of, Builder, Models};
use crate::interchange::{InterchangeClip, InterchangeSkeleton, InterchangeTransform};
use crate::node::{FbxNode, FbxProperty};
use crate::numerics::distance_squared;
use crate::{euler, frame_ticks};
use sb_io::Vector3;

/// Values between two keys are interpolated linearly, as the clip is played.
const KEY_LINEAR: i32 = 4;

/// The third of a key's four numbers as the FBX SDK and Blender write it: the default weights.
const DEFAULT_WEIGHTS: f32 = f32::from_bits(0x0D05_0D05);

impl Builder {
    /// Adds a clip as a take with one layer. Gives the number of curves.
    pub(super) fn add_take(
        &mut self,
        clip: &InterchangeClip,
        name: &str,
        skeleton: &InterchangeSkeleton,
        models: &Models,
    ) -> usize {
        let layer = self.add_stack(name, stop_of(clip));
        let ticks = frame_ticks(clip.frame_rate);
        let times: Vec<i64> = (0..clip.frame_count as i64).map(|frame| frame.wrapping_mul(ticks)).collect();

        let mut curves = 0;
        for ((joint, &model), track) in skeleton.joints.iter().zip(&models.joints).zip(&clip.tracks) {
            if let Some(frames) = track {
                curves += self.add_channels(model, joint.rest.scale, layer, frames, &times);
            }
        }
        if let Some((model, frames)) = models.root_motion.zip(root_motion_of(clip)) {
            curves += self.add_channels(model, InterchangeTransform::IDENTITY.scale, layer, frames, &times);
        }
        for (slot, values) in clip.floats.iter().filter(|(_, values)| !values.is_empty()) {
            let start = property("d|X", "Number", "", "A").with(f64::from(values[0]));
            let node = self.add_curve_node(layer, slot, (models.floats, slot), vec![start]);
            self.add_curve(node, "d|X", values, &times);
            curves += 1;
        }
        curves
    }

    /// Adds a take without curves and gives the id of its layer.
    fn add_stack(&mut self, name: &str, stop: i64) -> i64 {
        let time = |name, value: i64| property(name, "KTime", "Time", "").with(value);
        let (stack, node) = self.add_object("AnimationStack", FbxProperty::object_name(name, "AnimStack"), "");
        node.add(FbxNode::new("Properties70")).children = vec![
            time("LocalStart", 0),
            time("LocalStop", stop),
            time("ReferenceStart", 0),
            time("ReferenceStop", stop),
        ];
        let (layer, node) = self.add_object("AnimationLayer", FbxProperty::object_name("BaseLayer", "AnimLayer"), "");
        node.empty_body = true;
        self.connect(layer, stack);
        layer
    }

    /// Adds the curves of a model: translation, rotation and, unless it is always 1, scale.
    fn add_channels(
        &mut self,
        model: i64,
        rest_scale: Vector3,
        layer: i64,
        frames: &[InterchangeTransform],
        times: &[i64],
    ) -> usize {
        let frames: Vec<InterchangeTransform> = frames.iter().map(|&frame| self.handedness.mirror(frame)).collect();
        let mut rotations: Vec<Vector3> = Vec::with_capacity(frames.len());
        for frame in &frames {
            rotations.push(match rotations.last() {
                Some(&previous) => euler::to_degrees_near(frame.rotation, previous),
                None => euler::to_degrees(frame.rotation),
            });
        }
        let mut channels = vec![
            ("T", "Lcl Translation", frames.iter().map(|frame| frame.translation).collect()),
            ("R", "Lcl Rotation", rotations),
        ];
        // C# doesn't look at the rest pose. Its files then have the rest pose's scale where the clip has none
        let is_scaled = |scale| distance_squared(scale, InterchangeTransform::IDENTITY.scale) > 1e-12;
        if is_scaled(rest_scale) || frames.iter().any(|frame| is_scaled(frame.scale)) {
            channels.push(("S", "Lcl Scaling", frames.iter().map(|frame| frame.scale).collect()));
        }
        for (name, property, values) in &channels {
            self.add_vector_curves(layer, name, (model, property), values, times);
        }
        3 * channels.len()
    }

    /// Adds a curve node with curves for X, Y and Z.
    fn add_vector_curves(&mut self, layer: i64, name: &str, driven: (i64, &str), values: &[Vector3], times: &[i64]) {
        let axes = [
            ("d|X", values.iter().map(|v| v.x).collect::<Vec<f32>>()),
            ("d|Y", values.iter().map(|v| v.y).collect()),
            ("d|Z", values.iter().map(|v| v.z).collect()),
        ];
        let start = |(axis, values): &(&str, Vec<f32>)| property(axis, "Number", "", "A").with(f64::from(values[0]));
        let node = self.add_curve_node(layer, name, driven, axes.iter().map(start).collect());
        for (axis, values) in &axes {
            self.add_curve(node, axis, values, times);
        }
    }

    /// Adds a node for the curves that drive a property of a model, both given in `driven`.
    fn add_curve_node(&mut self, layer: i64, name: &str, driven: (i64, &str), properties: Vec<FbxNode>) -> i64 {
        let object_name = FbxProperty::object_name(name, "AnimCurveNode");
        let (id, node) = self.add_object("AnimationCurveNode", object_name, "");
        node.add(FbxNode::new("Properties70")).children = properties;
        self.connect(id, layer);
        self.connect_to_property(id, driven.0, driven.1);
        id
    }

    /// Adds a curve with a key for each value. Most channels never change, and those get a single key.
    fn add_curve(&mut self, curve_node: i64, channel: &str, values: &[f32], times: &[i64]) {
        let is_constant = values.iter().all(|&v| v == values[0]);
        let count = if is_constant { 1 } else { times.len() };

        let (id, curve) = self.add_object("AnimationCurve", FbxProperty::object_name("", "AnimCurve"), "");
        curve.add_value("Default", f64::from(values[0]));
        curve.add_value("KeyVer", 4008);
        curve.add_value("KeyTime", times[..count].to_vec());
        curve.add_value("KeyValueFloat", values[..count].to_vec());
        curve.add_value("KeyAttrFlags", vec![KEY_LINEAR]);
        curve.add_value("KeyAttrDataFloat", vec![0.0, 0.0, DEFAULT_WEIGHTS, 0.0]);
        curve.add_value("KeyAttrRefCount", vec![count as i32]);
        self.connect_to_property(id, curve_node, channel);
    }
}
