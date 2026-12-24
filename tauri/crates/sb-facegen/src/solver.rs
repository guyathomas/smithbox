//! The maths of the character creators: from the values of the sliders to the coefficients of the model's modes, as the
//! games build a face ([`build`]), and back ([`fit`]), which turns a face into the sliders of another param or game.
//!
//! [`build`] follows FaceSouls (github.com/lexlayer93/FaceSouls), MIT licence, Copyright (c) lexlayer93. A control moves the
//! face along its direction until it has its value. Age and gender leave each other as they are. Caricature says how far the
//! face is from the average, apart from its age and gender. The race is always "All", as in the creators.
//!
//! Sliders have IDs: [`AGE`], [`GENDER`], [`CARICATURE`], 100 and up for the controls of the shape and 200 and up for those
//! of the texture.

use crate::ctl::{Ctl, LinearControl, Race};

pub const AGE: i32 = 10;
pub const GENDER: i32 = 20;
pub const CARICATURE: i32 = 30;

/// A model has two halves with modes and controls of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Shape,
    Texture,
}

impl Side {
    /// The slider ID of the side's first control.
    pub const fn first_control(self) -> i32 {
        match self {
            Self::Shape => 100,
            Self::Texture => 200,
        }
    }

    /// The number of the control that a slider ID stands for on this side.
    pub fn control(self, slider: i32) -> Option<usize> {
        usize::try_from(slider - self.first_control()).ok().filter(|number| *number < 100)
    }
}

/// The values at the two ends of a slider. `min` can be the larger one, as some sliders of the games go the other way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub min: f32,
    pub max: f32,
}

/// The byte in the middle of a slider, and that of a coefficient of zero.
pub const NEUTRAL: i32 = 128;

impl Range {
    pub const fn new(min: f32, max: f32) -> Self {
        Self { min, max }
    }

    fn is_empty(self) -> bool {
        self.min == self.max
    }

    /// What a byte stands for.
    pub fn value(self, byte: i32) -> f32 {
        self.min + (self.max - self.min) * byte as f32 / 255.0
    }

    /// The nearest byte.
    pub fn byte(self, value: f32) -> i32 {
        if self.is_empty() {
            return NEUTRAL;
        }
        (((value - self.min) / (self.max - self.min) * 255.0).round_ties_even() as i32).clamp(0, 255)
    }

    /// The nearest value that a byte can stand for.
    fn snap(self, value: f32) -> f32 {
        let byte = (clamp((value - self.min) / (self.max - self.min), 0.0, 1.0) * 255.0).round_ties_even();
        self.min + (self.max - self.min) * byte / 255.0
    }

    fn low(self) -> f32 {
        self.min.min(self.max)
    }

    fn high(self) -> f32 {
        self.min.max(self.max)
    }
}

/// Unlike the one of the standard library it takes any bounds.
fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// The coefficients of one side of a face. Each slider of `sequence` is applied in turn, from an average face, and at the
/// end no coefficient is further from zero than `limit`. `value` gives the value of a slider, 0 for one that is hidden.
/// `None` if the controls have no statistics.
pub fn build(ctl: &Ctl, side: Side, sequence: &[i32], value: impl Fn(i32) -> f32, limit: f32) -> Option<Vec<f32>> {
    let terms = Terms::of(ctl, ctl.all_races()?, side);
    let mut face = vec![0.0; terms.modes];
    for &slider in sequence {
        terms.apply(&mut face, slider, value(slider));
    }
    face.iter_mut().for_each(|mode| *mode = clamp(*mode, -limit, limit));
    Some(face)
}

/// How old a face looks and of which gender, as those sliders read it.
pub fn read(ctl: &Ctl, side: Side, face: &[f32]) -> Option<(f32, f32)> {
    let terms = Terms::of(ctl, ctl.all_races()?, side);
    Some((dot(terms.age, face) + terms.age_offset, dot(terms.gender, face) + terms.gender_offset))
}

struct Terms<'a> {
    side: Side,
    modes: usize,
    controls: &'a [LinearControl],
    age: &'a [f32],
    age_offset: f32,
    gender: &'a [f32],
    gender_offset: f32,
    mean: &'a [f32],
    density: &'a [f32],
}

