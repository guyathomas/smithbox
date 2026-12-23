use crate::compact::{CompactHeightfield, Place};
use crate::mesh::{intersect, left, left_on, next, previous, v_equal, Point};
use crate::sort::sort_unstable_dotnet;
use crate::{filled, push, BORDER_REG};
use sb_io::{Error, Result, Vector3};

/// Set in the fourth value of a contour's vertex that is only there because of the border.
pub const BORDER_VERTEX: i32 = 0x10000;

/// Set in the fourth value of a contour's vertex where another area begins.
pub const AREA_BORDER: i32 = 0x20000;

const REG_MASK: i32 = 0xFFFF;

/// The most steps along a contour before giving up on it.
const MAX_CONTOUR_STEPS: usize = 40_000;

/// The outline of a region, simplified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contour {
    /// X, Y and Z in cells, then the region on the other side of the edge that starts here, with the flags. Empty once
    /// the contour is merged into another.
    pub verts: Vec<[i32; 4]>,
    pub reg: i32,
    pub area: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContourSet {
    pub conts: Vec<Contour>,
    pub bmin: Vector3,
    pub bmax: Vector3,
    pub cs: f32,
    pub ch: f32,
    pub width: i32,
    pub height: i32,
    pub border_size: i32,
    pub max_error: f32,
}

/// Traces the outline of every region and simplifies it: it strays at most `max_error` cells from the cells, and its
/// edges along walls are at most `max_edge_len` cells long (0 for no limit). Holes are joined to the outline around them.
pub fn build_contours(compact: &CompactHeightfield, max_error: f32, max_edge_len: i32) -> Result<ContourSet> {
    let border_size = compact.border_size;
    let mut set = ContourSet {
        conts: Vec::new(),
        bmin: compact.bmin,
        bmax: compact.bmax,
        cs: compact.cs,
        ch: compact.ch,
        width: compact.width.wrapping_sub(border_size.wrapping_mul(2)),
        height: compact.height.wrapping_sub(border_size.wrapping_mul(2)),
        border_size,
        max_error,
    };
    if border_size > 0 {
        let border = border_size as f32 * compact.cs;
        set.bmin.x += border;
        set.bmin.z += border;
        set.bmax.x -= border;
        set.bmax.z -= border;
    }

    // The sides of each span that another region is on, one bit for each direction
    let mut flags = filled(0u8, compact.spans.len())?;
    for place in compact.places() {
        let reg = compact.spans[place.index].reg;
        if reg == 0 || reg & BORDER_REG != 0 {
            continue;
        }
        for dir in 0..4 {
            if compact.neighbour(place, dir).map_or(0, |next| compact.spans[next.index].reg) != reg {
                flags[place.index] |= 1 << dir;
            }
        }
    }

    for place in compact.places() {
        if flags[place.index] == 0 || flags[place.index] == 0xF {
            flags[place.index] = 0;
            continue;
        }
        let reg = compact.spans[place.index].reg;
        let points = walk_contour(place, compact, &mut flags)?;
        let mut verts = simplify_contour(&points, max_error, max_edge_len);
        remove_degenerate_segments(&mut verts);
        if verts.len() < 3 {
            continue;
        }
        if border_size > 0 {
            for vert in &mut verts {
                vert[0] -= border_size;
                vert[2] -= border_size;
            }
        }
        set.conts.push(Contour { verts, reg, area: compact.areas[place.index] });
    }
    merge_holes(&mut set.conts, compact.max_regions)?;
    Ok(set)
}

/// The height of a cell's corner, and whether it is a vertex that only the border causes.
fn corner_height(place: Place, dir: usize, compact: &CompactHeightfield) -> (i32, bool) {
    let next_dir = (dir + 1) & 3;
    let region = |place: Place| compact.spans[place.index].reg | (compact.areas[place.index] << 16);
    let y = |place: Place| compact.spans[place.index].y;

    // The four cells around the corner
    let mut height = y(place);
    let mut regs = [region(place), 0, 0, 0];
    if let Some(beside) = compact.neighbour(place, dir) {
        height = height.max(y(beside));
        regs[1] = region(beside);
        if let Some(across) = compact.neighbour(beside, next_dir) {
            height = height.max(y(across));
            regs[2] = region(across);
        }
    }
    if let Some(beside) = compact.neighbour(place, next_dir) {
        height = height.max(y(beside));
        regs[3] = region(beside);
        if let Some(across) = compact.neighbour(beside, dir) {
            height = height.max(y(across));
            regs[2] = region(across);
        }
    }

    let is_border_vertex = (0..4).any(|i| {
        let [a, b, c, d] = [regs[i], regs[(i + 1) & 3], regs[(i + 2) & 3], regs[(i + 3) & 3]];
        let two_same_borders = a & b & BORDER_REG != 0 && a == b;
        let two_inside = (c | d) & BORDER_REG == 0;
        let same_area = c >> 16 == d >> 16;
        two_same_borders && two_inside && same_area && regs.iter().all(|&reg| reg != 0)
    });
    (height, is_border_vertex)
}

