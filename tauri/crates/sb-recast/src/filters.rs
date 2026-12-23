use crate::heightfield::{Node, NONE};
use crate::{Heightfield, DIR_OFFSET_X, DIR_OFFSET_Z, MAX_HEIGHT, NULL_AREA};

/// Makes a span walkable that is at most a climb above the walkable one below it, such as a kerb.
pub fn filter_low_hanging_walkable_obstacles(walkable_climb: i32, heightfield: &mut Heightfield) {
    for &first in &heightfield.first {
        let mut at = first;
        // The span below: whether it was walkable before this filter, its area now, and its top
        let (mut was_walkable, mut area, mut below) = (false, NULL_AREA, 0);
        while at != NONE {
            let Node { span, next } = &mut heightfield.nodes[at as usize];
            let walkable = span.area != NULL_AREA;
            if !walkable && was_walkable && span.smax - below <= walkable_climb {
                span.area = area;
            }
            was_walkable = walkable;
            area = span.area;
            below = span.smax;
            at = *next;
        }
    }
}

/// Makes spans unwalkable that are beside a drop deeper than a climb, or on a slope too steep for one.
pub fn filter_ledge_spans(walkable_height: i32, walkable_climb: i32, heightfield: &mut Heightfield) {
    for z in 0..heightfield.height {
        for x in 0..heightfield.width {
            let mut at = heightfield.first[(x + z * heightfield.width) as usize];
            while at != NONE {
                let next = heightfield.nodes[at as usize].next;
                if is_ledge(walkable_height, walkable_climb, heightfield, x, z, at) {
                    heightfield.nodes[at as usize].span.area = NULL_AREA;
                }
                at = next;
            }
        }
    }
}

fn is_ledge(walkable_height: i32, walkable_climb: i32, hf: &Heightfield, x: i32, z: i32, at: u32) -> bool {
    let Node { span, next } = hf.nodes[at as usize];
    if span.area == NULL_AREA {
        return false;
    }
    let deeper_than_climb = walkable_climb.wrapping_neg().wrapping_sub(1);
    let ceiling_above = |next: u32| if next == NONE { MAX_HEIGHT } else { hf.nodes[next as usize].span.smin };
    let floor = span.smax;
    let ceiling = ceiling_above(next);

    // The deepest step to a neighbour, and the lowest and highest neighbours that can be stepped to
    let mut deepest = MAX_HEIGHT;
    let (mut lowest, mut highest) = (floor, floor);
    for dir in 0..4 {
        let (nx, nz) = (x + DIR_OFFSET_X[dir], z + DIR_OFFSET_Z[dir]);
        if nx < 0 || nz < 0 || nx >= hf.width || nz >= hf.height {
            deepest = deeper_than_climb;
            break;
        }
        let mut neighbour = hf.first[(nx + nz * hf.width) as usize];
        // The gap below the first span
        if ceiling.min(ceiling_above(neighbour)) - floor >= walkable_height {
            deepest = deeper_than_climb;
            break;
        }
        while neighbour != NONE {
            let Node { span, next } = hf.nodes[neighbour as usize];
            if ceiling.min(ceiling_above(next)) - floor.max(span.smax) >= walkable_height {
                let step = span.smax - floor;
                deepest = deepest.min(step);
                if step.abs() as f32 <= walkable_climb as f32 {
                    lowest = lowest.min(span.smax);
                    highest = highest.max(span.smax);
                } else if step < walkable_climb.wrapping_neg() {
                    break;
                }
            }
            neighbour = next;
        }
    }
    deepest < walkable_climb.wrapping_neg() || highest - lowest > walkable_climb
}

/// Makes spans unwalkable that have less than the walkable height above them.
pub fn filter_walkable_low_height_spans(walkable_height: i32, heightfield: &mut Heightfield) {
    for i in 0..heightfield.nodes.len() {
        let Node { span, next } = heightfield.nodes[i];
        let ceiling = if next == NONE { MAX_HEIGHT } else { heightfield.nodes[next as usize].span.smin };
        if ceiling - span.smax < walkable_height {
            heightfield.nodes[i].span.area = NULL_AREA;
        }
    }
}