impl<'a> Terms<'a> {
    fn of(ctl: &'a Ctl, race: &'a Race, side: Side) -> Self {
        match side {
            Side::Shape => Self {
                side,
                modes: usize::try_from(ctl.geometry_symmetric_modes).unwrap_or(0),
                controls: &ctl.geometry_symmetric_controls,
                age: &race.age.geometry_coefficients,
                age_offset: race.age.geometry_offset,
                gender: &race.gender.geometry_coefficients,
                gender_offset: race.gender.geometry_offset,
                mean: &race.geometry_mean,
                density: &race.geometry_density,
            },
            Side::Texture => Self {
                side,
                modes: usize::try_from(ctl.texture_symmetric_modes).unwrap_or(0),
                controls: &ctl.texture_symmetric_controls,
                age: &race.age.texture_coefficients,
                age_offset: race.age.texture_offset,
                gender: &race.gender.texture_coefficients,
                gender_offset: race.gender.texture_offset,
                mean: &race.texture_mean,
                density: &race.texture_density,
            },
        }
    }

    fn apply(&self, face: &mut [f32], slider: i32, value: f32) {
        match slider {
            AGE => self.set_age_or_gender(face, value, true),
            GENDER => self.set_age_or_gender(face, value, false),
            CARICATURE => self.set_caricature(face, value),
            _ => {
                let Some(control) = self.side.control(slider).and_then(|number| self.controls.get(number)) else {
                    return;
                };
                let change = value - dot(&control.coefficients, face);
                for (mode, direction) in face.iter_mut().zip(&control.coefficients) {
                    *mode += change * direction;
                }
            }
        }
    }

    fn set_age_or_gender(&self, face: &mut [f32], value: f32, is_age: bool) {
        let (a, g) = (self.age, self.gender);
        let (aa, ag, gg) = (dot(a, a), dot(a, g), dot(g, g));
        let determinant = aa * gg - ag * ag;
        if determinant.abs() < 1e-12 {
            return;
        }
        let current = if is_age { dot(a, face) + self.age_offset } else { dot(g, face) + self.gender_offset };
        let change = value - current;
        // The inverse of [[aa, ag], [ag, gg]] times (change, 0) or (0, change)
        let (along_age, along_gender) = if is_age {
            (gg / determinant * change, -ag / determinant * change)
        } else {
            (-ag / determinant * change, aa / determinant * change)
        };
        for ((mode, a), g) in face.iter_mut().zip(a).zip(g) {
            *mode += along_age * a + along_gender * g;
        }
    }

    /// Moves the face away from the average, or towards it, by the distance that the density gives.
    fn set_caricature(&self, face: &mut [f32], value: f32) {
        let value = value.max(0.01);
        let n = face.len();
        let (mean, density) = (self.mean, self.density);
        if mean.len() < n || density.len() < n * n || n < 3 || self.age.len() < n || self.gender.len() < n {
            return;
        }

        // Two directions at right angles that span age and gender
        let mut age = self.age[..n].to_vec();
        normalize(&mut age);
        let mut gender = self.gender[..n].to_vec();
        let shared = dot(&age, &gender);
        for (g, a) in gender.iter_mut().zip(&age) {
            *g -= a * shared;
        }
        normalize(&mut gender);

        let distance: Vec<_> = face.iter().zip(mean).map(|(mode, mean)| mode - mean).collect();
        let (along_age, along_gender) = (dot(&age, &distance), dot(&gender, &distance));
        let kept: Vec<_> = age.iter().zip(&gender).map(|(a, g)| a * along_age + g * along_gender).collect();
        let rest: Vec<_> = distance.iter().zip(&kept).map(|(distance, kept)| distance - kept).collect();

        let mut sum = 0.0;
        for row in density.chunks_exact(n).take(n) {
            let length = dot(row, &rest);
            sum += length * length;
        }
        let current = f32::sqrt(sum) / f32::sqrt((n - 2) as f32);
        // Also when it isn't a number
        if current <= 0.0 {
            return;
        }
        let scale = value / current;
        for i in 0..n {
            face[i] = mean[i] + scale * rest[i] + kept[i];
        }
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |sum, (a, b)| sum + a * b)
}

fn normalize(vector: &mut [f32]) {
    let length = dot(vector, vector).sqrt();
    if length > 0.0 {
        vector.iter_mut().for_each(|value| *value /= length);
    }
}

