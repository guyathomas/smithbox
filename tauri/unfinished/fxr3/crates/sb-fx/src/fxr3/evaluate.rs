use super::curve::max;
use super::{FxrCurve, FxrKeyframe, FxrPropertyFunction as Function};
use std::f32::consts::PI;
use std::sync::LazyLock;

/// Values over time, as fxr-main has them, without modifiers.
impl FxrCurve {
    /// The position of the last keyframe, 0 for constants.
    pub fn sequence_duration(&self) -> f32 {
        if self.function == Function::ComponentHermite {
            duration(self.component_keyframes.iter().flatten().flatten())
        } else {
            duration(&self.keyframes)
        }
    }

    /// The value of each component. Only correct for the curve as stored: `scale_component` also scales the tangents of
    /// Hermite, which are angles.
    pub fn evaluate(&self, position: f32) -> Vec<f32> {
        let components = self.components();
        if matches!(self.function, Function::Zero | Function::One | Function::Constant) {
            return (0..components).map(|i| self.constant.as_ref().map_or(0.0, |list| at(list, i))).collect();
        }

        let is_component = self.function == Function::ComponentHermite;
        if !is_component && self.keyframes.is_empty() {
            return vec![0.0; components];
        }
        let mut position = position;
        if self.r#loop {
            let duration = self.sequence_duration();
            if duration == 0.0 {
                // As in the games
                return vec![f32::NAN; components];
            }
            position %= duration;
        }

        if is_component {
            return (0..components)
                .map(|i| {
                    let Some(keyframes) = self.component_keyframes.as_ref().and_then(|lists| lists.get(i)) else {
                        return 0.0;
                    };
                    let Some(last) = keyframes.last() else { return 0.0 };
                    // Each component is a curve of its own that doesn't loop
                    if position > duration(keyframes) {
                        at(&last.value, 0)
                    } else {
                        hermite(keyframes, position, 0)
                    }
                })
                .collect();
        }

        if !self.r#loop && position > self.sequence_duration() {
            return (0..components).map(|i| self.keyframes.last().map_or(0.0, |k| at(&k.value, i))).collect();
        }
        let interpolate = match self.function {
            Function::Stepped => stepped,
            Function::Linear => linear,
            Function::Bezier => bezier,
            Function::Hermite => hermite,
            _ => return vec![0.0; components],
        };
        (0..components).map(|i| interpolate(&self.keyframes, position, i)).collect()
    }
}

fn at(list: &[f32], index: usize) -> f32 {
    list.get(index).copied().unwrap_or(0.0)
}

fn tangent(list: &Option<Vec<f32>>, index: usize) -> f32 {
    list.as_ref().map_or(0.0, |list| at(list, index))
}

