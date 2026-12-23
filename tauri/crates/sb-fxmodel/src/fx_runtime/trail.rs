//! Appearances that are drawn as strips: trails and lines.

use super::read::Values;
use super::value::{scalar, vector4};
use super::{hash_signed, FxEvalContext, FxHost, FxParticleOutput, FxTrailPoint, FxValue};
use crate::numerics::{clamp01, max, transform_normal};
use sb_io::{Vector3, Vector4};

/// A strip through the points that a particle left behind, up to where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct FxTracerDef {
    pub texture: i32,
    pub blend_mode: i32,
    /// What the strip's width is along: 1 the node's Z axis, 2 the world's Y, 3 its X, 4 both of these, 5 the diagonal.
    /// Others face the camera.
    pub orientation: i32,
    pub columns: i32,
    pub total_frames: i32,
    /// How many points are kept.
    pub concurrent_segments: i32,
    /// The seconds between two points. 0 makes one in each update.
    pub segment_interval: f32,
    /// How long a point is kept.
    pub segment_duration: f32,
    pub fade_out_time: f32,
    /// Whether the texture is stretched along the whole trail, rather than staying where the points were made.
    pub attached_uv: bool,
    pub premultiply_alpha: bool,

    pub width: Option<FxValue>,
    pub width_multiplier: Option<FxValue>,
    /// How much of the trail fades at its old end and at the particle, in percent.
    pub start_fade: Option<FxValue>,
    pub end_fade: Option<FxValue>,
    pub color1: Option<FxValue>,
    pub color2: Option<FxValue>,
    pub color3: Option<FxValue>,
    pub rgb_multiplier: Option<FxValue>,
    pub alpha_multiplier: Option<FxValue>,
    pub alpha_threshold: Option<FxValue>,
    pub alpha_fade_threshold: Option<FxValue>,
    pub frame_index: Option<FxValue>,
    pub frame_index_offset: Option<FxValue>,
    pub texture_fraction: Option<FxValue>,
    pub speed_u: Option<FxValue>,
    pub variance_v: Option<FxValue>,
}

/// A strip from a particle back to where it came from, facing the camera.
#[derive(Debug, Clone, PartialEq)]
pub struct FxLineDef {
    /// Whether it has a width of its own. Otherwise it is a thin part of its length.
    pub is_quad: bool,
    pub blend_mode: i32,
    pub length: Option<FxValue>,
    pub length_multiplier: Option<FxValue>,
    pub width: Option<FxValue>,
    pub width_multiplier: Option<FxValue>,
    pub color1: Option<FxValue>,
    pub color2: Option<FxValue>,
    pub color3: Option<FxValue>,
    /// At the particle.
    pub start_color: Option<FxValue>,
    pub end_color: Option<FxValue>,
    pub rgb_multiplier: Option<FxValue>,
    pub alpha_multiplier: Option<FxValue>,
    pub alpha_threshold: Option<FxValue>,
}

/// A piece of a strip, from A to B.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FxSegment {
    pub a: Vector3,
    pub b: Vector3,
    /// From the middle to the edge, at each end.
    pub half_a: Vector3,
    pub half_b: Vector3,
    pub color_a: Vector4,
    pub color_b: Vector4,
    pub u0: f32,
    pub u1: f32,
    pub v0: f32,
    pub frame: f32,
    pub alpha_threshold: f32,
    pub alpha_fade_threshold: f32,
}

/// A direction across another, facing the camera.
pub fn across(along: Vector3, to_eye: Vector3) -> Vector3 {
    let mut direction = along.cross(to_eye);
    if direction.length_squared() < 1e-10 {
        direction = along.cross(if along.y.abs() < 0.99 { Vector3::UNIT_Y } else { Vector3::UNIT_X });
    }
    direction.normalize()
}

impl Default for FxTracerDef {
    fn default() -> Self {
        Self {
            texture: 0,
            blend_mode: 2,
            orientation: 1,
            columns: 1,
            total_frames: 1,
            concurrent_segments: 100,
            segment_interval: 0.0,
            segment_duration: 1.0,
            fade_out_time: 0.0,
            attached_uv: true,
            premultiply_alpha: false,
            width: None,
            width_multiplier: None,
            start_fade: None,
            end_fade: None,
            color1: None,
            color2: None,
            color3: None,
            rgb_multiplier: None,
            alpha_multiplier: None,
            alpha_threshold: None,
            alpha_fade_threshold: None,
            frame_index: None,
            frame_index_offset: None,
            texture_fraction: None,
            speed_u: None,
            variance_v: None,
        }
    }
}