/// The corners along the outline of a region, from an edge of this span on. Clears the edges it passes.
fn walk_contour(mut place: Place, compact: &CompactHeightfield, flags: &mut [u8]) -> Result<Vec<[i32; 4]>> {
    let mut dir = flags[place.index].trailing_zeros() as usize;
    let (start, start_dir) = (place.index, dir);
    let area = compact.areas[place.index];
    let mut points = Vec::new();
    for _ in 1..MAX_CONTOUR_STEPS {
        if flags[place.index] & (1 << dir) != 0 {
            let (y, is_border_vertex) = corner_height(place, dir, compact);
            let (x, z) = match dir {
                0 => (place.x, place.z + 1),
                1 => (place.x + 1, place.z + 1),
                2 => (place.x + 1, place.z),
                _ => (place.x, place.z),
            };
            let mut reg = 0;
            if let Some(beside) = compact.neighbour(place, dir) {
                reg = compact.spans[beside.index].reg;
                if compact.areas[beside.index] != area {
                    reg |= AREA_BORDER;
                }
            }
            if is_border_vertex {
                reg |= BORDER_VERTEX;
            }
            push(&mut points, [x, y, z, reg])?;
            flags[place.index] &= !(1 << dir);
            dir = (dir + 1) & 3;
        } else {
            match compact.neighbour(place, dir) {
                Some(next) => place = next,
                None => break,
            }
            dir = (dir + 3) & 3;
        }
        if place.index == start && dir == start_dir {
            break;
        }
    }
    Ok(points)
}

/// The square of the distance from a point to a segment, seen from above.
fn distance_pt_seg(point: [i32; 4], p: [i32; 4], q: [i32; 4]) -> f32 {
    let ([x, _, z, _], [px, _, pz, _], [qx, _, qz, _]) = (point, p, q);
    let pqx = (qx - px) as f32;
    let pqz = (qz - pz) as f32;
    let dx = (x - px) as f32;
    let dz = (z - pz) as f32;
    let d = pqx * pqx + pqz * pqz;
    let mut t = pqx * dx + pqz * dz;
    if d > 0.0 {
        t /= d;
    }
    t = t.clamp(0.0, 1.0);
    let dx = px as f32 + t * pqx - x as f32;
    let dz = pz as f32 + t * pqz - z as f32;
    dx * dx + dz * dz
}

