use crate::areas::spread_distances;
use crate::compact::{CompactHeightfield, Place};
use crate::{filled, push, BORDER_REG, NULL_AREA};
use sb_io::Result;

/// The most steps along a contour before giving up on it.
const MAX_CONTOUR_STEPS: usize = 40_000;

const STACK_COUNT: usize = 8;

/// Fills in how far every span is from the edge of its area.
pub fn build_distance_field(compact: &mut CompactHeightfield) -> Result<()> {
    let mut dist = filled(0xFFFF, compact.spans.len())?;
    for place in compact.places() {
        let area = compact.areas[place.index];
        let inside =
            (0..4).all(|dir| compact.neighbour(place, dir).is_some_and(|next| compact.areas[next.index] == area));
        if !inside {
            dist[place.index] = 0;
        }
    }
    spread_distances(compact, &mut dist);
    compact.max_distance = dist.iter().copied().max().unwrap_or(0).max(0);
    compact.dist = box_blur(compact, &dist)?;
    Ok(())
}

fn box_blur(compact: &CompactHeightfield, src: &[i32]) -> Result<Vec<i32>> {
    const THRESHOLD: i32 = 2;
    let mut blurred = filled(0, src.len())?;
    for place in compact.places() {
        let own = src[place.index];
        if own <= THRESHOLD {
            blurred[place.index] = own;
            continue;
        }
        let mut sum = own;
        for dir in 0..4 {
            match compact.neighbour(place, dir) {
                Some(beside) => {
                    sum += src[beside.index];
                    sum += compact.neighbour(beside, (dir + 1) & 3).map_or(own, |across| src[across.index]);
                }
                None => sum += own * 2,
            }
        }
        blurred[place.index] = (sum + 5) / 9;
    }
    Ok(blurred)
}

/// The region of each span and its distance to where that region started.
struct Assigned {
    reg: Vec<i32>,
    dist: Vec<i32>,
}

/// Divides the walkable spans into regions by flooding from the spans that are furthest inside, and drops or merges the
/// small ones.
pub fn build_regions(compact: &mut CompactHeightfield, min_region_area: i32, merge_region_area: i32) -> Result<()> {
    const EXPAND_ITERATIONS: usize = 8;
    let (width, height) = (compact.width, compact.height);
    let mut stacks: [Vec<Option<Place>>; STACK_COUNT] = Default::default();
    let mut flood_stack = Vec::new();
    let mut to = Assigned { reg: filled(0, compact.spans.len())?, dist: filled(0, compact.spans.len())? };
    let mut region = 1;
    let mut level = compact.max_distance.wrapping_add(1) & !1;

    if compact.border_size > 0 {
        let border_width = width.min(compact.border_size);
        let border_height = height.min(compact.border_size);
        let sides = [
            (0..border_width, 0..height),
            (width - border_width..width, 0..height),
            (0..width, 0..border_height),
            (0..width, height - border_height..height),
        ];
        for (xs, zs) in sides {
            for z in zs {
                for x in xs.clone() {
                    for index in compact.cell(x, z) {
                        if compact.areas[index] != NULL_AREA {
                            to.reg[index] = region | BORDER_REG;
                        }
                    }
                }
            }
            region += 1;
        }
    }

    let mut current = STACK_COUNT - 1;
    while level > 0 {
        level = if level >= 2 { level - 2 } else { 0 };
        current = (current + 1) % STACK_COUNT;
        if current == 0 {
            sort_cells_by_level(level, compact, &to.reg, &mut stacks)?;
        } else {
            let (before, after) = stacks.split_at_mut(current);
            for &place in before[current - 1].iter().flatten().filter(|place| to.reg[place.index] == 0) {
                push(&mut after[0], Some(place))?;
            }
        }
        expand_regions(EXPAND_ITERATIONS, level, compact, &mut to, &mut stacks[current])?;
        for &place in stacks[current].iter().flatten() {
            if to.reg[place.index] == 0 && flood_region(place, level, region, compact, &mut to, &mut flood_stack)? {
                region += 1;
            }
        }
    }

    // What is left, however far
    let stack = &mut stacks[0];
    stack.clear();
    for place in compact.places() {
        if to.reg[place.index] == 0 && compact.areas[place.index] != NULL_AREA {
            push(stack, Some(place))?;
        }
    }
    expand_regions(EXPAND_ITERATIONS * 8, 0, compact, &mut to, stack)?;

    compact.max_regions = merge_and_filter_regions(min_region_area, merge_region_area, region, compact, &mut to.reg)?;
    for (span, reg) in compact.spans.iter_mut().zip(to.reg) {
        span.reg = reg;
    }
    Ok(())
}