/// The values of sliders by their IDs, in the order in which the game applies them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values(Vec<(i32, f32)>);

impl Values {
    /// Each slider of a sequence, at 0.
    fn of(sequence: &[i32]) -> Self {
        let mut values = Self::default();
        sequence.iter().for_each(|slider| values.set(*slider, 0.0));
        values
    }

    /// 0 for a slider that isn't there.
    pub fn get(&self, slider: i32) -> f32 {
        self.iter().find(|(other, _)| *other == slider).map_or(0.0, |(_, value)| value)
    }

    fn set(&mut self, slider: i32, value: f32) {
        match self.0.iter_mut().find(|(other, _)| *other == slider) {
            Some((_, old)) => *old = value,
            None => self.0.push((slider, value)),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (i32, f32)> + '_ {
        self.0.iter().copied()
    }
}

/// The sliders of one side of a face that was looked for.
#[derive(Debug, Clone, PartialEq)]
pub struct SideFit {
    /// Each is one that a byte can stand for, or 0 if the slider is hidden. [`CARICATURE`] is that of the side.
    pub values: Values,
    /// How far the coefficients of the face that these build are from those that were given, as a root mean square.
    pub error: f32,
    /// The same for a face of zeros, to compare with.
    pub size: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub shape: SideFit,
    pub texture: Option<SideFit>,
}

/// What the character creator of a game does with the sliders.
pub struct Creator<'a> {
    pub ctl: &'a Ctl,
    pub sequence: &'a [i32],
    /// `None` for a hidden slider. Caricature has the same range on both sides.
    pub range: &'a dyn Fn(i32) -> Option<Range>,
    pub shape_limit: f32,
    pub texture_limit: f32,
}

impl Creator<'_> {
    fn range(&self, slider: i32) -> Option<Range> {
        (self.range)(slider).filter(|range| !range.is_empty())
    }
}

/// The sliders whose face is closest to some coefficients. `None` if the controls have no statistics.
///
/// Every slider changes the face by an amount that depends on the face, not on how far the slider is. The first three come first
/// in all games, so a side is `base(age, gender, caricature) + A·q` for the values q of its controls, with the same A for all
/// faces. For given values of the first three, q is a least squares problem with bounds. There are more controls than modes, so a
/// small pull towards 0 picks the least of the settings that fit. Age and gender, which both sides share, and the caricature of
/// each side are searched for one by one, a few times over, beginning with what the shape looks like.
pub fn fit(creator: &Creator, shape: &[f32], texture: Option<&[f32]>) -> Option<Fit> {
    const ROUNDS: usize = 3;
    let (age, gender) = read(creator.ctl, Side::Shape, shape)?;
    let mut sides = vec![Search::new(creator, Side::Shape, shape, creator.shape_limit)];
    if let Some(texture) = texture {
        sides.push(Search::new(creator, Side::Texture, texture, creator.texture_limit));
    }

    // The sliders that are searched for, with the sides they are on
    let both = 0..sides.len();
    let mut searched = vec![(AGE, both.clone(), age), (GENDER, both.clone(), gender)];
    searched.extend(both.map(|side| (CARICATURE, side..side + 1, 1.0)));
    let set = |sides: &mut [Search], slider, value| sides.iter_mut().for_each(|side| side.values.set(slider, value));
    let searched: Vec<_> = searched
        .into_iter()
        .filter(|(slider, ..)| creator.sequence.contains(slider))
        .filter_map(|(slider, on, start)| {
            let range = creator.range(slider)?;
            set(&mut sides[on.clone()], slider, clamp(start, range.low(), range.high()));
            Some((slider, on, range))
        })
        .collect();

    for _ in 0..ROUNDS {
        for (slider, on, range) in &searched {
            let cost = |value| {
                set(&mut sides[on.clone()], *slider, value);
                sides.iter_mut().map(Search::cost).sum()
            };
            let best = golden_section(cost, range.low(), range.high());
            set(&mut sides[on.clone()], *slider, best);
        }
    }
    let mut sides = sides.into_iter().map(Search::finish);
    Some(Fit { shape: sides.next()?, texture: sides.next() })
}