/// What all segments of a trail have in common.
struct Trail<'a> {
    points: Vec<Point>,
    width: f32,
    color: Vector4,
    start_fade: f32,
    end_fade: f32,
    fraction: f32,
    scroll: f32,
    variance: f32,
    is_attached: bool,
    seed: u32,
    eye: Vector3,
    template: &'a FxSegment,
}

struct Point {
    position: Vector3,
    axis: Vector3,
    travel: Vector3,
    index: u32,
}

impl From<&FxTrailPoint> for Point {
    fn from(point: &FxTrailPoint) -> Self {
        Self { position: point.position, axis: point.axis, travel: point.travel, index: point.index }
    }
}

impl FxTracerDef {
    pub(super) fn read(values: &Values) -> Self {
        Self {
            texture: values.int("texture", 0),
            blend_mode: values.int("blendMode", 2),
            orientation: values.int("orientation", 1),
            columns: values.int("columns", 1).max(1),
            total_frames: values.int("totalFrames", 1).max(1),
            concurrent_segments: values.int("concurrentSegments", 100).clamp(1, 1000),
            segment_interval: values.float("segmentInterval", 0.0),
            segment_duration: values.float("segmentDuration", 1.0),
            fade_out_time: values.float("fadeOutTime", 0.0),
            attached_uv: values.bool("attachedUV", true),
            premultiply_alpha: values.bool("premultiplyAlpha", false),
            width: values.property("width"),
            width_multiplier: values.property("widthMultiplier"),
            start_fade: values.property("startFadeEndpoint"),
            end_fade: values.property("endFadeEndpoint"),
            color1: values.property("color1"),
            color2: values.property("color2"),
            color3: values.property("color3"),
            rgb_multiplier: values.property("rgbMultiplier"),
            alpha_multiplier: values.property("alphaMultiplier"),
            alpha_threshold: values.property("alphaThreshold"),
            alpha_fade_threshold: values.property("alphaFadeThreshold"),
            frame_index: values.property("frameIndex"),
            frame_index_offset: values.property("frameIndexOffset"),
            texture_fraction: values.property("textureFraction"),
            speed_u: values.property("speedU"),
            variance_v: values.property("varianceV"),
        }
    }

    /// Adds the pieces of a particle's trail, the oldest first.
    pub fn segments(&self, at: &FxParticleOutput, eye: Vector3, host: &dyn FxHost, output: &mut Vec<FxSegment>) {
        let points = at.particle.trail();
        let Some(last) = points.last() else { return };
        let context = &at.context(host);
        let width = scalar(&self.width, context, 1.0) * scalar(&self.width_multiplier, context, 1.0);
        let multipliers = (&self.rgb_multiplier, &self.alpha_multiplier);
        let color = at.color(context, [&self.color1, &self.color2], vector4(&self.color3, context), multipliers);
        if width == 0.0 || width.is_nan() || color.w <= 0.0 {
            return;
        }

        let mut points: Vec<Point> = points.iter().map(Point::from).collect();
        points.push(Point {
            position: at.position,
            axis: transform_normal(Vector3::UNIT_Z, at.node.world()).normalize(),
            travel: at.travel(),
            index: last.index.wrapping_add(1),
        });
        let trail = Trail {
            points,
            width,
            color,
            start_fade: scalar(&self.start_fade, context, 0.0) / 100.0,
            end_fade: scalar(&self.end_fade, context, 0.0) / 100.0,
            fraction: scalar(&self.texture_fraction, context, 0.1),
            scroll: scalar(&self.speed_u, context, 0.0) * context.particle_age,
            variance: scalar(&self.variance_v, context, 0.0),
            is_attached: self.attached_uv,
            seed: context.seed,
            eye,
            template: &self.template(context),
        };
        match self.orientation {
            4 => [2, 3].iter().for_each(|&orientation| trail.add_segments(orientation, output)),
            orientation => trail.add_segments(orientation, output),
        }
    }

    fn template(&self, context: &FxEvalContext) -> FxSegment {
        FxSegment {
            frame: scalar(&self.frame_index, context, 0.0) + scalar(&self.frame_index_offset, context, 0.0),
            alpha_threshold: scalar(&self.alpha_threshold, context, 0.0) / 255.0,
            alpha_fade_threshold: scalar(&self.alpha_fade_threshold, context, 0.0) / 255.0,
            ..FxSegment::default()
        }
    }
}