/// Puts the spans without a region on the stacks of the next eight levels.
fn sort_cells_by_level(
    start_level: i32,
    compact: &CompactHeightfield,
    reg: &[i32],
    stacks: &mut [Vec<Option<Place>>; STACK_COUNT],
) -> Result<()> {
    let start_level = start_level >> 1;
    stacks.iter_mut().for_each(Vec::clear);
    for place in compact.places() {
        if compact.areas[place.index] == NULL_AREA || reg[place.index] != 0 {
            continue;
        }
        let stack = (start_level - (compact.dist[place.index] >> 1)).max(0) as usize;
        if let Some(stack) = stacks.get_mut(stack) {
            push(stack, Some(place))?;
        }
    }
    Ok(())
}

/// Grows the regions into the spans on the stack, a cell at a time. Those that got a region become `None`.
fn expand_regions(
    max_iterations: usize,
    level: i32,
    compact: &CompactHeightfield,
    to: &mut Assigned,
    stack: &mut [Option<Place>],
) -> Result<()> {
    for entry in stack.iter_mut() {
        if entry.is_some_and(|place| to.reg[place.index] != 0) {
            *entry = None;
        }
    }

    let mut dirty = Vec::new();
    let mut iterations = 0;
    while !stack.is_empty() {
        dirty.clear();
        for entry in stack.iter_mut() {
            let Some(place) = *entry else { continue };
            let area = compact.areas[place.index];
            let mut reg = to.reg[place.index];
            let mut nearest = 0xFFFF;
            for dir in 0..4 {
                let Some(next) = compact.neighbour(place, dir) else { continue };
                let next_reg = to.reg[next.index];
                if compact.areas[next.index] == area
                    && next_reg > 0
                    && next_reg & BORDER_REG == 0
                    && to.dist[next.index] + 2 < nearest
                {
                    reg = next_reg;
                    nearest = to.dist[next.index] + 2;
                }
            }
            if reg != 0 {
                *entry = None;
                push(&mut dirty, (place.index, reg, nearest))?;
            }
        }
        // Only now, so that a pass grows each region by one cell
        for &(index, reg, dist) in &dirty {
            to.reg[index] = reg;
            to.dist[index] = dist;
        }
        if dirty.is_empty() {
            break;
        }
        if level > 0 {
            iterations += 1;
            if iterations >= max_iterations {
                break;
            }
        }
    }
    Ok(())
}

/// Starts a region at a span and floods it to the level. False if no span was left to it.
fn flood_region(
    start: Place,
    level: i32,
    region: i32,
    compact: &CompactHeightfield,
    to: &mut Assigned,
    stack: &mut Vec<Place>,
) -> Result<bool> {
    let area = compact.areas[start.index];
    stack.clear();
    push(stack, start)?;
    to.reg[start.index] = region;
    to.dist[start.index] = 0;
    let level = if level >= 2 { level - 2 } else { 0 };
    let mut count = 0;

    while let Some(place) = stack.pop() {
        // A span beside another region isn't taken
        let is_other = |index: usize| {
            let reg = to.reg[index];
            compact.areas[index] == area && reg != 0 && reg != region
        };
        let beside_other = (0..4).any(|dir| {
            let Some(beside) = compact.neighbour(place, dir) else { return false };
            if compact.areas[beside.index] != area || to.reg[beside.index] & BORDER_REG != 0 {
                return false;
            }
            is_other(beside.index)
                || compact.neighbour(beside, (dir + 1) & 3).is_some_and(|across| is_other(across.index))
        });
        if beside_other {
            to.reg[place.index] = 0;
            continue;
        }

        count += 1;
        for dir in 0..4 {
            let Some(next) = compact.neighbour(place, dir) else { continue };
            if compact.areas[next.index] == area && compact.dist[next.index] >= level && to.reg[next.index] == 0 {
                to.reg[next.index] = region;
                to.dist[next.index] = 0;
                push(stack, next)?;
            }
        }
    }
    Ok(count > 0)
}

