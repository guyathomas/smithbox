use super::*;

/// Greedily cover visible grouped parts, preferring bits that show fewer hidden parts.
fn cover(s: &Survey<'_>, row: &Seen) -> Vec<u32> {
    let mut result = vec![0; s.words];
    let mut uncovered = Vec::new();
    let mut cost = vec![0; s.words * 32];
    for (i, t) in s.all.iter().enumerate() {
        if row.sees(i) {
            if !t.ungrouped() {
                uncovered.push(&t.draw);
            }
        } else {
            for b in bits(&t.draw, s.words) {
                cost[b] += 1;
            }
        }
    }
    let mut gain = vec![0; cost.len()];
    while !uncovered.is_empty() {
        gain.fill(0);
        for draw in &uncovered {
            for b in bits(draw, s.words) {
                gain[b] += 1;
            }
        }
        let (mut best, mut high) = (None, 0.);
        for (i, &n) in gain.iter().enumerate() {
            let score = n as f32 / (1. + cost[i] as f32);
            if score > high {
                best = Some(i);
                high = score;
            }
        }
        let Some(b) = best else { break };
        set(&mut result, b);
        uncovered.retain(|draw| !has(draw, b));
    }
    result
}

pub(super) fn assign(s: &Survey<'_>, out: &mut Plan) -> Result<()> {
    let mut shown_by = vec![0; s.words * 32];
    let mut used = vec![false; shown_by.len()];
    for t in s.all {
        if t.collision {
            for b in bits(t.display.as_deref().unwrap_or_default(), s.words) {
                shown_by[b] += 1;
                used[b] = true;
            }
        }
        for b in bits(&t.draw, s.words) {
            used[b] = true;
        }
    }
    let mut shows = Vec::with_capacity(s.samplers.len());
    for (&i, row) in s.samplers.iter().zip(&s.seen) {
        check(s.cx)?;
        if let Some(display) = s.all[i].display.as_ref().filter(|d| !zero(d)) {
            shows.push(display.clone());
            continue;
        }
        let mut groups = cover(s, row);
        if zero(&groups) && s.all.iter().enumerate().any(|(j, t)| j != i && row.sees(j) && t.scope && t.ungrouped()) {
            if let Some(b) = used.iter().position(|&v| !v) {
                used[b] = true;
                set(&mut groups, b);
                out.counts.groups += 1;
            }
        }
        for b in bits(&groups, s.words) {
            shown_by[b] += 1;
        }
        out.counts.new_collisions += 1;
        shows.push(groups);
    }
    let pick: Vec<_> = shows.iter().map(|group| bits(group, s.words).min_by_key(|&b| shown_by[b])).collect();
    for (i, t) in s.all.iter().enumerate().filter(|(_, t)| t.scope) {
        if i % 64 == 0 {
            check(s.cx)?;
        }
        let mut own = None;
        if t.new_collision() {
            own = s.sampler_of[i];
            if t.player && own.is_none() {
                own = s.nearest(t).filter(|&k| !zero(&shows[k]));
                out.counts.borrowed += usize::from(own.is_some());
            }
        }
        let ungrouped = t.ungrouped();
        if !ungrouped && own.is_none() {
            continue;
        }
        let mut draw = if ungrouped { vec![0; s.words] } else { t.draw.clone() };
        if ungrouped {
            for (row, choice) in s.seen.iter().zip(&pick) {
                if let Some(b) = choice.filter(|_| row.sees(i)) {
                    set(&mut draw, b);
                }
            }
            if t.collision {
                for b in bits(t.display.as_deref().unwrap_or_default(), s.words) {
                    set(&mut draw, b);
                }
            }
        }
        let display = own.map(|k| shows[k].clone());
        if let Some(d) = &display {
            for (a, b) in draw.iter_mut().zip(d) {
                *a |= b;
            }
        }
        if ungrouped {
            if zero(&draw) {
                out.counts.unseen += 1
            } else {
                out.counts.grouped += 1
            }
        }
        out.assigned.push(Assignment { i, draw, display });
    }
    Ok(())
}
