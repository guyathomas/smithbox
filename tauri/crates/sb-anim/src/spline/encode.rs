//! Encodes sampled tracks as the games' own cutscene clips are: 16-bit positions, scales and float splines.
//!
//! In each block a channel is left out if it keeps its default (position 0, scale 1, no rotation), stored once if it
//! doesn't move, and otherwise fitted with a clamped B-spline of degree 3, or 1 if that takes fewer control points,
//! with as few control points as keep every sample within tolerance. A block's last frame is the next block's first.
//!
//! What is measured is what plays: control points as the file will hold them, evaluated as [`SplineBlocks`] does.
//!
//! [`SplineBlocks`]: super::SplineBlocks

use super::decode::{three_comp40, Basis, Knots, THREE_COMP40_STEP};
use super::layout::{self, Block, FloatTrack, RotationGroup, ScalarGroup, TransformTrack};
use super::{FLOAT_BITS16, FLOAT_SPLINE, FLOAT_STATIC, SPLINE_X, STATIC_X, THREE_COMP40, UNCOMPRESSED};
use crate::edit::SplineContent;
use crate::transform::same_hemisphere;
use crate::QsTransform;
use sb_io::{Error, Quaternion, Result, Vector3};

/// How rotations are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RotationFormat {
    /// 5 bytes: three components of 12 bits, about 0.03 degrees apart. Nearly every character clip from Dark Souls 3 on
    /// has it. The rotation tolerance has to stay above what it can hold, about 0.0003.
    ThreeComp40,
    /// 16 bytes, as in every cutscene camera of Elden Ring.
    #[default]
    Uncompressed,
}

/// How closely a clip is kept. The defaults are tighter than Havok's own (0.01 for positions, 0.001 for rotations),
/// because a cutscene camera magnifies its errors over distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplineEncodeSettings {
    /// 2 to 256: knots are bytes. The games' own cutscenes use 256.
    pub max_frames_per_block: usize,
    /// In world units.
    pub position_tolerance: f32,
    /// In radians, between the quaternions, which is half the angle between the rotations: 0.0001 allows a rotation
    /// that is off by 0.0002 radians or 0.011 degrees.
    pub rotation_tolerance: f32,
    pub scale_tolerance: f32,
    /// For float tracks, such as a camera's field of view in radians.
    pub float_tolerance: f32,
    /// How often each frame is sampled. The game plays more frames a second than a clip holds, so what lies between
    /// frames is seen too.
    pub samples_per_frame: usize,
    pub rotation_format: RotationFormat,
}

impl Default for SplineEncodeSettings {
    fn default() -> Self {
        Self {
            max_frames_per_block: 256,
            position_tolerance: 0.0005,
            rotation_tolerance: 0.0001,
            scale_tolerance: 0.0005,
            float_tolerance: 0.00005,
            samples_per_frame: 2,
            rotation_format: RotationFormat::Uncompressed,
        }
    }
}

impl SplineEncodeSettings {
    /// For character clips: rotations as the games' own have them, so that a clip keeps about its size, and tolerances
    /// that hold a character's bones (a millimetre, about a tenth of a degree) rather than a camera's.
    pub fn for_character_clips() -> Self {
        Self {
            position_tolerance: 0.001,
            rotation_tolerance: 0.001,
            scale_tolerance: 0.001,
            rotation_format: RotationFormat::ThreeComp40,
            ..Self::default()
        }
    }
}

/// How much there is of a new clip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipShape {
    pub frame_count: usize,
    pub track_count: usize,
    pub float_count: usize,
    /// In seconds.
    pub frame_duration: f32,
}

impl ClipShape {
    /// The most transforms and floats a new clip may have: half an hour of 600 tracks at 30 frames a second.
    const MAX_VALUES: usize = 1 << 25;

    /// The counts often come from the clip that is to be replaced. If that is damaged, they could keep the encoder busy
    /// for days.
    pub(crate) fn check(&self) -> Result<()> {
        let values_per_frame = self.track_count.saturating_add(self.float_count).max(1);
        if self.frame_count.saturating_mul(values_per_frame) > Self::MAX_VALUES {
            return Err(Error::invalid_operation(format!(
                "A clip of {} frames and {} tracks is too large.",
                self.frame_count, self.track_count
            )));
        }
        Ok(())
    }
}