#[derive(Debug, Clone, Default)]
struct Region {
    span_count: i32,
    id: i32,
    area_type: i32,
    visited: bool,
    /// Has spans above each other.
    overlap: bool,
    /// The regions around it, in the order they are met along its contour.
    connections: Vec<i32>,
    /// The regions above and below it.
    floors: Vec<i32>,
}

impl Region {
    /// Whether it still is a region of its own, not one of the border.
    fn is_real(&self) -> bool {
        self.id != 0 && self.id & BORDER_REG == 0
    }

    fn add_unique_floor(&mut self, region: i32) -> Result<()> {
        if !self.floors.contains(&region) {
            push(&mut self.floors, region)?;
        }
        Ok(())
    }

    fn remove_adjacent_neighbours(&mut self) {
        let mut i = 0;
        while i < self.connections.len() && self.connections.len() > 1 {
            let next = (i + 1) % self.connections.len();
            if self.connections[i] == self.connections[next] {
                self.connections.remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn replace_neighbour(&mut self, old: i32, new: i32) {
        let mut changed = false;
        for connection in self.connections.iter_mut().filter(|connection| **connection == old) {
            *connection = new;
            changed = true;
        }
        for floor in self.floors.iter_mut().filter(|floor| **floor == old) {
            *floor = new;
        }
        if changed {
            self.remove_adjacent_neighbours();
        }
    }

    fn can_merge_with(&self, other: &Self) -> bool {
        self.area_type == other.area_type
            && self.connections.iter().filter(|&&connection| connection == other.id).count() <= 1
            && !self.floors.contains(&other.id)
    }
}

/// Merges a region into another at the place where their contours meet. False if they don't.
fn merge_regions(regions: &mut [Region], into: usize, from: usize) -> Result<bool> {
    let (a, b) = (&regions[into], &regions[from]);
    let Some(at_a) = a.connections.iter().position(|&connection| connection == b.id) else { return Ok(false) };
    let Some(at_b) = b.connections.iter().position(|&connection| connection == a.id) else { return Ok(false) };
    let after = |connections: &[i32], at: usize| -> Vec<i32> {
        (1..connections.len()).map(|i| connections[(at + i) % connections.len()]).collect()
    };
    let mut connections = after(&a.connections, at_a);
    connections.extend(after(&b.connections, at_b));

    let from = &mut regions[from];
    let span_count = std::mem::take(&mut from.span_count);
    from.connections.clear();
    let floors = from.floors.clone();
    let into = &mut regions[into];
    into.connections = connections;
    into.remove_adjacent_neighbours();
    for floor in floors {
        into.add_unique_floor(floor)?;
    }
    into.span_count += span_count;
    Ok(true)
}

/// Whether the span has another region in this direction.
fn is_solid_edge(compact: &CompactHeightfield, reg: &[i32], place: Place, dir: usize) -> bool {
    compact.neighbour(place, dir).map_or(0, |next| reg[next.index]) != reg[place.index]
}

/// The regions around the one of this span, from an edge of it on.
fn walk_contour(mut place: Place, mut dir: usize, compact: &CompactHeightfield, reg: &[i32]) -> Result<Vec<i32>> {
    let (start, start_dir) = (place.index, dir);
    let neighbour_reg = |place: Place, dir: usize| compact.neighbour(place, dir).map_or(0, |next| reg[next.index]);
    let mut current = neighbour_reg(place, dir);
    let mut contour = vec![current];
    for _ in 1..MAX_CONTOUR_STEPS {
        if is_solid_edge(compact, reg, place, dir) {
            let beside = neighbour_reg(place, dir);
            if beside != current {
                current = beside;
                push(&mut contour, current)?;
            }
            dir = (dir + 1) & 3;
        } else {
            match compact.neighbour(place, dir) {
                Some(next) => place = next,
                None => return Ok(contour),
            }
            dir = (dir + 3) & 3;
        }
        if place.index == start && dir == start_dir {
            break;
        }
    }
    if contour.len() > 1 {
        let mut i = 0;
        while i < contour.len() {
            if contour[i] == contour[(i + 1) % contour.len()] {
                contour.remove(i);
            } else {
                i += 1;
            }
        }
    }
    Ok(contour)
}

/// Drops groups of regions that are too small, merges small regions into their neighbours, and numbers what is left
/// from 1. Returns the highest number.
fn merge_and_filter_regions(
    min_region_area: i32,
    merge_region_size: i32,
    max_region_id: i32,
    compact: &CompactHeightfield,
    reg: &mut [i32],
) -> Result<i32> {
    let count = max_region_id + 1;
    let mut regions = filled(Region::default(), count as usize)?;
    for (region, id) in regions.iter_mut().zip(0..) {
        region.id = id;
    }

    for z in 0..compact.height {
        for x in 0..compact.width {
            let cell = compact.cell(x, z);
            for index in cell.clone() {
                let id = reg[index];
                if id == 0 || id >= count {
                    continue;
                }
                let region = &mut regions[id as usize];
                region.span_count += 1;
                for other in cell.clone().filter(|&other| other != index) {
                    let floor = reg[other];
                    if floor == 0 || floor >= count {
                        continue;
                    }
                    if floor == id {
                        region.overlap = true;
                    }
                    region.add_unique_floor(floor)?;
                }
                if !region.connections.is_empty() {
                    continue;
                }
                region.area_type = compact.areas[index];
                let place = Place { x, z, index };
                if let Some(dir) = (0..4).find(|&dir| is_solid_edge(compact, reg, place, dir)) {
                    region.connections = walk_contour(place, dir, compact, reg)?;
                }
            }
        }
    }

    // Groups of connected regions that are too small together, unless they reach the border
    let mut stack = Vec::new();
    let mut group = Vec::new();
    for i in 0..regions.len() {
        if !regions[i].is_real() || regions[i].span_count == 0 || regions[i].visited {
            continue;
        }
        let mut connects_to_border = false;
        let mut span_count = 0i32;
        group.clear();
        regions[i].visited = true;
        stack.push(i);
        while let Some(member) = stack.pop() {
            span_count += regions[member].span_count;
            group.push(member);
            for k in 0..regions[member].connections.len() {
                let connection = regions[member].connections[k];
                if connection & BORDER_REG != 0 {
                    connects_to_border = true;
                    continue;
                }
                let neighbour = &mut regions[connection as usize];
                if !neighbour.visited && neighbour.is_real() {
                    neighbour.visited = true;
                    stack.push(neighbour.id as usize);
                }
            }
        }
        if span_count < min_region_area && !connects_to_border {
            for &member in &group {
                regions[member].span_count = 0;
                regions[member].id = 0;
            }
        }
    }

    // Small regions, and those that don't reach unwalkable ground, into their smallest neighbour
    loop {
        let mut merged = false;
        for i in 0..regions.len() {
            let region = &regions[i];
            if !region.is_real() || region.overlap || region.span_count == 0 {
                continue;
            }
            if region.span_count > merge_region_size && region.connections.contains(&0) {
                continue;
            }
            let mut smallest = 0xFFF_FFFF;
            let mut into = region.id;
            for &connection in region.connections.iter().filter(|&&connection| connection & BORDER_REG == 0) {
                let neighbour = &regions[connection as usize];
                if neighbour.is_real()
                    && !neighbour.overlap
                    && neighbour.span_count < smallest
                    && region.can_merge_with(neighbour)
                    && neighbour.can_merge_with(region)
                {
                    smallest = neighbour.span_count;
                    into = neighbour.id;
                }
            }
            let old = region.id;
            if into != old && merge_regions(&mut regions, into as usize, i)? {
                for region in regions.iter_mut().filter(|region| region.is_real()) {
                    if region.id == old {
                        region.id = into;
                    }
                    region.replace_neighbour(old, into);
                }
                merged = true;
            }
        }
        if !merged {
            break;
        }
    }

    // Merged regions have the same number, and none has that of one that was merged into another
    let mut numbers = filled(0, regions.len())?;
    let mut max_region_id = 0;
    for region in regions.iter_mut().filter(|region| region.is_real()) {
        let number = &mut numbers[region.id as usize];
        if *number == 0 {
            max_region_id += 1;
            *number = max_region_id;
        }
        region.id = *number;
    }
    for reg in reg.iter_mut().filter(|reg| **reg & BORDER_REG == 0) {
        *reg = regions[*reg as usize].id;
    }
    Ok(max_region_id)
}