fn duration<'a>(keyframes: impl IntoIterator<Item = &'a FxrKeyframe>) -> f32 {
    keyframes.into_iter().fold(0.0, |duration, keyframe| max(duration, keyframe.position))
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Interpolates between the keyframes on either side of a position, which it gets with how far it is from one to the
/// other. Keyframes that are before an earlier one are skipped.
fn between(
    keyframes: &[FxrKeyframe],
    position: f32,
    component: usize,
    interpolate: impl FnOnce(&FxrKeyframe, &FxrKeyframe, f32) -> f32,
) -> f32 {
    if let [keyframe] = keyframes {
        return at(&keyframe.value, component);
    }
    let (mut previous, mut next) = (None, None);
    let mut furthest = f32::NEG_INFINITY;
    for keyframe in keyframes {
        if keyframe.position < furthest {
            continue;
        }
        furthest = keyframe.position;
        if keyframe.position <= position {
            previous = Some(keyframe);
        } else {
            next = Some(keyframe);
            break;
        }
    }
    match (previous, next) {
        (Some(a), Some(b)) => interpolate(a, b, (position - a.position) / (b.position - a.position)),
        (Some(keyframe), None) | (None, Some(keyframe)) => at(&keyframe.value, component),
        (None, None) => 0.0,
    }
}

fn stepped(keyframes: &[FxrKeyframe], position: f32, i: usize) -> f32 {
    let nearest = keyframes.iter().take_while(|k| k.position <= position).last();
    // fxr-main has no value before the first keyframe
    nearest.or(keyframes.first()).map_or(0.0, |k| at(&k.value, i))
}

fn linear(keyframes: &[FxrKeyframe], position: f32, i: usize) -> f32 {
    between(keyframes, position, i, |a, b, t| lerp(at(&a.value, i), at(&b.value, i), t))
}

/// The first control point is that of the keyframe before, the second that of the one after.
fn bezier(keyframes: &[FxrKeyframe], position: f32, i: usize) -> f32 {
    between(keyframes, position, i, |a, b, t| {
        let (p0, p3) = (at(&a.value, i), at(&b.value, i));
        let (p1, p2) = (p0 + tangent(&a.r#in, i) / 3.0, p3 - tangent(&b.out, i) / 3.0);
        let k = 1.0 - t;
        k * (k * k * p0 + 3.0 * t * (k * p1 + t * p2)) + t * t * t * p3
    })
}

/// fxr-main's approximation of what the games do: the two tangents of the keyframe before are angles, which blend nine
/// easing curves.
fn hermite(keyframes: &[FxrKeyframe], position: f32, i: usize) -> f32 {
    between(keyframes, position, i, |a, b, t| {
        let angles = (tangent(&a.r#in, i) / PI * 2.0, tangent(&a.out, i) / PI * 2.0);
        lerp(at(&a.value, i), at(&b.value, i), approximate_hermite(angles.0, angles.1, t))
    })
}

static EASINGS: LazyLock<[Easing; 9]> = LazyLock::new(|| {
    [
        Easing::new(0.3, 0.1, 0.7, 0.9),
        Easing::new(0.135, 0.135, 0.525, 1.0),
        Easing::new(0.015, 0.675, 0.33, 1.0),
        Easing::new(0.475, 0.0, 0.865, 0.865),
        Easing::new(0.0, 0.0, 1.0, 1.0),
        Easing::new(0.015, 0.9, 0.5, 0.5),
        Easing::new(0.71, 0.0, 0.985, 0.37),
        Easing::new(0.525, 0.525, 0.965, 0.07),
        Easing::new(0.065, 1.4, 0.935, -0.4),
    ]
});

fn approximate_hermite(t1: f32, t2: f32, x: f32) -> f32 {
    let (t1, t2) = (t1 * 2.0, t2 * 2.0);
    let column = (t1.floor() as i32).clamp(0, 1);
    let row = (t2.floor() as i32).clamp(0, 1);
    let first = (column + 3 * row) as usize;
    let t = t1 - column as f32;
    let ease = |index: usize| EASINGS[index].ease(x);
    lerp(lerp(ease(first), ease(first + 1), t), lerp(ease(first + 3), ease(first + 4), t), t2 - row as f32)
}

/// `cubic-bezier` of CSS.
struct Easing {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    samples: [f32; Self::SAMPLES],
}

impl Easing {
    const SAMPLES: usize = 11;
    const STEP: f32 = 1.0 / (Self::SAMPLES - 1) as f32;

    fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        let samples = std::array::from_fn(|i| Self::point(x1, x2, i as f32 * Self::STEP));
        Self { x1, y1, x2, y2, samples }
    }

    fn point(a: f32, b: f32, t: f32) -> f32 {
        t * ((t + 3.0 * (a - b) * t + (3.0 * b - 6.0 * a)) * t + 3.0 * a)
    }

    fn slope(a: f32, b: f32, t: f32) -> f32 {
        3.0 * (t * (t + 3.0 * (a - b) * t + 2.0 * (b - 2.0 * a)) + a)
    }

    fn ease(&self, x: f32) -> f32 {
        if x == 0.0 || x == 1.0 || (self.x1 == self.y1 && self.x2 == self.y2) {
            x
        } else {
            Self::point(self.y1, self.y2, self.find(x))
        }
    }

    /// Where on the curve X has the value.
    fn find(&self, x: f32) -> f32 {
        let (x1, x2) = (self.x1, self.x2);
        let mut start = 0.0;
        let mut sample = 1;
        while sample != Self::SAMPLES - 1 && self.samples[sample] <= x {
            start += Self::STEP;
            sample += 1;
        }
        sample -= 1;

        let mut t = start + (x - self.samples[sample]) * Self::STEP / (self.samples[sample + 1] - self.samples[sample]);
        let slope = Self::slope(x1, x2, t);
        if slope == 0.0 {
            return t;
        }
        if slope >= 1e-3 {
            for _ in 0..4 {
                let slope = Self::slope(x1, x2, t);
                if slope == 0.0 {
                    return t;
                }
                t -= (Self::point(x1, x2, t) - x) / slope;
            }
            return t;
        }

        let (mut low, mut high) = (start, start + Self::STEP);
        for _ in 0..10 {
            t = low + (high - low) / 2.0;
            let error = Self::point(x1, x2, t) - x;
            if error > 0.0 {
                high = t;
            } else {
                low = t;
            }
            if error.abs() <= 1e-7 || error.is_nan() {
                break;
            }
        }
        t
    }
}
