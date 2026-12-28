use super::*;

fn jaccard(a: &Seen, b: &Seen) -> f32 {
    let (mut both, mut either) = (0, 0);
    for (&x, &y) in a.0.iter().zip(&b.0) {
        both += (x & y).count_ones();
        either += (x | y).count_ones();
    }
    if either == 0 {
        1.
    } else {
        both as f32 / either as f32
    }
}

fn consider(best: &mut Option<(usize, f32)>, other: usize, score: f32) {
    if best.is_none_or(|(i, s)| score > s || score == s && other < i) {
        *best = Some((other, score));
    }
}

// Keep only the best pair per row of the upper triangle. This has the same
// tie order as a full similarity matrix and uses linear extra memory.
fn row(i: usize, seen: &[Seen], active: &[bool]) -> Option<(usize, f32)> {
    let mut best = None;
    for j in i + 1..seen.len() {
        if active[j] {
            consider(&mut best, j, jaccard(&seen[i], &seen[j]));
        }
    }
    best
}

fn cluster(survey: &mut Survey<'_>, capacity: usize) -> Result<Vec<usize>> {
    let n = survey.samplers.len();
    let mut clusters: Vec<_> = (0..n).collect();
    if n <= capacity {
        return Ok(clusters);
    }
    let mut active = vec![true; n];
    let seen = &mut survey.seen;
    let mut best = (0..n)
        .into_par_iter()
        .map(|i| {
            check(survey.cx)?;
            Ok(row(i, seen, &active))
        })
        .collect::<Result<Vec<_>>>()?;
    for _ in capacity..n {
        check(survey.cx)?;
        let mut pair = None;
        let mut score = -1.;
        for (i, &r) in best.iter().enumerate() {
            if let Some((j, s)) = r {
                if s > score {
                    score = s;
                    pair = Some((i, j));
                }
            }
        }
        let (a, b) = pair.expect("at least two active clusters");
        let (left, right) = seen.split_at_mut(b);
        left[a].merge(&right[0]);
        active[b] = false;
        for cluster in &mut clusters {
            if *cluster == b {
                *cluster = a;
            }
        }
        for (i, r) in best.iter_mut().enumerate().take(b + 1) {
            if !active[i] {
                *r = None;
            } else if i == a || r.is_some_and(|(j, _)| j == a || j == b) {
                *r = row(i, seen, &active);
            } else if i < a {
                consider(r, a, jaccard(&seen[i], &seen[a]));
            }
        }
    }
    Ok(clusters)
}

pub(super) fn assign(mut survey: Survey<'_>, out: &mut Plan) -> Result<()> {
    let capacity = survey.words * 32;
    let clusters = cluster(&mut survey, capacity)?;
    let mut taken = vec![false; capacity];
    for t in survey.all.iter().filter(|t| !t.scope) {
        for b in bits(&t.draw, survey.words).chain(bits(t.display.as_deref().unwrap_or_default(), survey.words)) {
            taken[b] = true;
        }
    }
    let mut order: Vec<_> = (0..capacity).collect();
    order.sort_by_key(|&b| taken[b]);
    let mut assigned = vec![0; clusters.len()];
    let mut groups = Vec::new();
    for (i, &cluster) in clusters.iter().enumerate() {
        if i == cluster {
            assigned[i] = order[groups.len()];
            groups.push((assigned[i], &survey.seen[i]));
        } else {
            assigned[i] = assigned[cluster];
        }
    }
    out.counts.groups = groups.len();
    out.counts.merged = clusters.len() - groups.len();
    for (i, t) in survey.all.iter().enumerate().filter(|(_, t)| t.scope) {
        if i % 64 == 0 {
            check(survey.cx)?;
        }
        let mut draw = vec![0; survey.words];
        for &(bit, visible) in &groups {
            if visible.sees(i) {
                set(&mut draw, bit);
            }
        }
        let display = if t.collision && t.display.is_some() {
            let mut display = vec![0; survey.words];
            let mut sampler = survey.sampler_of[i];
            if sampler.is_none() && t.player {
                sampler = survey.nearest(t);
                out.counts.borrowed += usize::from(sampler.is_some());
            }
            if let Some(s) = sampler {
                set(&mut display, assigned[s]);
                set(&mut draw, assigned[s]);
            }
            Some(display)
        } else {
            None
        };
        if zero(&draw) {
            out.counts.unseen += 1
        } else {
            out.counts.grouped += 1
        }
        out.assigned.push(Assignment { i, draw, display });
    }
    Ok(())
}
