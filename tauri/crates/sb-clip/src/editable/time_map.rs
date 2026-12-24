//! How the times of a clip's events change with the clip.

use sb_params::{format_f32, parse_f32};

/// Old times and the new ones for them, in seconds: straight between its points, and on beyond the first and the last as between
/// the two nearest. Both rise from point to point, so it can be turned round. The events of a time act follow one after their clip
/// was trimmed, stretched or cut.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeMap {
    /// At least two.
    points: Vec<[f32; 2]>,
}

impl TimeMap {
    pub const fn points(&self) -> &Vec<[f32; 2]> {
        &self.points
    }

    /// Through points of an old and a new time, in any order. Of several within a microsecond the first counts. `None` for less
    /// than two, or if the new times don't rise with the old ones.
    pub fn new(points: impl IntoIterator<Item = [f32; 2]>) -> Option<Self> {
        let mut points: Vec<_> = points.into_iter().collect();
        points.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or_else(|| b[0].is_nan().cmp(&a[0].is_nan())));
        points.dedup_by(|next, kept| (next[0] - kept[0]).abs() < 1e-6);
        let rises = points.windows(2).all(|pair| pair[1][1] > pair[0][1]);
        (points.len() >= 2 && rises).then_some(Self { points })
    }

    /// The times of a whole clip that is stretched and moved. `scale` is above 0.
    pub fn affine(scale: f32, offset: f32) -> Self {
        Self { points: vec![[0.0, offset], [1.0, scale + offset]] }
    }

    pub fn identity() -> Self {
        Self::affine(1.0, 0.0)
    }

    /// The new time for an old one.
    pub fn map(&self, time: f32) -> f32 {
        self.convert(time, 0, 1)
    }

    /// The old time for a new one.
    pub fn unmap(&self, time: f32) -> f32 {
        self.convert(time, 1, 0)
    }

    fn convert(&self, time: f32, from: usize, to: usize) -> f32 {
        let inner = &self.points[1..self.points.len() - 1];
        let segment = inner.iter().position(|point| time < point[from]).unwrap_or(inner.len());
        let (a, b) = (self.points[segment], self.points[segment + 1]);
        a[to] + (time - a[from]) * (b[to] - a[to]) / (b[from] - a[from])
    }

    /// This one and then another.
    pub fn then(&self, next: &Self) -> Self {
        let own = self.points.iter().map(|&[old, new]| [old, next.map(new)]);
        let others = next.points.iter().map(|&[old, new]| [self.unmap(old), new]);
        Self::new(own.chain(others)).unwrap_or_else(|| self.clone())
    }

    /// Whether no time changes, but for a microsecond.
    pub fn is_identity(&self) -> bool {
        self.points.iter().all(|[old, new]| (old - new).abs() < 1e-6)
    }

    /// The scale and the offset, if it is one straight line.
    pub fn as_affine(&self) -> Option<[f32; 2]> {
        let (a, b) = (self.points[0], self.points[self.points.len() - 1]);
        let scale = (b[1] - a[1]) / (b[0] - a[0]);
        let offset = a[1] - a[0] * scale;
        let fits = |[old, new]: &[f32; 2]| (old * scale + offset - new).abs() < 1e-5;
        self.points.iter().all(fits).then_some([scale, offset])
    }

    /// `old:new;old:new`, in seconds. It reads back as the same.
    pub fn to_command(&self) -> String {
        let point = |[old, new]: &[f32; 2]| format!("{}:{}", format_f32(*old), format_f32(*new));
        self.points.iter().map(point).collect::<Vec<_>>().join(";")
    }

    /// What [`to_command`](Self::to_command) gives.
    pub fn parse(text: &str) -> Option<Self> {
        // Commas for thousands would be read too
        let number = |text: &str| parse_f32(text).ok().filter(|_| !text.contains(','));
        let point = |part: &str| {
            let (old, new) = part.split_once(':')?;
            Some([number(old)?, number(new)?])
        };
        let points: Option<Vec<_>> = text.split(';').filter(|part| !part.is_empty()).map(point).collect();
        Self::new(points?)
    }

    /// Its points in frames.
    pub fn in_frames(&self, frame_duration: f32) -> Vec<[f32; 2]> {
        self.points.iter().map(|point| point.map(|time| time / frame_duration)).collect()
    }
}
