//! Where cells are on their sheet, and what is wrong with them (`LayoutGeometry.cs`). Without ids or files, so that all of it
//! can be compared with C#.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::transfer::CellRect;

/// A cell as the rules see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellPlace {
    pub name: String,
    pub rect: CellRect,
}

/// What is wrong with a layout, with the cells it is about as indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// The end of the key of its text, `TEXVIEW_Layout_Check_...`.
    pub kind: &'static str,
    pub message: String,
    pub cells: Vec<usize>,
}

impl CellRect {
    pub fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }

    pub fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }

    pub(super) fn overlaps(&self, other: &Self) -> bool {
        i64::from(self.x) < other.right()
            && i64::from(other.x) < self.right()
            && i64::from(self.y) < other.bottom()
            && i64::from(other.y) < self.bottom()
    }

    fn holds(&self, other: &Self) -> bool {
        other.x >= self.x && other.y >= self.y && other.right() <= self.right() && other.bottom() <= self.bottom()
    }
}

/// Of `MENU_ItemIcon_00123.png`: what comes before the last number, the number, and what follows.
pub fn split_number(name: &str) -> Option<(&str, &str, &str)> {
    let is_digit = |character: char| character.is_ascii_digit();
    let end = name.rfind(is_digit)? + 1;
    let start = name[..end]
        .rfind(|character| !is_digit(character))
        .map_or(0, |last| last + name[last..].chars().next().map_or(1, char::len_utf8));
    Some((&name[..start], &name[start..end], &name[end..]))
}