/// One side of a face that is looked for.
struct Search<'a> {
    creator: &'a Creator<'a>,
    side: Side,
    target: &'a [f32],
    limit: f32,
    controls: Vec<i32>,
    problem: Problem,
    /// The controls' values that were found last, where the next search with bounds begins.
    found: Vec<f32>,
    values: Values,
}

impl<'a> Search<'a> {
    fn new(creator: &'a Creator, side: Side, target: &'a [f32], limit: f32) -> Self {
        let mut controls: Vec<i32> = Vec::new();
        for &slider in creator.sequence {
            if side.control(slider).is_some() && creator.range(slider).is_some() && !controls.contains(&slider) {
                controls.push(slider);
            }
        }
        let ranges: Vec<_> = controls.iter().filter_map(|slider| creator.range(*slider)).collect();
        let values = Values::of(creator.sequence);
        let at = |moved: Option<usize>| {
            let mut values = values.clone();
            if let Some(control) = moved {
                values.set(controls[control], 1.0);
            }
            face(creator, side, &values)
        };
        let problem = Problem::new(&at(None), (0..controls.len()).map(|control| at(Some(control))), &ranges);
        let found = vec![0.0; controls.len()];
        Self { creator, side, target, limit, controls, problem, found, values }
    }

    /// Finds the controls for the other sliders as they are now, and says how good they are.
    fn cost(&mut self) -> f32 {
        // With its controls at 0
        let base = face(self.creator, self.side, &self.values);
        let (found, cost) = self.problem.solve(&base, self.target, &self.found);
        self.found = found;
        cost
    }

    fn finish(mut self) -> SideFit {
        for slider in [AGE, GENDER, CARICATURE] {
            if self.creator.sequence.contains(&slider) {
                let value = self.values.get(slider);
                self.values.set(slider, self.creator.range(slider).map_or(0.0, |range| range.snap(value)));
            }
        }
        self.cost();
        for (slider, value) in self.controls.iter().zip(&self.found) {
            self.values.set(*slider, self.creator.range(*slider).map_or(0.0, |range| range.snap(*value)));
        }
        let value = |slider| self.values.get(slider);
        let built = build(self.creator.ctl, self.side, self.creator.sequence, value, self.limit).unwrap_or_default();
        let error = distance(&built, self.target);
        SideFit { error, size: distance(&vec![0.0; self.target.len()], self.target), values: self.values }
    }
}

/// Without a limit.
fn face(creator: &Creator, side: Side, values: &Values) -> Vec<f32> {
    build(creator.ctl, side, creator.sequence, |slider| values.get(slider), f32::MAX).unwrap_or_default()
}

/// The root mean square of the differences.
fn distance(a: &[f32], b: &[f32]) -> f32 {
    let sum = a.iter().zip(b).fold(0.0, |sum, (a, b)| sum + (a - b) * (a - b));
    f32::sqrt(sum / a.len().max(1) as f32)
}

/// How strongly the controls are pulled towards 0.
const RIDGE: f64 = 1e-3;

/// The least squares problem of the controls.
struct Problem {
    bounds: Vec<(f64, f64)>,
    /// What each control does to the finished face: the columns of A.
    columns: Vec<Vec<f32>>,
    /// AᵀA + λI
    normal: Vec<Vec<f64>>,
    factor: Option<Vec<Vec<f64>>>,
}

impl Problem {
    /// `moved` are the faces with one control at 1 each.
    fn new(base: &[f32], moved: impl Iterator<Item = Vec<f32>>, ranges: &[Range]) -> Self {
        let difference = |moved: Vec<f32>| moved.iter().zip(base).map(|(moved, base)| moved - base).collect();
        let columns: Vec<Vec<f32>> = moved.map(difference).collect();
        let n = columns.len();
        let mut normal = vec![vec![0.0; n]; n];
        for a in 0..n {
            for b in a..n {
                let sum = columns[a].iter().zip(&columns[b]).fold(0.0, |sum, (a, b)| sum + f64::from(a * b));
                normal[a][b] = sum;
                normal[b][a] = sum;
            }
            normal[a][a] += RIDGE;
        }
        Self {
            bounds: ranges.iter().map(|range| (range.low().into(), range.high().into())).collect(),
            columns,
            factor: cholesky(&normal),
            normal,
        }
    }

