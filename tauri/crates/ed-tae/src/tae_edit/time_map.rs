//! A change of timing, as straight lines between points (`TimeMap.cs`). The first and last line go on beyond the ends.

use super::numbers::parse_float;

/// Old times in seconds with their new ones. Both rise from point to point.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeMap(Vec<(f32, f32)>);

/// Points closer than this are one.
const SAME: f32 = 1e-6;

impl TimeMap {
    /// `None` when there are fewer than two points, or they don't rise.
    pub fn new(mut points: Vec<(f32, f32)>) -> Option<Self> {
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.dedup_by(|next, kept| (next.0 - kept.0).abs() < SAME);
        // Not a number is no rise either
        let rises = points.windows(2).all(|pair| pair[1].0 > pair[0].0 && pair[1].1 > pair[0].1);
        (points.len() >= 2 && rises).then_some(Self(points))
    }

    /// Makes it as many times as long as `scale`, and moves it. The scale is above 0.
    pub fn affine(scale: f32, offset: f32) -> Self {
        Self(vec![(0.0, offset), (1.0, scale + offset)])
    }

    /// `old:new;old:new`
    pub fn parse(text: &str) -> Option<Self> {
        let point = |part: &str| {
            let (old, new) = part.split_once(':')?;
            Some((parse_float(old)?, parse_float(new)?))
        };
        Self::new(text.split(';').filter(|part| !part.is_empty()).map(point).collect::<Option<_>>()?)
    }

    pub fn map(&self, time: f32) -> f32 {
        let inner = &self.0[1..self.0.len() - 1];
        let at = inner.iter().position(|(old, _)| time < *old).unwrap_or(inner.len());
        let ((old, new), (next_old, next_new)) = (self.0[at], self.0[at + 1]);
        new + (time - old) * (next_new - new) / (next_old - old)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_moved_on_its_line() {
        let map = TimeMap::parse("0:0;1:1;2:3;3:4").unwrap();
        for (old, new) in [(-1.0, -1.0), (0.5, 0.5), (1.0, 1.0), (1.5, 2.0), (2.5, 3.5), (5.0, 6.0)] {
            assert_eq!(map.map(old), new, "{old}");
        }
        assert_eq!(TimeMap::affine(2.0, -1.0).map(3.0), 5.0);
        assert_eq!(
            TimeMap::parse("1:5;0:4"),
            TimeMap::parse("0:4;0.0000001:9;1:5;"),
            "in any order, and near ones once"
        );
    }

    #[test]
    fn points_have_to_rise() {
        for text in ["", "0:0", "0:0;1:0", "0:1;1:0", "0:0;1", "0:0;1:x", "0:0;1:1:1", "0:0;1:NaN"] {
            assert_eq!(TimeMap::parse(text), None, "{text}");
        }
    }
}
