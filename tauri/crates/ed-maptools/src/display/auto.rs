//! Automatic grouping on an immutable snapshot. Only the resulting list of
//! assignments goes back under the project lock. All indices are snapshot-local.
mod fill;
mod rebuild;
use super::{nearby::gap, sight::Occluders};

use rayon::prelude::*;
use sb_collision::world::TriangleTree;
use sb_contract::{AppError, Result, TaskContext};
use sb_viewport::BoundingBox;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use ts_rs::TS;

#[derive(Clone, Debug, Deserialize, TS)]
pub(super) struct Settings {
    pub fill: bool,
    pub include_neighbours: bool,
    pub max_samples: usize,
    pub eye_height: f32,
    pub max_distance: f32,
    pub alternate: bool,
}

pub(super) struct Target {
    pub name: String,
    pub bounds: BoundingBox,
    pub collision: bool,
    pub player: bool,
    pub scope: bool,
    pub draw: Vec<u32>,
    pub display: Option<Vec<u32>>,
    pub floor: Option<Arc<TriangleTree>>,
}

impl Target {
    fn ungrouped(&self) -> bool {
        zero(&self.draw)
    }
    fn new_collision(&self) -> bool {
        self.scope && self.collision && self.display.as_deref().is_some_and(zero)
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[cfg_attr(test, derive(Deserialize))]
pub(super) struct Assignment {
    pub i: usize,
    pub draw: Vec<u32>,
    pub display: Option<Vec<u32>>,
}

#[derive(Debug, Default, Serialize, TS)]
pub(super) struct Counts {
    pub samplers: usize,
    pub no_floor: usize,
    pub groups: usize,
    pub merged: usize,
    pub grouped: usize,
    pub unseen: usize,
    pub new_collisions: usize,
    pub borrowed: usize,
}

#[derive(Default)]
pub(super) struct Plan {
    pub counts: Counts,
    pub assigned: Vec<Assignment>,
}

fn zero(words: &[u32]) -> bool {
    words.iter().all(|&w| w == 0)
}
fn set(words: &mut [u32], bit: usize) {
    words[bit / 32] |= 1 << (bit % 32);
}
fn has(words: &[u32], bit: usize) -> bool {
    words.get(bit / 32).is_some_and(|&w| w & (1 << (bit % 32)) != 0)
}
// A fully enabled array is a sentinel, not a claim on every group.
fn bits(words: &[u32], width: usize) -> impl Iterator<Item = usize> + '_ {
    let n = if words.iter().all(|&w| w == u32::MAX) { 0 } else { width };
    words.iter().take(n).enumerate().flat_map(|(i, &w)| {
        let mut left = w;
        std::iter::from_fn(move || {
            if left == 0 {
                return None;
            }
            let bit = left.trailing_zeros() as usize;
            left &= left - 1;
            Some(i * 32 + bit)
        })
    })
}

#[derive(Clone)]
struct Seen(Vec<u64>);
impl Seen {
    fn sees(&self, i: usize) -> bool {
        self.0[i / 64] & (1 << (i % 64)) != 0
    }
    fn add(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }
    fn spread(&mut self, other: &Self, except: usize) {
        let keep = self.sees(except);
        self.merge(other);
        if !keep {
            self.0[except / 64] &= !(1 << (except % 64));
        }
    }
    fn merge(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a |= b;
        }
    }
}

struct Survey<'a> {
    all: &'a [Target],
    samplers: Vec<usize>,
    sampler_of: Vec<Option<usize>>,
    seen: Vec<Seen>,
    words: usize,
    cx: Option<&'a TaskContext>,
}
impl Survey<'_> {
    fn nearest(&self, t: &Target) -> Option<usize> {
        self.samplers
            .iter()
            .enumerate()
            .map(|(s, &i)| (s, gap(t.bounds, self.all[i].bounds)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    }
}

fn check(cx: Option<&TaskContext>) -> Result<()> {
    cx.map_or(Ok(()), TaskContext::check)
}

pub(super) fn compute(
    all: &[Target],
    trees: Vec<Arc<TriangleTree>>,
    words: usize,
    cfg: &Settings,
    cx: Option<&TaskContext>,
) -> Result<Plan> {
    if !(1..=64).contains(&cfg.max_samples)
        || !(0.5..=4.).contains(&cfg.eye_height)
        || !cfg.max_distance.is_finite()
        || !(0.0..=1000.).contains(&cfg.max_distance)
        || !(1..=8).contains(&words)
    {
        return Err(AppError::invalid("Invalid display group sampling options"));
    }
    let mut out = Plan::default();
    let occ = Occluders::new(trees);
    let mut samplers = Vec::new();
    let mut points = Vec::new();
    let mut sampler_of = vec![None; all.len()];
    for (i, t) in all.iter().enumerate() {
        if !t.collision || !(t.scope || (cfg.fill && t.display.as_deref().is_some_and(|d| !zero(d)))) {
            continue;
        }
        check(cx)?;
        let eyes = occ.samples(t, i, cfg);
        if !eyes.is_empty() {
            sampler_of[i] = Some(samplers.len());
            samplers.push(i);
            points.push(eyes);
        } else if t.scope {
            out.counts.no_floor += 1;
        }
    }
    out.counts.samplers = samplers.len();
    let done = AtomicUsize::new(0);
    if let Some(cx) = cx {
        cx.progress(0, samplers.len())?;
    }
    let rows = samplers
        .par_iter()
        .zip(&points)
        .map(|(&i, eyes)| {
            let sampler = &all[i];
            let mut row = Seen(vec![0; all.len().div_ceil(64)]);
            row.add(i);
            for (j, t) in all.iter().enumerate() {
                if j % 64 == 0 {
                    check(cx)?;
                }
                if i == j {
                    continue;
                }
                let receives = if cfg.fill {
                    (t.scope && t.ungrouped()) || (sampler.new_collision() && !t.ungrouped())
                } else {
                    t.scope
                };
                if !receives || (cfg.max_distance > 0. && gap(sampler.bounds, t.bounds) > cfg.max_distance) {
                    continue;
                }
                if occ.visible(eyes, t.bounds, cfg.max_distance) {
                    row.add(j);
                }
            }
            if let Some(cx) = cx {
                cx.progress(done.fetch_add(1, Ordering::Relaxed) + 1, samplers.len())?;
            }
            Ok(row)
        })
        .collect::<Result<Vec<_>>>()?;
    check(cx)?;
    let seen = if cfg.include_neighbours {
        rows.par_iter()
            .enumerate()
            .map(|(s, row)| {
                check(cx)?;
                let mut extended = row.clone();
                let bounds = all[samplers[s]].bounds;
                for (n, &i) in samplers.iter().enumerate() {
                    if n != s && gap(bounds, all[i].bounds) <= 1. {
                        extended.spread(&rows[n], i);
                    }
                }
                Ok(extended)
            })
            .collect::<Result<_>>()?
    } else {
        rows
    };
    let survey = Survey { all, samplers, sampler_of, seen, words, cx };
    if cfg.fill {
        fill::assign(&survey, &mut out)?;
    } else {
        rebuild::assign(survey, &mut out)?;
    }
    check(cx)?;
    Ok(out)
}
