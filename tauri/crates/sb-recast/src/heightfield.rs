use crate::{filled, push, MAX_ARRAY, NULL_AREA};
use sb_io::{Error, Result, Vector3};

/// The end of a column's list of spans, so an empty heightfield is all zeros. `nodes` has an unused span there.
pub(crate) const NONE: u32 = 0;

/// A solid part of a column, from `smin` up to `smax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub smin: i32,
    pub smax: i32,
    pub area: i32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Node {
    pub span: Span,
    pub next: u32,
}

/// What is solid, as a grid of columns of spans from the lowest to the highest.
#[derive(Debug, Clone)]
pub struct Heightfield {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) bmin: Vector3,
    pub(crate) bmax: Vector3,
    pub(crate) cs: f32,
    pub(crate) ch: f32,
    pub(crate) border_size: i32,
    pub(crate) first: Vec<u32>,
    pub(crate) nodes: Vec<Node>,
    free: u32,
}

impl Heightfield {
    pub fn new(
        (width, height): (i32, i32),
        bmin: Vector3,
        bmax: Vector3,
        cs: f32,
        ch: f32,
        border_size: i32,
    ) -> Result<Self> {
        // As in C#, two negative sides make a heightfield too, which nothing is in
        let columns = width.checked_mul(height).and_then(|columns| usize::try_from(columns).ok());
        let Some(columns) = columns.filter(|&columns| columns <= MAX_ARRAY) else {
            return Err(Error::invalid_data(format!("A heightfield of {width} by {height} cells isn't possible.")));
        };
        let unused = Node { span: Span { smin: 0, smax: 0, area: NULL_AREA }, next: NONE };
        Ok(Self {
            width,
            height,
            bmin,
            bmax,
            cs,
            ch,
            border_size,
            first: filled(NONE, columns)?,
            nodes: vec![unused],
            free: NONE,
        })
    }

    /// `RcRecast.CalcGridSize`: the cells that cover these bounds.
    pub fn grid_size(bmin: Vector3, bmax: Vector3, cs: f32) -> (i32, i32) {
        (((bmax.x - bmin.x) / cs + 0.5) as i32, ((bmax.z - bmin.z) / cs + 0.5) as i32)
    }

    /// The spans of every column, row by row.
    pub fn columns(&self) -> impl Iterator<Item = Column<'_>> {
        self.first.iter().map(|&next| Column { nodes: &self.nodes, next })
    }

    /// Adds a span and merges it with those it touches. The column must be inside the heightfield.
    pub(crate) fn add_span(&mut self, x: i32, z: i32, mut span: Span, flag_merge_threshold: i32) -> Result<()> {
        let column = (x + z * self.width) as usize;
        let mut previous = NONE;
        let mut at = self.first[column];
        while at != NONE {
            let Node { span: other, next } = self.nodes[at as usize];
            if other.smin > span.smax {
                break;
            }
            if other.smax < span.smin {
                previous = at;
                at = next;
                continue;
            }
            span.smin = span.smin.min(other.smin);
            span.smax = span.smax.max(other.smax);
            if ((span.smax - other.smax) as f32).abs() <= flag_merge_threshold as f32 {
                span.area = span.area.max(other.area);
            }
            self.nodes[at as usize].next = self.free;
            self.free = at;
            self.link(column, previous, next);
            at = next;
        }

        let node = Node { span, next: at };
        let added = if self.free != NONE {
            let added = self.free;
            self.free = self.nodes[added as usize].next;
            self.nodes[added as usize] = node;
            added
        } else {
            let added = u32::try_from(self.nodes.len()).map_err(|_| crate::out_of_memory())?;
            push(&mut self.nodes, node)?;
            added
        };
        self.link(column, previous, added);
        Ok(())
    }

    fn link(&mut self, column: usize, previous: u32, next: u32) {
        match previous {
            NONE => self.first[column] = next,
            previous => self.nodes[previous as usize].next = next,
        }
    }
}

/// The spans of a column from some span up.
#[derive(Clone)]
pub struct Column<'a> {
    nodes: &'a [Node],
    next: u32,
}

impl Iterator for Column<'_> {
    type Item = Span;

    fn next(&mut self) -> Option<Span> {
        if self.next == NONE {
            return None;
        }
        let node = self.nodes[self.next as usize];
        self.next = node.next;
        Some(node.span)
    }
}