/// An encoded clip, and how well it holds what was sampled.
#[derive(Debug, Clone, PartialEq)]
pub struct EncodedClip {
    pub content: SplineContent,
    /// How many positions, rotations, scales and float tracks of blocks couldn't be held within tolerance at every
    /// sample, even with the shortest blocks. They are stored as closely as the format allows.
    pub missed_groups: usize,
    /// The largest error over its tolerance. Above 1 the format can't hold the clip as asked, such as a camera that
    /// moves metres in a frame, for which 16 bits are too coarse. An uncompressed clip is then the faithful choice.
    pub worst_error_ratio: f64,
}

/// Below this, the blocks' headers cost more than shorter ranges save.
const MIN_FRAMES_PER_BLOCK: usize = 16;

/// Encodes a clip from functions that give a track's transform and a float track's value at any time in frames from 0
/// to the last frame.
///
/// They are called block by block, track by track, with the time going up from the start of the block to its last
/// frame, which is also the first of the next block. All of it is repeated with shorter blocks if the tolerance isn't
/// met.
pub fn encode(
    shape: ClipShape,
    mut sample_transform: impl FnMut(usize, f32) -> QsTransform,
    mut sample_float: impl FnMut(usize, f32) -> f32,
    settings: &SplineEncodeSettings,
) -> Result<EncodedClip> {
    if !(2..=256).contains(&settings.max_frames_per_block) {
        return Err(Error::invalid_operation("MaxFramesPerBlock must be 2 to 256."));
    }
    if shape.frame_count < 1 {
        return Err(Error::invalid_operation("A clip needs at least one frame."));
    }
    shape.check()?;

    // 16-bit values are spread over the range of their block, so a channel that travels far within one block can't be
    // stored within tolerance: a camera flying 190 m in 256 frames has steps of 3 mm. Shorter blocks have shorter
    // ranges.
    let mut size = settings.max_frames_per_block;
    let mut best: Option<EncodedClip> = None;
    loop {
        let clip = encode_blocks(shape, &mut sample_transform, &mut sample_float, settings, size)?;
        let ratio = clip.worst_error_ratio;
        if best.as_ref().is_none_or(|best| ratio < best.worst_error_ratio) {
            best = Some(clip);
        }
        if ratio <= 1.0 || size <= MIN_FRAMES_PER_BLOCK {
            return Ok(best.expect("set by the first round at the latest"));
        }
        size = (size / 2).max(MIN_FRAMES_PER_BLOCK);
    }
}