/// The number after a name with this start and end.
fn number_of(name: &str, prefix: &str, suffix: &str) -> Option<i64> {
    let (start, number, end) = split_number(name)?;
    let is_alike = same(start, prefix) && same(end, suffix);
    is_alike.then(|| number.parse().ok()).flatten()
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A name like that of another cell, with the next number. The first is `Cell_0.png`.
pub fn next_name(cells: &[CellPlace], like: Option<&str>) -> String {
    let taken: HashSet<_> = cells.iter().map(|cell| cell.name.to_lowercase()).collect();
    let is_free = |name: &String| !taken.contains(&name.to_lowercase());
    let like = like.unwrap_or("Cell_0.png");
    let Some((prefix, number, suffix)) = split_number(like) else {
        let (stem, extension) = like.rfind('.').filter(|dot| *dot > 0).map_or((like, ""), |dot| like.split_at(dot));
        return (1..).map(|number| format!("{stem}_{number}{extension}")).find(is_free).unwrap_or_default();
    };
    let last = cells.iter().filter_map(|cell| number_of(&cell.name, prefix, suffix)).max().unwrap_or(-1);
    let digits = number.len();
    (last + 1..).map(|number| format!("{prefix}{number:0digits$}{suffix}")).find(is_free).unwrap_or_default()
}

/// The next free place for a cell of this size on the grid of the others with it: down each column, then across. `None` when
/// there is none.
pub fn next_slot(cells: &[CellPlace], like: Option<CellRect>, width: i32, height: i32) -> Option<CellRect> {
    let size = like.unwrap_or(CellRect { x: 0, y: 0, width: 64, height: 64 });
    let (w, h) = (size.width.max(1), size.height.max(1));
    let alike = cells.iter().map(|cell| cell.rect).filter(|rect| (rect.width, rect.height) == (w, h));
    let alike: Vec<_> = alike.collect();
    let steps = |positions: BTreeSet<i32>, size: i32, end: i32| {
        let first = positions.first().copied().unwrap_or(0);
        let step = stride(&positions, size) as usize;
        (i64::from(first)..=i64::from(end) - i64::from(size)).step_by(step).map(|position| position as i32)
    };
    let xs = steps(alike.iter().map(|rect| rect.x).collect(), w, width);
    let ys = steps(alike.iter().map(|rect| rect.y).collect(), h, height);
    let mut slots = xs.flat_map(|x| ys.clone().map(move |y| CellRect { x, y, width: w, height: h }));
    slots.find(|slot| !cells.iter().any(|cell| cell.rect.overlaps(slot)))
}

/// The most common distance between neighbours, and at least the size of a cell.
fn stride(positions: &BTreeSet<i32>, size: i32) -> i32 {
    let mut gaps = BTreeMap::<i32, usize>::new();
    for (one, next) in positions.iter().zip(positions.iter().skip(1)) {
        let gap = next.saturating_sub(*one);
        if gap >= size {
            *gaps.entry(gap).or_default() += 1;
        }
    }
    // Of several, the smallest
    gaps.into_iter().rev().max_by_key(|(_, count)| *count).map_or(size, |(gap, _)| gap)
}

/// A free place for a cell of any size: at the edges of the others, on whole blocks of the compression, so that nothing beside
/// it has to be encoded again.
pub fn free_spot(taken: &[CellRect], w: i32, h: i32, width: i32, height: i32) -> Option<CellRect> {
    if w <= 0 || h <= 0 || w > width || h > height {
        return None;
    }
    let taken: Vec<_> = taken.iter().filter(|rect| rect.width > 0 && rect.height > 0).collect();
    let up = |edge: i64| (edge + 3) / 4 * 4;
    let edges = |of: fn(&CellRect) -> i64, size: i32, end: i32| -> BTreeSet<i64> {
        let edges = taken.iter().map(|rect| up(of(rect)));
        edges.chain([0]).filter(|edge| edge + i64::from(size) <= i64::from(end)).collect()
    };
    let (xs, ys) = (edges(CellRect::right, w, width), edges(CellRect::bottom, h, height));
    let mut spots = xs.iter().flat_map(|x| ys.iter().map(move |y| (*x as i32, *y as i32)));
    let spot = |(x, y)| CellRect { x, y, width: w, height: h };
    spots.find(|place| !taken.iter().any(|rect| rect.overlaps(&spot(*place)))).map(spot)
}

/// The first cell with each name.
fn by_name(cells: &[CellPlace]) -> HashMap<String, &CellPlace> {
    let mut names = HashMap::new();
    for cell in cells {
        names.entry(cell.name.to_lowercase()).or_insert(cell);
    }
    names
}

/// How much smaller the cells of the low sheet are, for most of those that both have: 1 or 0.5.
pub fn twin_scale(high: &[CellPlace], low: &[CellPlace]) -> f64 {
    let low = by_name(low);
    // In halves, in the order they were found
    let mut counts: Vec<(i64, usize)> = Vec::new();
    for cell in high.iter().filter(|cell| cell.rect.width > 0) {
        let Some(twin) = low.get(&cell.name.to_lowercase()) else { continue };
        let halves = (f64::from(twin.rect.width) / f64::from(cell.rect.width) * 2.0).round_ties_even() as i64;
        match counts.iter_mut().find(|(other, _)| *other == halves) {
            Some((_, count)) => *count += 1,
            None => counts.push((halves, 1)),
        }
    }
    let most = counts.iter().rev().max_by_key(|(_, count)| *count);
    most.map_or(1.0, |(halves, _)| *halves as f64 / 2.0)
}

/// The size for a cell that the low sheet doesn't have yet: that of most cells with the same start of their name, or else of
/// the whole sheet.
pub fn twin_scale_for(high: &[CellPlace], low: &[CellPlace], name: &str) -> f64 {
    let low = by_name(low);
    let family = family(name);
    let (mut alike, mut all) = ([0; 2], [0; 2]);
    for cell in high.iter().filter(|cell| cell.rect.width >= 4 && !same(&cell.name, name)) {
        let Some(twin) = low.get(&cell.name.to_lowercase()) else { continue };
        let (width, low) = (i64::from(cell.rect.width), i64::from(twin.rect.width));
        let is_half = usize::from(low != width && low * 2 <= width + 2);
        all[is_half] += 1;
        if self::family(&cell.name) == family {
            alike[is_half] += 1;
        }
    }
    let [full, half] = if alike == [0; 2] { all } else { alike };
    if half > full {
        0.5
    } else {
        1.0
    }
}

/// `MENU_ItemIcon_00123.png` is one of `MENU_ItemIcon_`.
fn family(name: &str) -> &str {
    let stem = name.rfind('.').filter(|dot| *dot > 0).map_or(name, |dot| &name[..dot]);
    split_number(stem).map_or(stem, |(prefix, ..)| prefix)
}

/// Cells outside of the sheet or without a size, two with one name, and those that lie partly over each other. The same place
/// or one inside another is normal. `atlas` is the size that the layout says the sheet has.
pub fn check(cells: &[CellPlace], atlas: (i32, i32), width: i32, height: i32) -> Vec<Issue> {
    let mut issues = Vec::new();
    if width > 0 && atlas.0 > 0 && atlas != (width, height) {
        let message = format!("{}x{} / {width}x{height}", atlas.0, atlas.1);
        issues.push(Issue { kind: "AtlasSize", message, cells: Vec::new() });
    }
    let sheet = CellRect { x: 0, y: 0, width, height };
    let is_empty = |rect: &CellRect| rect.width <= 0 || rect.height <= 0;
    for (index, CellPlace { name, rect }) in cells.iter().enumerate() {
        let cells = vec![index];
        if is_empty(rect) {
            issues.push(Issue { kind: "Empty", message: name.clone(), cells });
        } else if width > 0 && !sheet.holds(rect) {
            let message = format!("{name} ({},{} {}x{})", rect.x, rect.y, rect.width, rect.height);
            issues.push(Issue { kind: "OutOfBounds", message, cells });
        }
    }

    let mut names: Vec<(String, Vec<usize>)> = Vec::new();
    let mut places = HashMap::new();
    for (index, cell) in cells.iter().enumerate() {
        let place = *places.entry(cell.name.to_lowercase()).or_insert_with(|| {
            names.push((cell.name.clone(), Vec::new()));
            names.len() - 1
        });
        names[place].1.push(index);
    }
    for (name, cells) in names.into_iter().filter(|(_, cells)| cells.len() > 1) {
        issues.push(Issue { kind: "DuplicateName", message: format!("{name} x{}", cells.len()), cells });
    }

    let solid: Vec<_> = cells.iter().enumerate().filter(|(_, cell)| !is_empty(&cell.rect)).collect();
    for (place, (index, cell)) in solid.iter().enumerate() {
        for (other, next) in &solid[place + 1..] {
            let (a, b) = (&cell.rect, &next.rect);
            if a.overlaps(b) && !a.holds(b) && !b.holds(a) {
                let message = format!("{} / {}", cell.name, next.name);
                issues.push(Issue { kind: "Overlap", message, cells: vec![*index, *other] });
            }
        }
    }
    issues
}