impl Trail<'_> {
    fn add_segments(&self, orientation: i32, output: &mut Vec<FxSegment>) {
        for (i, pair) in self.points.windows(2).enumerate() {
            let [a, b] = pair else { continue };
            if a.position.distance_squared(b.position) < 1e-12 {
                continue;
            }
            let index = a.index;
            output.push(FxSegment {
                a: a.position,
                b: b.position,
                half_a: self.half(orientation, a),
                half_b: self.half(orientation, b),
                color_a: self.color_at(i),
                color_b: self.color_at(i + 1),
                u0: self.u(i, a),
                u1: self.u(i + 1, b),
                v0: if self.variance != 0.0 { self.variance * hash_signed(self.seed, index) } else { 0.0 },
                ..self.template.clone()
            });
        }
    }

    fn half(&self, orientation: i32, point: &Point) -> Vector3 {
        let direction = match orientation {
            1 => point.axis,
            2 => Vector3::UNIT_Y,
            3 => Vector3::UNIT_X,
            5 => Vector3::ONE.normalize(),
            _ => across(point.travel, self.eye - point.position),
        };
        direction * (self.width * 0.5)
    }

    /// The colour at a point, which fades towards the ends.
    fn color_at(&self, i: usize) -> Vector4 {
        let t = i as f32 / (self.points.len() - 1) as f32;
        let mut fade = 1.0;
        if self.start_fade > 0.0 {
            fade *= (t / self.start_fade).clamp(0.0, 1.0);
        }
        if self.end_fade > 0.0 {
            fade *= ((1.0 - t) / self.end_fade).clamp(0.0, 1.0);
        }
        Vector4 { w: self.color.w * fade, ..self.color }
    }

    fn u(&self, i: usize, point: &Point) -> f32 {
        let position = if self.is_attached {
            let last = self.points.len() - 1;
            (last - i) as f32 / last as f32
        } else {
            point.index as i32 as f32
        };
        position * self.fraction + self.scroll
    }
}

impl Default for FxLineDef {
    fn default() -> Self {
        Self {
            is_quad: false,
            blend_mode: 2,
            length: None,
            length_multiplier: None,
            width: None,
            width_multiplier: None,
            color1: None,
            color2: None,
            color3: None,
            start_color: None,
            end_color: None,
            rgb_multiplier: None,
            alpha_multiplier: None,
            alpha_threshold: None,
        }
    }
}

impl FxLineDef {
    pub(super) fn read(values: &Values) -> Self {
        Self {
            is_quad: values.view.action.r#type == 602,
            blend_mode: values.int("blendMode", 2),
            length: values.property("length"),
            length_multiplier: values.property("lengthMultiplier"),
            width: values.property("width"),
            width_multiplier: values.property("widthMultiplier"),
            color1: values.property("color1"),
            color2: values.property("color2"),
            color3: values.property("color3"),
            start_color: values.property("startColor"),
            end_color: values.property("endColor"),
            rgb_multiplier: values.property("rgbMultiplier"),
            alpha_multiplier: values.property("alphaMultiplier"),
            alpha_threshold: values.property("alphaThreshold"),
        }
    }

    /// None if there is nothing to draw. B is at the particle.
    pub fn evaluate(&self, at: &FxParticleOutput, eye: Vector3, host: &dyn FxHost) -> Option<FxSegment> {
        let context = &at.context(host);
        let length = scalar(&self.length, context, 1.0) * scalar(&self.length_multiplier, context, 1.0);
        let multipliers = (&self.rgb_multiplier, &self.alpha_multiplier);
        // Unlike those of other appearances, the third colour can't be brighter than 1
        let third = clamp01(vector4(&self.color3, context));
        let color = at.color(context, [&self.color1, &self.color2], third, multipliers);
        if length == 0.0 || length.is_nan() || color.w <= 0.0 {
            return None;
        }

        let width = if self.is_quad {
            scalar(&self.width, context, 1.0) * scalar(&self.width_multiplier, context, 1.0)
        } else {
            max(length.abs() * 0.015, 0.005)
        };
        let direction = at.travel();
        let half = across(direction, eye - at.position) * (width * 0.5);
        Some(FxSegment {
            a: at.position - direction * length,
            b: at.position,
            half_a: half,
            half_b: half,
            color_a: color * clamp01(vector4(&self.end_color, context)),
            color_b: color * clamp01(vector4(&self.start_color, context)),
            u0: 0.0,
            u1: 1.0,
            alpha_threshold: scalar(&self.alpha_threshold, context, 0.0) / 255.0,
            ..FxSegment::default()
        })
    }
}