fn encode_blocks(
    shape: ClipShape,
    sample_transform: &mut impl FnMut(usize, f32) -> QsTransform,
    sample_float: &mut impl FnMut(usize, f32) -> f32,
    settings: &SplineEncodeSettings,
    max_frames_per_block: usize,
) -> Result<EncodedClip> {
    let samples_per_frame = settings.samples_per_frame.max(1);
    let span = max_frames_per_block - 1;
    let block_count = (shape.frame_count - 1).div_ceil(span).max(1);
    let mut fitter = Fitter::default();

    // The last rotation of each track, carried from block to block
    let mut previous = vec![None; shape.track_count];
    let mut blocks = Vec::with_capacity(block_count);
    let mut position: [Vec<f64>; 3] = Default::default();
    let mut rotation: [Vec<f64>; 4] = Default::default();
    let mut scale: [Vec<f64>; 3] = Default::default();

    for block in 0..block_count {
        let first = block * span;
        let frames = (span + 1).min(shape.frame_count - first);
        fitter.start_block(frames, samples_per_frame);
        let time = |i: usize| (first as f64 + i as f64 / samples_per_frame as f64) as f32;
        let samples = (frames - 1) * samples_per_frame + 1;

        let mut encoded = Block::default();
        for (track, previous) in previous.iter_mut().enumerate() {
            position.iter_mut().chain(&mut rotation).chain(&mut scale).for_each(Vec::clear);
            for i in 0..samples {
                let transform = sample_transform(track, time(i));
                push(&mut position, components(transform.translation));
                push(&mut rotation, rotation_components(same_hemisphere(transform.rotation, previous)));
                push(&mut scale, components(transform.scale));
            }
            encoded.transforms.push(TransformTrack {
                position: fitter.encode_scalars(&position, Some(0.0), settings.position_tolerance.into()),
                rotation: fitter.encode_rotation(
                    &rotation,
                    settings.rotation_tolerance.into(),
                    settings.rotation_format,
                ),
                scale: fitter.encode_scalars(&scale, Some(1.0), settings.scale_tolerance.into()),
            });
        }

        for track in 0..shape.float_count {
            let values: Vec<f64> = (0..samples).map(|i| sample_float(track, time(i)).into()).collect();
            let group = fitter.encode_scalars(&[values], None, settings.float_tolerance.into());
            // Float tracks of the games always have data
            encoded.floats.push(if group.is_spline() {
                FloatTrack { mask: FLOAT_SPLINE | FLOAT_BITS16, static_value: 0.0, spline: Some(group) }
            } else {
                FloatTrack { mask: FLOAT_STATIC | FLOAT_BITS16, static_value: group.static_values[0], spline: None }
            });
        }
        blocks.push(encoded);
    }

    let written = layout::write(&blocks)?;
    let block_duration = span as f32 * shape.frame_duration;
    Ok(EncodedClip {
        content: SplineContent {
            duration: (shape.frame_count - 1) as f32 * shape.frame_duration,
            transform_track_count: shape.track_count,
            float_track_count: shape.float_count,
            frame_count: shape.frame_count,
            block_count,
            max_frames_per_block,
            mask_and_quantization_size: written.mask_and_quantization_size,
            block_duration,
            block_inverse_duration: if block_duration > 0.0 { 1.0 / block_duration } else { 0.0 },
            frame_duration: shape.frame_duration,
            data: written.data,
            block_offsets: written.block_offsets,
            float_block_offsets: written.float_block_offsets,
        },
        missed_groups: fitter.missed_groups,
        worst_error_ratio: fitter.worst_error_ratio,
    })
}

