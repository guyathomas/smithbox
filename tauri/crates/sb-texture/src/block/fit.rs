//! Fitting the line between two endpoints to the pixels of a block. Only with operations that give the same result on
//! every processor.

use super::bptc::Partition;

/// The ends of the line that passes the points most closely, as far apart as the outermost points.
pub(super) fn principal_line<const N: usize>(points: &[[f32; N]]) -> [[f32; N]; 2] {
    let mut mean = [0.0; N];
    for point in points {
        for (sum, value) in mean.iter_mut().zip(point) {
            *sum += value;
        }
    }
    mean = mean.map(|sum| sum / points.len() as f32);

    let axis = principal_axis(points, &mean);
    let (mut low, mut high) = (0.0f32, 0.0f32);
    for point in points {
        let position = (0..N).map(|c| (point[c] - mean[c]) * axis[c]).sum();
        low = low.min(position);
        high = high.max(position);
    }
    [low, high].map(|position| std::array::from_fn(|c| mean[c] + axis[c] * position))
}

/// The direction in which the points vary most, or zero if they don't.
fn principal_axis<const N: usize>(points: &[[f32; N]], mean: &[f32; N]) -> [f32; N] {
    let mut covariance = [[0.0; N]; N];
    for point in points {
        let offset: [f32; N] = std::array::from_fn(|c| point[c] - mean[c]);
        for (row, a) in covariance.iter_mut().zip(offset) {
            for (value, b) in row.iter_mut().zip(offset) {
                *value += a * b;
            }
        }
    }

    // Squaring the matrix leaves only the direction with the largest variance after a while. Unlike the usual iteration
    // on a vector this has no start that can be at right angles to the result, as grey is for red and green
    for _ in 0..4 {
        let trace: f32 = (0..N).map(|c| covariance[c][c]).sum();
        if trace < 1e-6 {
            return [0.0; N];
        }
        covariance = square(&covariance.map(|row| row.map(|value| value / trace)));
    }

    let longest =
        (1..N).fold(0, |longest, c| if covariance[c][c] > covariance[longest][longest] { c } else { longest });
    let axis = covariance[longest];
    let length = axis.iter().map(|value| value * value).sum::<f32>().sqrt();
    axis.map(|value| value / length)
}

#[inline(always)]
fn square<const N: usize>(matrix: &[[f32; N]; N]) -> [[f32; N]; N] {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| matrix[r].iter().zip(matrix).map(|(value, row)| value * row[c]).sum())
    })
}

/// The ends of the line that come closest to the points, when each point is at the given step of 64 from the first end
/// to the second. None if all points are at the same.
pub(super) fn least_squares<const N: usize>(points: &[[f32; N]], positions: &[u8]) -> Option<[[f32; N]; 2]> {
    let (mut aa, mut ab, mut bb) = (0.0, 0.0, 0.0);
    let mut sums = [[0.0; N]; 2];
    for (point, position) in points.iter().zip(positions) {
        let b = f32::from(*position) / 64.0;
        let a = 1.0 - b;
        aa += a * a;
        ab += a * b;
        bb += b * b;
        for c in 0..N {
            sums[0][c] += a * point[c];
            sums[1][c] += b * point[c];
        }
    }

    let determinant = aa * bb - ab * ab;
    if determinant < 1e-3 {
        return None;
    }
    Some([
        std::array::from_fn(|c| (sums[0][c] * bb - sums[1][c] * ab) / determinant),
        std::array::from_fn(|c| (sums[1][c] * aa - sums[0][c] * ab) / determinant),
    ])
}

/// The nearest of the first `choices` entries of a palette, and its squared distance. The palette and the weights are
/// by channel.
#[inline(always)]
pub(super) fn nearest<const N: usize, const STEPS: usize>(
    point: &[f32; N],
    weights: &[f32; N],
    palette: &[[f32; STEPS]; N],
    choices: usize,
) -> (usize, f32) {
    let mut distances = [0.0f32; STEPS];
    for c in 0..N {
        for (distance, entry) in distances.iter_mut().zip(&palette[c]) {
            *distance += (entry - point[c]) * (entry - point[c]) * weights[c];
        }
    }
    let mut best = 0;
    for i in 1..choices {
        if distances[i] < distances[best] {
            best = i;
        }
    }
    (best, distances[best])
}

/// The first `COUNT` ways to divide a block, those first that leave the pixels closest to one line for each subset.
/// Each comes with about the sum of the squared distances from these lines. An encoding with it hardly gets below that.
pub(super) fn rank_shapes<const N: usize, const COUNT: usize>(
    points: &[[f32; N]; 16],
    subsets: usize,
) -> [(f32, usize); COUNT] {
    // Relative to one of the points, because the squares of large numbers would drown small differences
    let moments = points.map(|point| Moments::of(std::array::from_fn(|c| point[c] - points[0][c])));
    let mut shapes: [(f32, usize); COUNT] = std::array::from_fn(|shape| {
        let partition = Partition::new(subsets, shape);
        let mut sums = [Moments::<N>::default(); 3];
        for (pixel, moments) in moments.iter().enumerate() {
            sums[partition.subset(pixel)].add(moments);
        }
        (sums[..subsets].iter().map(Moments::distance_from_line).sum(), shape)
    });
    shapes.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    shapes
}

/// Sums over points from which the spread around their mean follows.
#[derive(Clone, Copy)]
struct Moments<const N: usize> {
    count: f32,
    sums: [f32; N],
    products: [[f32; N]; N],
}

impl<const N: usize> Default for Moments<N> {
    fn default() -> Self {
        Self { count: 0.0, sums: [0.0; N], products: [[0.0; N]; N] }
    }
}

impl<const N: usize> Moments<N> {
    fn of(point: [f32; N]) -> Self {
        Self { count: 1.0, sums: point, products: point.map(|a| point.map(|b| a * b)) }
    }

    #[inline(always)]
    fn add(&mut self, other: &Self) {
        self.count += other.count;
        for (sum, value) in self.sums.iter_mut().zip(other.sums) {
            *sum += value;
        }
        for (sum, value) in self.products.as_flattened_mut().iter_mut().zip(other.products.as_flattened()) {
            *sum += value;
        }
    }

    #[inline(always)]
    fn distance_from_line(&self) -> f32 {
        let covariance: [[f32; N]; N] = std::array::from_fn(|r| {
            std::array::from_fn(|c| self.products[r][c] - self.sums[r] * self.sums[c] / self.count)
        });
        let trace: f32 = (0..N).map(|c| covariance[c][c]).sum();
        if trace <= 0.0 {
            return 0.0;
        }

        // The trace is the sum of the variances in all directions, and the largest of them is along the line. The
        // eighth root of the sum of their eighth powers is close to it, and never below
        let fourth = square(&square(&covariance.map(|row| row.map(|value| value / trace))));
        let eighth: f32 = fourth.as_flattened().iter().map(|value| value * value).sum();
        (trace - trace * eighth.sqrt().sqrt().sqrt()).max(0.0)
    }
}