/// Keeps the corners where the neighbouring region changes, and as many of the others as the limits need.
fn simplify_contour(points: &[[i32; 4]], max_error: f32, max_edge_len: i32) -> Vec<[i32; 4]> {
    let count = points.len();
    // While it is built, the fourth value is the index in `points`
    let corner = |i: usize| [points[i][0], points[i][1], points[i][2], i as i32];
    let is_before = |a: [i32; 4], b: [i32; 4]| a[0] < b[0] || (a[0] == b[0] && a[2] < b[2]);
    let mut simplified: Vec<[i32; 4]> = Vec::new();

    if points.iter().any(|point| point[3] & REG_MASK != 0) {
        for i in 0..count {
            let (reg, next_reg) = (points[i][3], points[(i + 1) % count][3]);
            if reg & REG_MASK != next_reg & REG_MASK || reg & AREA_BORDER != next_reg & AREA_BORDER {
                simplified.push(corner(i));
            }
        }
    }
    if simplified.is_empty() {
        // No corner has to stay: start with the lower left and the upper right one
        let (mut lower_left, mut upper_right) = (0, 0);
        for i in 0..count {
            if is_before(points[i], points[lower_left]) {
                lower_left = i;
            }
            if is_before(points[upper_right], points[i]) {
                upper_right = i;
            }
        }
        simplified.extend([corner(lower_left), corner(upper_right)]);
    }

    // Add the corner that is furthest off until all are within the error
    let mut i = 0;
    while i < simplified.len() {
        let (mut a, mut b) = (simplified[i], simplified[(i + 1) % simplified.len()]);
        // Always from the lower left, so that both regions at an edge simplify it the same way
        let (step, mut at, end);
        if is_before(a, b) {
            step = 1;
            at = (a[3] as usize + step) % count;
            end = b[3] as usize;
        } else {
            step = count - 1;
            at = (b[3] as usize + step) % count;
            end = a[3] as usize;
            std::mem::swap(&mut a, &mut b);
        }
        let mut furthest = None;
        let mut max_deviation = 0f32;
        // Only edges along walls and other areas
        if points[at][3] & REG_MASK == 0 || points[at][3] & AREA_BORDER != 0 {
            while at != end {
                let deviation = distance_pt_seg(points[at], a, b);
                if deviation > max_deviation {
                    max_deviation = deviation;
                    furthest = Some(at);
                }
                at = (at + step) % count;
            }
        }
        match furthest {
            Some(furthest) if max_deviation > max_error * max_error => simplified.insert(i + 1, corner(furthest)),
            _ => i += 1,
        }
    }

    // Halve the edges along walls that are too long
    if max_edge_len > 0 {
        let mut i = 0;
        while i < simplified.len() {
            let (a, b) = (simplified[i], simplified[(i + 1) % simplified.len()]);
            let (at_a, at_b) = (a[3] as usize, b[3] as usize);
            let mut middle = None;
            if points[(at_a + 1) % count][3] & REG_MASK == 0 {
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let length = dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz));
                if length > max_edge_len.wrapping_mul(max_edge_len) {
                    let between = if at_b < at_a { at_b + count - at_a } else { at_b - at_a };
                    if between > 1 {
                        let half = if is_before(a, b) { between / 2 } else { between.div_ceil(2) };
                        middle = Some((at_a + half) % count);
                    }
                }
            }
            match middle {
                Some(middle) => simplified.insert(i + 1, corner(middle)),
                None => i += 1,
            }
        }
    }

    for vert in &mut simplified {
        // The region is that of the edge after the corner, the vertex flag the corner's own
        let own = vert[3] as usize;
        vert[3] = (points[(own + 1) % count][3] & (REG_MASK | AREA_BORDER)) | (points[own][3] & BORDER_VERTEX);
    }
    simplified
}

/// Removes corners that are at the same place as the next, seen from above.
fn remove_degenerate_segments(simplified: &mut Vec<[i32; 4]>) {
    let mut i = 0;
    while i < simplified.len() {
        if v_equal(xz(simplified[i]), xz(simplified[next(i, simplified.len())])) {
            simplified.remove(i);
        }
        // Also after removing one, as in C#: the corner that moved up isn't looked at
        i += 1;
    }
}

pub(crate) fn xz(vert: [i32; 4]) -> Point {
    [vert[0], vert[2]]
}

fn signed_area(verts: &[[i32; 4]]) -> i32 {
    let mut area = 0i32;
    for (i, a) in verts.iter().enumerate() {
        let b = verts[previous(i, verts.len())];
        area = area.wrapping_add(a[0].wrapping_mul(b[2])).wrapping_sub(b[0].wrapping_mul(a[2]));
    }
    area.wrapping_add(1) / 2
}

#[derive(Clone, Copy)]
struct Hole {
    /// The index of its contour.
    contour: usize,
    leftmost: usize,
    min: Point,
}

/// Joins contours that run the other way round, which are holes, to the outline of their region.
fn merge_holes(conts: &mut [Contour], max_regions: i32) -> Result<()> {
    let is_hole: Vec<bool> = conts.iter().map(|contour| signed_area(&contour.verts) < 0).collect();
    if !is_hole.contains(&true) {
        return Ok(());
    }
    let mut outlines: Vec<Option<usize>> = filled(None, max_regions as usize + 1)?;
    let mut holes: Vec<Vec<Hole>> = filled(Vec::new(), max_regions as usize + 1)?;
    for (i, contour) in conts.iter().enumerate() {
        if is_hole[i] {
            holes[contour.reg as usize].push(leftmost_vertex(i, &contour.verts));
        } else if outlines[contour.reg as usize].replace(i).is_some() {
            return Err(Error::invalid_data(format!("Region {} has several outlines.", contour.reg)));
        }
    }
    for (reg, (outline, mut holes)) in outlines.into_iter().zip(holes).enumerate() {
        if holes.is_empty() {
            continue;
        }
        let Some(outline) = outline else {
            return Err(Error::invalid_data(format!(
                "The outline of region {reg} is bad: its contour is likely simplified too much."
            )));
        };
        merge_region_holes(conts, outline, &mut holes)?;
    }
    Ok(())
}