fn components(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn rotation_components(q: Quaternion) -> [f32; 4] {
    [q.x, q.y, q.z, q.w]
}

fn push<const N: usize>(channels: &mut [Vec<f64>; N], values: [f32; N]) {
    for (channel, value) in channels.iter_mut().zip(values) {
        channel.push(value.into());
    }
}

/// The rotation that four channels have at one place.
fn rotation_at(channels: &[Vec<f64>], i: usize) -> [f64; 4] {
    std::array::from_fn(|c| channels[c][i])
}

/// What a group of channels that move together is, which decides how its control points are stored and its error is
/// measured.
#[derive(Clone, Copy)]
enum Kind {
    Scalars,
    Rotation(RotationFormat),
}

/// A spline that was fitted to a group of channels.
struct Fit {
    curve: Curve,
    /// For each channel.
    control_points: Vec<Vec<f64>>,
    error: f64,
}

/// Encodes the channels of one block after another.
#[derive(Default)]
struct Fitter {
    /// The frames of the block.
    frames: usize,
    samples_per_frame: usize,
    missed_groups: usize,
    worst_error_ratio: f64,
}

impl Fitter {
    fn start_block(&mut self, frames: usize, samples_per_frame: usize) {
        (self.frames, self.samples_per_frame) = (frames, samples_per_frame);
    }

    /// `default` is what a component that is left out counts as, or None if every component has to be stored.
    fn encode_scalars(&mut self, channels: &[Vec<f64>], default: Option<f64>, tolerance: f64) -> ScalarGroup {
        let mut group = ScalarGroup { bits16: true, ..ScalarGroup::default() };
        let mut moving = Vec::new();
        for (c, channel) in channels.iter().enumerate() {
            let (low, high) = range(channel);
            if high - low <= tolerance {
                // Left out only if every sample is within tolerance of the default, not just the middle of them
                let is_default =
                    |default: f64| (low - default).abs() <= tolerance && (high - default).abs() <= tolerance;
                if !default.is_some_and(is_default) {
                    group.flags |= STATIC_X << c;
                    group.static_values[c] = ((low + high) / 2.0) as f32;
                }
            } else {
                group.flags |= SPLINE_X << c;
                moving.push(c);
            }
        }
        if moving.is_empty() {
            return group;
        }

        let samples: Vec<&[f64]> = moving.iter().map(|&c| channels[c].as_slice()).collect();
        let fit = self.fit(&samples, tolerance, Kind::Scalars);
        group.degree = fit.curve.degree as u8;
        group.values = vec![[0; 3]; fit.curve.count];
        for (&c, points) in moving.iter().zip(&fit.control_points) {
            let quantized = Quantized::new(points);
            (group.min[c], group.max[c]) = (quantized.min, quantized.max);
            for (values, code) in group.values.iter_mut().zip(quantized.codes) {
                values[c] = code;
            }
        }
        group.knots = fit.curve.knots;
        group
    }

    fn encode_rotation(&mut self, channels: &[Vec<f64>; 4], tolerance: f64, format: RotationFormat) -> RotationGroup {
        let mut group = RotationGroup { quantization: format.number(), ..RotationGroup::default() };
        let samples = || (0..channels[0].len()).map(|i| rotation_at(channels, i));

        // Static if every sample is within tolerance of the mean rotation as stored
        let average = |channel: &Vec<f64>| channel.iter().fold(0.0, |sum, v| sum + v) / channel.len() as f64;
        let [x, y, z, w] = channels.each_ref().map(|channel| average(channel) as f32);
        let mean = rotation_components(Quaternion::new(x, y, z, w).normalize()).map(f64::from);
        let stored = format.round_trip(mean);
        if samples().all(|sample| angle(stored, sample) <= tolerance) {
            // Left out only if every sample is within tolerance of no rotation too. The mean being near it isn't
            // enough.
            if !samples().all(|sample| angle([0.0, 0.0, 0.0, 1.0], sample) <= tolerance) {
                group.flags = 0x0F;
                format.write(&mut group.points, mean);
            }
            return group;
        }

        let fit = self.fit(&channels.each_ref().map(Vec::as_slice), tolerance, Kind::Rotation(format));
        group.flags = 0xF0;
        group.degree = fit.curve.degree as u8;
        for i in 0..fit.curve.count {
            format.write(&mut group.points, rotation_at(&fit.control_points, i));
        }
        group.knots = fit.curve.knots;
        group
    }

    /// The spline with the fewest control points, of degree 3 or 1, that keeps the channels within tolerance once it is
    /// stored.
    fn fit(&mut self, channels: &[&[f64]], tolerance: f64, kind: Kind) -> Fit {
        let frames = self.frames;
        let mut best: Option<Fit> = None;
        for degree in [3, 1] {
            if frames < degree + 1 {
                continue;
            }
            let try_count = |count: usize| {
                let curve = Curve::new(frames, count, degree, self.samples_per_frame);
                let control_points = curve.solve(channels);
                let error = curve.error(channels, &kind.stored(&control_points), kind, Some(tolerance));
                (error <= tolerance).then_some(Fit { curve, control_points, error })
            };

            // The error falls roughly as the control points grow, so this finds about the first number that fits. If
            // none it looks at does, it ends with one for each frame.
            let (mut low, mut high) = (degree + 1, frames);
            let mut found: Option<Fit> = None;
            while low < high {
                let middle = (low + high) / 2;
                if let Some(fit) = try_count(middle) {
                    found = Some(fit);
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            if let Some(fit) = found.or_else(|| try_count(low)) {
                if best.as_ref().is_none_or(|best| fit.curve.count < best.curve.count) {
                    best = Some(fit);
                }
            }
        }

        let fit = best.unwrap_or_else(|| {
            self.missed_groups += 1;
            self.fit_whole_frames(channels, kind)
        });
        let ratio = if tolerance > 0.0 { fit.error / tolerance } else { 0.0 };
        self.worst_error_ratio = max(self.worst_error_ratio, ratio);
        fit
    }

    /// A control point on each frame's own value, joined by straight lines, so that at least every whole frame is as
    /// close as the storage allows. For what no spline holds within tolerance: values too coarse, or motion between the
    /// frames that knots on frames can't follow.
    fn fit_whole_frames(&self, channels: &[&[f64]], kind: Kind) -> Fit {
        let degree = usize::from(self.frames > 1);
        let curve = Curve::new(self.frames, self.frames, degree, 1);
        let control_points: Vec<Vec<f64>> =
            channels.iter().map(|channel| channel.iter().step_by(self.samples_per_frame).copied().collect()).collect();
        // Its error at whole frames is that of the storage alone. Shorter blocks can lower it, while nothing in this
        // format can follow what is between the frames any closer.
        let whole: Vec<&[f64]> = control_points.iter().map(Vec::as_slice).collect();
        let error = curve.error(&whole, &kind.stored(&control_points), kind, None);
        Fit { curve, control_points, error }
    }
}

impl Kind {
    /// The control points as the file will give them back.
    fn stored(self, control_points: &[Vec<f64>]) -> Vec<Vec<f64>> {
        match self {
            Self::Scalars => control_points.iter().map(|points| Quantized::new(points).round_trip()).collect(),
            // Only the rounding to 32 bits is left out, which is far below any tolerance
            Self::Rotation(RotationFormat::Uncompressed) => control_points.to_vec(),
            Self::Rotation(format) => {
                let mut result = vec![Vec::new(); 4];
                for i in 0..control_points[0].len() {
                    let stored = format.round_trip(rotation_at(control_points, i));
                    for (channel, value) in result.iter_mut().zip(stored) {
                        channel.push(value);
                    }
                }
                result
            }
        }
    }
}

/// A clamped B-spline without its control points, and the weights those have at each sample.
struct Curve {
    degree: usize,
    /// The number of control points.
    count: usize,
    knots: Vec<u8>,
    /// For each sample, the last control point that acts on it, and the weights from there back.
    samples: Vec<(usize, [f64; 4])>,
    samples_per_frame: usize,
}

/// A row of a matrix whose entries are all within 3 places of the diagonal, which is in the middle.
type BandedRow = [f64; 7];

impl Curve {
    /// Degree + 1 knots at each end and the rest spread evenly. With at most as many control points as frames, they
    /// fall on different frames.
    fn new(frames: usize, count: usize, degree: usize, samples_per_frame: usize) -> Self {
        let last = frames - 1;
        let mut knots = vec![0; count + degree + 1];
        knots[count..].fill(last as u8);
        let segments = count - degree;
        for i in 1..segments {
            knots[degree + i] = ((i * last) as f64 / segments as f64).round_ties_even() as u8;
        }

        let mut curve = Self { degree, count, knots, samples: Vec::new(), samples_per_frame };
        curve.samples = (0..last * samples_per_frame + 1).map(|i| curve.weights(curve.time(i))).collect();
        curve
    }

    /// In frames from the start of the block.
    fn time(&self, sample: usize) -> f64 {
        sample as f64 / self.samples_per_frame as f64
    }

    /// The decoder's knot span and basis, in doubles.
    fn weights(&self, frame: f64) -> (usize, [f64; 4]) {
        let knot = |i: usize| f64::from(self.knots[i]);
        // The last knot that isn't after the frame, but not the one the spline ends with
        let inner = &self.knots[self.degree..=self.count];
        let span = self.degree + inner.partition_point(|&knot| f64::from(knot) <= frame).min(inner.len() - 1) - 1;

        let mut weights = [1.0, 0.0, 0.0, 0.0];
        for i in 1..=self.degree {
            for j in (0..i).rev() {
                let width = knot(span + i - j) - knot(span - j);
                let share = if width != 0.0 { (frame - knot(span - j)) / width } else { 0.0 };
                let part = weights[j] * share;
                weights[j + 1] += weights[j] - part;
                weights[j] = part;
            }
        }
        (span, weights)
    }

    /// The control points for each channel that come closest to its samples, by least squares.
    fn solve(&self, channels: &[&[f64]]) -> Vec<Vec<f64>> {
        let mut normal: Vec<BandedRow> = vec![[0.0; 7]; self.count];
        let mut right = vec![vec![0.0; self.count]; channels.len()];
        for (sample, (span, weights)) in self.samples.iter().enumerate() {
            let weights = &weights[..=self.degree];
            for (a, weight) in weights.iter().enumerate() {
                for (b, other) in weights.iter().enumerate() {
                    normal[span - a][3 + a - b] += weight * other;
                }
                for (right, channel) in right.iter_mut().zip(channels) {
                    right[span - a] += weight * channel[sample];
                }
            }
        }
        // A touch of damping keeps a control point no sample reaches from making the system singular
        for row in &mut normal {
            row[3] += 1e-12;
        }
        self.factorize(&mut normal);
        for values in &mut right {
            self.substitute(&normal, values);
        }
        right
    }

    /// Cholesky: turns the lower half of the matrix into L, for which L times its transpose is the matrix.
    fn factorize(&self, matrix: &mut [BandedRow]) {
        for i in 0..matrix.len() {
            let first = i.saturating_sub(self.degree);
            for j in first..=i {
                let mut sum = matrix[i][3 + j - i];
                for k in first..j {
                    sum -= matrix[i][3 + k - i] * matrix[j][3 + k - j];
                }
                matrix[i][3 + j - i] = if i == j { max(sum, 1e-300).sqrt() } else { sum / matrix[j][3] };
            }
        }
    }

    fn substitute(&self, factor: &[BandedRow], values: &mut [f64]) {
        for i in 0..values.len() {
            let mut sum = values[i];
            for k in i.saturating_sub(self.degree)..i {
                sum -= factor[i][3 + k - i] * values[k];
            }
            values[i] = sum / factor[i][3];
        }
        for i in (0..values.len()).rev() {
            let mut sum = values[i];
            for k in i + 1..=(i + self.degree).min(values.len() - 1) {
                sum -= factor[k][3 + i - k] * values[k];
            }
            values[i] = sum / factor[i][3];
        }
    }

    /// The largest error of the stored control points at any sample. Stops at the first one above the limit.
    fn error(&self, channels: &[&[f64]], stored: &[Vec<f64>], kind: Kind, limit: Option<f64>) -> f64 {
        match kind {
            Kind::Scalars => self.scalar_error(channels, stored, limit),
            Kind::Rotation(_) => self.rotation_error(channels, stored, limit),
        }
    }

    /// In the decoder's own floats: at the thousands of units of an AC6 map a float's step is 0.0002 or more, which
    /// alone can use up a tolerance below a millimetre.
    fn scalar_error(&self, channels: &[&[f64]], stored: &[Vec<f64>], limit: Option<f64>) -> f64 {
        let knots = Knots::new(self.degree as u8, self.knots.clone());
        let mut worst = 0.0;
        for sample in 0..self.samples.len() {
            let basis: Basis = knots.basis(self.time(sample) as f32, self.count).expect("the knots are in order");
            for (channel, points) in channels.iter().zip(stored) {
                let value = basis.weights().fold(0.0, |sum: f32, (point, weight)| sum + points[point] as f32 * weight);
                worst = max(worst, (f64::from(value) - channel[sample]).abs());
            }
            if limit.is_some_and(|limit| worst > limit) {
                break;
            }
        }
        worst
    }

    fn rotation_error(&self, channels: &[&[f64]], stored: &[Vec<f64>], limit: Option<f64>) -> f64 {
        let mut worst = 0.0;
        for (sample, (span, weights)) in self.samples.iter().enumerate() {
            let value: [f64; 4] = std::array::from_fn(|c| {
                weights[..=self.degree].iter().enumerate().fold(0.0, |sum, (i, w)| sum + stored[c][span - i] * w)
            });
            // Only the direction counts: the decoder doesn't normalize what it blends, so that even the games' own
            // rotations are a little short between their keys. But a blend near zero has no direction to trust.
            if length(value) < 0.5 {
                return f64::MAX;
            }
            worst = max(worst, angle(value, std::array::from_fn(|c| channels[c][sample])));
            if limit.is_some_and(|limit| worst > limit) {
                break;
            }
        }
        worst
    }
}

/// Values spread over 16 bits between the lowest and the highest one.
struct Quantized {
    min: f32,
    max: f32,
    codes: Vec<u16>,
}

impl Quantized {
    fn new(values: &[f64]) -> Self {
        let (low, high) = range(values);
        let (min, max) = (low as f32, high as f32);
        let range = f64::from(max) - f64::from(min);
        let code = |v: &f64| match range > 0.0 {
            true => ((v - f64::from(min)) / range * 65535.0).round_ties_even().clamp(0.0, 65535.0) as u16,
            false => 0,
        };
        Self { min, max, codes: values.iter().map(code).collect() }
    }

    /// The values as the decoder reads them.
    fn round_trip(&self) -> Vec<f64> {
        let value = |&code: &u16| (self.min + (self.max - self.min) * (f32::from(code) / 65535.0)).into();
        self.codes.iter().map(value).collect()
    }
}

/// The lowest and the highest value. NaN if any is.
fn range(values: &[f64]) -> (f64, f64) {
    values.iter().fold((f64::MAX, f64::MIN), |(low, high), &v| (min(low, v), max(high, v)))
}

impl RotationFormat {
    fn number(self) -> u8 {
        match self {
            Self::ThreeComp40 => THREE_COMP40,
            Self::Uncompressed => UNCOMPRESSED,
        }
    }

    /// A rotation as the file will give it back.
    fn round_trip(self, rotation: [f64; 4]) -> [f64; 4] {
        match self {
            Self::ThreeComp40 => rotation_components(three_comp40(pack_three_comp40(rotation))).map(f64::from),
            Self::Uncompressed => rotation.map(|v| f64::from(v as f32)),
        }
    }

    fn write(self, out: &mut Vec<u8>, rotation: [f64; 4]) {
        match self {
            Self::ThreeComp40 => out.extend_from_slice(&pack_three_comp40(rotation).to_le_bytes()[..5]),
            Self::Uncompressed => out.extend(rotation.iter().flat_map(|&v| (v as f32).to_le_bytes())),
        }
    }
}

/// The 40 bits of a rotation, which is normalized first. The component that is left out keeps its sign, so that the
/// quaternion isn't flipped: control points blend component by component, and a flipped one would turn the long way.
fn pack_three_comp40([x, y, z, mut w]: [f64; 4]) -> u64 {
    let mut length = length([x, y, z, w]);
    if length < 1e-12 {
        (w, length) = (1.0, 1.0);
    }
    let values = [x, y, z, w].map(|v| v / length);
    let largest = (1..4).fold(0, |largest, i| if values[i].abs() > values[largest].abs() { i } else { largest });

    let mut bits = (largest as u64) << 36;
    if values[largest] < 0.0 {
        bits |= 1 << 38;
    }
    let others = (0..4).filter(|&i| i != largest);
    for (i, shift) in others.zip([0, 12, 24]) {
        let code = (values[i] / f64::from(THREE_COMP40_STEP)).round_ties_even() as i64 + 0x7FF;
        bits |= (code.clamp(0, 0xFFF) as u64) << shift;
    }
    bits
}

fn length(q: [f64; 4]) -> f64 {
    (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt()
}

/// The angle between two quaternions, whatever their length and sign, which is half the angle between the rotations.
/// Quaternions without a length are as far apart as can be.
fn angle(a: [f64; 4], b: [f64; 4]) -> f64 {
    let (length_a, length_b) = (length(a), length(b));
    if length_a < 1e-12 || length_b < 1e-12 {
        return std::f64::consts::PI;
    }
    let a = a.map(|v| v / length_a);
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let sign = if dot < 0.0 { -1.0 / length_b } else { 1.0 / length_b };
    let b = b.map(|v| v * sign);
    // The arc cosine of a dot product near 1 would lose small angles
    let difference = std::array::from_fn(|i| a[i] - b[i]);
    let sum = std::array::from_fn(|i| a[i] + b[i]);
    2.0 * f64::atan2(length(difference), length(sum))
}

/// Math.Min: NaN if either is, and -0 below 0. Rust's own `min` gives the other value for NaN.
fn min(a: f64, b: f64) -> f64 {
    if a < b || a.is_nan() || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// Math.Max: NaN if either is, and 0 above -0.
fn max(a: f64, b: f64) -> f64 {
    if a > b || a.is_nan() || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_and_max_are_those_of_dotnet() {
        let cases = [(1.0, 2.0, 1.0, 2.0), (-0.0, 0.0, -0.0, 0.0), (0.0, 0.0, 0.0, 0.0), (-0.0, -0.0, -0.0, -0.0)];
        for (a, b, low, high) in cases {
            for (a, b) in [(a, b), (b, a)] {
                assert_eq!((min(a, b).to_bits(), max(a, b).to_bits()), (f64::to_bits(low), f64::to_bits(high)));
                assert!([min(a, f64::NAN), min(f64::NAN, a), max(a, f64::NAN), max(f64::NAN, a)]
                    .iter()
                    .all(|v| v.is_nan()));
            }
        }
    }
}