    /// The values of the controls, and the cost |A·q − r|² + λ|q|². `start` is where the search with bounds begins.
    fn solve(&self, base: &[f32], target: &[f32], start: &[f32]) -> (Vec<f32>, f32) {
        let residual: Vec<_> = target.iter().zip(base).map(|(target, base)| f64::from(target - base)).collect();
        let along = |column: &Vec<f32>| {
            column.iter().zip(&residual).fold(0.0, |sum, (column, residual)| sum + f64::from(*column) * residual)
        };
        let wanted: Vec<f64> = self.columns.iter().map(along).collect();
        // Without bounds first, which is right if nothing is out of them
        let free = self.factor.as_ref().map(|factor| cholesky_solve(factor, &wanted));
        let is_inside = |values: &Vec<f64>| {
            values.iter().zip(&self.bounds).all(|(value, (low, high))| *value >= *low && *value <= *high)
        };
        let found = free.filter(is_inside).unwrap_or_else(|| self.descend(&wanted, start));

        let mut cost = 0.0;
        for (mode, residual) in residual.iter().enumerate() {
            let error = self
                .columns
                .iter()
                .zip(&found)
                .fold(-residual, |error, (column, value)| error + f64::from(column[mode]) * value);
            cost += error * error;
        }
        for value in &found {
            cost += RIDGE * value * value;
        }
        (found.iter().map(|value| *value as f32).collect(), cost as f32)
    }

    /// Goes down ½qᵀNq − gᵀq along one control after the other, within the bounds.
    fn descend(&self, wanted: &[f64], start: &[f32]) -> Vec<f64> {
        const MOST_SWEEPS: usize = 400;
        let limit = |value: f64, (low, high): (f64, f64)| {
            if value < low {
                low
            } else if value > high {
                high
            } else {
                value
            }
        };
        let mut found: Vec<_> =
            start.iter().zip(&self.bounds).map(|(start, bounds)| limit((*start).into(), *bounds)).collect();
        for _ in 0..MOST_SWEEPS {
            let mut largest = 0.0f64;
            for (k, row) in self.normal.iter().enumerate() {
                let mut sum = wanted[k];
                for (j, factor) in row.iter().enumerate().filter(|(j, _)| *j != k) {
                    sum -= factor * found[j];
                }
                let next = limit(sum / row[k], self.bounds[k]);
                largest = largest.max((next - found[k]).abs());
                found[k] = next;
            }
            if largest < 1e-5 {
                break;
            }
        }
        found
    }
}

/// The lower triangle L of a symmetric matrix L·Lᵀ. `None` if it isn't positive definite.
fn cholesky(matrix: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = matrix.len();
    let mut lower = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let mut sum = matrix[i][j];
            for k in 0..j {
                sum -= lower[i][k] * lower[j][k];
            }
            if i != j {
                lower[i][j] = sum / lower[j][j];
            } else if sum <= 0.0 {
                return None;
            } else {
                lower[i][i] = sum.sqrt();
            }
        }
    }
    Some(lower)
}

/// Solves L·Lᵀ·x = b.
fn cholesky_solve(lower: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = b.len();
    let mut y = vec![0.0; n];
    for i in 0..n {
        let mut sum = b[i];
        for k in 0..i {
            sum -= lower[i][k] * y[k];
        }
        y[i] = sum / lower[i][i];
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut sum = y[i];
        for k in i + 1..n {
            sum -= lower[k][i] * x[k];
        }
        x[i] = sum / lower[i][i];
    }
    x
}

/// Where a function is lowest between two values.
fn golden_section(mut cost: impl FnMut(f32) -> f32, low: f32, high: f32) -> f32 {
    const ITERATIONS: usize = 24;
    const RATIO: f32 = 0.618_034;
    let (mut a, mut b) = (low, high);
    let mut c = b - RATIO * (b - a);
    let mut d = a + RATIO * (b - a);
    let (mut at_c, mut at_d) = (cost(c), cost(d));
    for _ in 0..ITERATIONS {
        if at_c < at_d {
            (b, d, at_d) = (d, c, at_c);
            c = b - RATIO * (b - a);
            at_c = cost(c);
        } else {
            (a, c, at_c) = (c, d, at_d);
            d = a + RATIO * (b - a);
            at_d = cost(d);
        }
    }
    (a + b) * 0.5
}
