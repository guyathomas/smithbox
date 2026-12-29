//! Inverse-gap weighting, using the centre distance only to resolve tied gaps.
use sb_io::Vector3;
use sb_viewport::math_camera::BoundingBox;
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Debug, Serialize, TS)]
pub(super) struct Suggestion {
    pub groups: Vec<u32>,
    pub count: usize,
    pub near: f32,
    pub far: f32,
}

pub(super) fn gap(a: BoundingBox, b: BoundingBox) -> f32 {
    Vector3::ZERO.max((a.min - b.max).max(b.min - a.max)).length()
}

pub(super) fn suggest<'a>(
    target: BoundingBox,
    candidates: impl IntoIterator<Item = (BoundingBox, &'a [u32])>,
    count: usize,
    agreement: f32,
    words: usize,
) -> Option<Suggestion> {
    let mut nearest: Vec<_> = candidates
        .into_iter()
        .map(|(bounds, groups)| (gap(target, bounds), target.center().distance_squared(bounds.center()), groups))
        .collect();
    nearest.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    nearest.truncate(count.max(1));
    let near = nearest.first()?.0;
    let far = nearest.last()?.0;
    let mut scores = vec![0f32; words * 32];
    let mut total = 0.;
    for &(d, _, groups) in &nearest {
        let weight = 1. / (1. + d);
        total += weight;
        for (i, &word) in groups.iter().take(words).enumerate() {
            let mut bits = word;
            while bits != 0 {
                scores[32 * i + bits.trailing_zeros() as usize] += weight;
                bits &= bits - 1;
            }
        }
    }
    let mut best = None;
    let mut groups = vec![0; words];
    for (i, &score) in scores.iter().enumerate() {
        if score == 0. {
            continue;
        }
        if best.is_none_or(|old| score > scores[old]) {
            best = Some(i);
        }
        if score >= agreement * total {
            groups[i / 32] |= 1 << (i % 32);
        }
    }
    if groups.iter().all(|&w| w == 0) {
        if let Some(i) = best {
            groups[i / 32] |= 1 << (i % 32);
        }
    }
    Some(Suggestion { groups, count: nearest.len(), near, far })
}
