//! Ordered diagnostics and repairs for Sekiro grapples, ledges and walls.
use super::{delete_entries, handles, is_segment, key, unit, ChainEnd, Edge, Handle, GRAPPLE_DIRECTION_LENGTH};
use sb_io::Vector3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const GAP_TOLERANCE: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum IssueKind {
    DegenerateSegment,
    Duplicate,
    PullOnSegment,
    PullFlag,
    GrappleNoDirection,
    ChainGap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub kind: IssueKind,
    pub entry: usize,
    /// The original entry number for a duplicate or the distance in mm for a gap.
    pub detail: i32,
}

pub fn check(edge: &Edge) -> Vec<Issue> {
    use IssueKind::*;
    let mut issues = Vec::new();
    let mut seen = HashMap::new();
    for (entry, e) in edge.edges.iter().enumerate() {
        let mut add = |kind, detail| issues.push(Issue { kind, entry, detail });
        if is_segment(e) {
            if e.v1 == e.v2 {
                add(DegenerateSegment, 0);
            }
            if e.v3 != Vector3::ZERO || e.unk2c != 0. {
                add(PullOnSegment, 0);
            }
        } else {
            if e.unk2c != f32::from(e.v3 != Vector3::ZERO) {
                add(PullFlag, 0);
            }
            if e.v1 == e.v2 {
                add(GrappleNoDirection, 0);
            }
        }
        let fingerprint = (
            key(e.v1),
            key(e.v2),
            key(e.v3),
            if e.unk2c == 0. { 0 } else { e.unk2c.to_bits() },
            e.unk30,
            e.r#type,
            e.variation_id,
            e.unk36,
        );
        let original = *seen.entry(fingerprint).or_insert(entry);
        if original != entry && edge.edges[original] == *e {
            add(Duplicate, original as i32);
        }
    }
    for (entry, distance) in chain_gaps(edge) {
        if distance <= GAP_TOLERANCE {
            issues.push(Issue { kind: ChainGap, entry, detail: (distance * 1000.).round_ties_even() as i32 });
        }
    }
    issues.sort_by_key(|i| (i.entry, i.kind));
    issues
}

#[derive(Default)]
struct Ends<'a> {
    heads: Vec<&'a Handle>,
    tails: Vec<&'a Handle>,
}

/// Return one nearest pair per open chain, preserving the file order on ties.
pub fn chain_gaps(edge: &Edge) -> Vec<(usize, f32)> {
    let points = handles(edge);
    let mut groups = HashMap::new();
    let mut chains = Vec::new();
    for h in &points {
        let Some(end) = h.end() else { continue };
        let e = &edge.edges[h.points[0].entry];
        let i = *groups.entry((e.r#type, e.unk30)).or_insert_with(|| {
            chains.push(Ends::default());
            chains.len() - 1
        });
        let chain = &mut chains[i];
        match end {
            ChainEnd::Head => chain.heads.push(h),
            ChainEnd::Tail => chain.tails.push(h),
        }
    }
    chains
        .into_iter()
        .filter_map(|chain| {
            let mut best = f32::MAX;
            let mut at = None;
            for tail in chain.tails {
                for head in &chain.heads {
                    let d = tail.position.distance(head.position);
                    if d < best {
                        best = d;
                        at = tail.entry();
                    }
                }
            }
            Some((at?, best))
        })
        .collect()
}

pub fn fix(edge: &Edge, issue: &Issue, up: Vector3) -> Edge {
    use IssueKind::*;
    if issue.entry >= edge.edges.len() {
        return edge.clone();
    }
    if matches!(issue.kind, DegenerateSegment | Duplicate) {
        return delete_entries(edge, &[issue.entry]);
    }
    let mut out = edge.clone();
    let e = &mut out.edges[issue.entry];
    match issue.kind {
        PullOnSegment => {
            e.v3 = Vector3::ZERO;
            e.unk2c = 0.;
        }
        PullFlag => e.unk2c = f32::from(e.v3 != Vector3::ZERO),
        GrappleNoDirection => {
            if let Some(direction) = unit(up) {
                e.v2 = e.v1 + direction * GRAPPLE_DIRECTION_LENGTH;
            }
        }
        ChainGap => {
            let handles = handles(edge);
            let Some(tail) = handles.iter().find(|h| h.entry() == Some(issue.entry) && h.end() == Some(ChainEnd::Tail))
            else {
                return out;
            };
            let nearest = handles
                .iter()
                .filter(|h| {
                    let other = &edge.edges[h.points[0].entry];
                    h.end() == Some(ChainEnd::Head) && other.r#type == e.r#type && other.unk30 == e.unk30
                })
                .map(|h| (h.position, h.position.distance(tail.position)))
                .filter(|(_, d)| *d <= GAP_TOLERANCE)
                .min_by(|(_, a), (_, b)| a.total_cmp(b));
            if let Some((position, _)) = nearest {
                e.v2 = position;
            }
        }
        DegenerateSegment | Duplicate => unreachable!(),
    }
    out
}

/// Re-evaluate after each repair because removal changes all subsequent indices.
pub fn fix_all(edge: &Edge, up: Vector3) -> (Edge, usize) {
    let mut current = edge.clone();
    let mut fixed = 0;
    for _ in 0..edge.edges.len().saturating_mul(4).saturating_add(8) {
        let Some(first) = check(&current).first().copied() else { break };
        let next = fix(&current, &first, up);
        if next == current {
            break;
        }
        current = next;
        fixed += 1;
    }
    (current, fixed)
}