fn leftmost_vertex(contour: usize, verts: &[[i32; 4]]) -> Hole {
    let mut leftmost = 0;
    for (i, vert) in verts.iter().enumerate() {
        if xz(*vert) < xz(verts[leftmost]) {
            leftmost = i;
        }
    }
    Hole { contour, leftmost, min: xz(verts[leftmost]) }
}

fn merge_region_holes(conts: &mut [Contour], outline: usize, holes: &mut [Hole]) -> Result<()> {
    // From left to right
    sort_unstable_dotnet(holes, |a, b| a.min < b.min);
    let max_verts =
        conts[outline].verts.len() + holes.iter().map(|hole| conts[hole.contour].verts.len()).sum::<usize>();

    // An outline vertex and how far it is from the hole's
    let mut diagonals: Vec<(usize, i32)> = Vec::new();
    for i in 0..holes.len() {
        let verts = &conts[outline].verts;
        let hole = &conts[holes[i].contour].verts;
        let mut corner = holes[i].leftmost;
        let mut found = None;
        for _ in 0..hole.len() {
            let from = xz(hole[corner]);
            diagonals.clear();
            for (k, vert) in verts.iter().enumerate() {
                if !in_cone(k, verts, from) {
                    continue;
                }
                // The outline grows by two more vertices with every hole than C# has room for
                if diagonals.len() == max_verts {
                    return Err(Error::invalid_data("A region has too many holes."));
                }
                let (dx, dz) = (vert[0] - from[0], vert[2] - from[1]);
                diagonals.push((k, dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz))));
            }
            sort_unstable_dotnet(&mut diagonals, |a, b| a.1 < b.1);

            // The shortest that crosses neither the outline nor a hole that is still to be joined
            found = diagonals.iter().map(|&(k, _)| k).find(|&k| {
                let to = xz(verts[k]);
                !intersects_contour(to, from, Some(k), verts)
                    && !holes[i..].iter().any(|hole| intersects_contour(to, from, None, &conts[hole.contour].verts))
            });
            if found.is_some() {
                break;
            }
            corner = (corner + 1) % hole.len();
        }
        // Without one the hole stays a contour of its own
        if let Some(k) = found {
            let hole = std::mem::take(&mut conts[holes[i].contour].verts);
            merge_contours(&mut conts[outline].verts, &hole, k, corner);
        }
    }
    Ok(())
}

/// Inserts a hole into the outline, there and back along the diagonal between two of their vertices.
fn merge_contours(outline: &mut Vec<[i32; 4]>, hole: &[[i32; 4]], at_outline: usize, at_hole: usize) {
    let around = |verts: &[[i32; 4]], at: usize| -> Vec<[i32; 4]> {
        (0..=verts.len()).map(|i| verts[(at + i) % verts.len()]).collect()
    };
    let mut merged = around(outline, at_outline);
    merged.extend(around(hole, at_hole));
    *outline = merged;
}

/// Whether a segment crosses an edge of the contour. The edges at `skip` don't count.
fn intersects_contour(d0: Point, d1: Point, skip: Option<usize>, verts: &[[i32; 4]]) -> bool {
    (0..verts.len()).any(|k| {
        let k1 = next(k, verts.len());
        if skip == Some(k) || skip == Some(k1) {
            return false;
        }
        let (p0, p1) = (xz(verts[k]), xz(verts[k1]));
        if v_equal(d0, p0) || v_equal(d1, p0) || v_equal(d0, p1) || v_equal(d1, p1) {
            return false;
        }
        intersect(d0, d1, p0, p1)
    })
}

/// Whether a point is inside the angle of the contour at vertex `i`.
fn in_cone(i: usize, verts: &[[i32; 4]], point: Point) -> bool {
    let at = xz(verts[i]);
    let after = xz(verts[next(i, verts.len())]);
    let before = xz(verts[previous(i, verts.len())]);
    if left_on(before, at, after) {
        left(at, point, before) && left(point, at, after)
    } else {
        !(left_on(at, point, after) && left_on(point, at, before))
    }
}
