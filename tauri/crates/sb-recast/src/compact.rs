use crate::{filled, Heightfield, DIR_OFFSET_X, DIR_OFFSET_Z, MAX_HEIGHT, NULL_AREA};
use sb_io::{Error, Result, Vector3};

/// The connection of a span that has no neighbour in a direction.
pub const NOT_CONNECTED: i32 = 0x3F;

/// The highest index of a connected span in its column.
const MAX_LAYERS: i32 = NOT_CONNECTED - 1;

/// The open space above a walkable span: from `y`, `h` high.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompactSpan {
    pub y: i32,
    pub reg: i32,
    /// For each direction, the index of the neighbour in its column, in 6 bits.
    pub con: i32,
    pub h: i32,
}

impl CompactSpan {
    pub fn con(&self, dir: usize) -> i32 {
        (self.con >> (dir * 6)) & 0x3F
    }

    fn set_con(&mut self, dir: usize, neighbour: i32) {
        let shift = dir * 6;
        self.con = (self.con & !(0x3F << shift)) | ((neighbour & 0x3F) << shift);
    }
}

/// The open space that can be walked in, with its connections.
#[derive(Debug, Clone)]
pub struct CompactHeightfield {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) walkable_height: i32,
    pub(crate) walkable_climb: i32,
    pub(crate) border_size: i32,
    pub(crate) max_distance: i32,
    pub(crate) max_regions: i32,
    pub(crate) bmin: Vector3,
    pub(crate) bmax: Vector3,
    pub(crate) cs: f32,
    pub(crate) ch: f32,
    /// See `cells`. Not a struct, whose zeros would have to be written.
    pub(crate) cells: Vec<[i32; 2]>,
    pub(crate) spans: Vec<CompactSpan>,
    pub(crate) dist: Vec<i32>,
    pub(crate) areas: Vec<i32>,
}

/// A span with its column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place {
    pub x: i32,
    pub z: i32,
    pub index: usize,
}

impl CompactHeightfield {
    pub fn new(walkable_height: i32, walkable_climb: i32, heightfield: &Heightfield) -> Result<Self> {
        let (width, height) = (heightfield.width, heightfield.height);
        let walkable = || heightfield.nodes.iter().map(|node| node.span).filter(|span| span.area != NULL_AREA);
        // Spans that were merged into others are among the nodes, so this can be more than there are
        let capacity = walkable().count();
        let mut bmax = heightfield.bmax;
        bmax.y += walkable_height as f32 * heightfield.ch;

        let mut cells = filled([0; 2], heightfield.first.len())?;
        let (mut spans, mut areas) = (Vec::new(), Vec::new());
        spans.try_reserve_exact(capacity).map_err(|_| crate::out_of_memory())?;
        areas.try_reserve_exact(capacity).map_err(|_| crate::out_of_memory())?;
        for ([index, count], column) in cells.iter_mut().zip(heightfield.columns()) {
            let mut column = column.peekable();
            if column.peek().is_none() {
                continue;
            }
            *index = index_i32(spans.len())?;
            while let Some(span) = column.next() {
                if span.area == NULL_AREA {
                    continue;
                }
                let top = column.peek().map_or(MAX_HEIGHT, |above| above.smin);
                spans.push(CompactSpan {
                    y: span.smax.clamp(0, MAX_HEIGHT),
                    h: (top - span.smax).clamp(0, MAX_HEIGHT),
                    ..CompactSpan::default()
                });
                areas.push(span.area);
                *count += 1;
            }
        }
        index_i32(spans.len())?;

        let mut compact = Self {
            width,
            height,
            walkable_height,
            walkable_climb,
            border_size: heightfield.border_size,
            max_distance: 0,
            max_regions: 0,
            bmin: heightfield.bmin,
            bmax,
            cs: heightfield.cs,
            ch: heightfield.ch,
            cells,
            spans,
            dist: Vec::new(),
            areas,
        };
        compact.connect()?;
        Ok(compact)
    }

    /// For each column, the index of its first span and how many it has.
    pub fn cells(&self) -> &[[i32; 2]] {
        &self.cells
    }

    pub fn spans(&self) -> &[CompactSpan] {
        &self.spans
    }

    /// The area of each span.
    pub fn areas(&self) -> &[i32] {
        &self.areas
    }

    /// How far each span is from the edge of its area. Empty until `build_distance_field`.
    pub fn dist(&self) -> &[i32] {
        &self.dist
    }

    pub fn max_distance(&self) -> i32 {
        self.max_distance
    }

    /// The highest region of a span. 0 until `build_regions`.
    pub fn max_regions(&self) -> i32 {
        self.max_regions
    }

    /// Connects every span with the one in each neighbouring column that can be walked to.
    fn connect(&mut self) -> Result<()> {
        let mut too_many_layers = 0;
        for z in 0..self.height {
            for x in 0..self.width {
                for index in self.cell(x, z) {
                    for dir in 0..4 {
                        self.spans[index].set_con(dir, NOT_CONNECTED);
                        let (nx, nz) = (x + DIR_OFFSET_X[dir], z + DIR_OFFSET_Z[dir]);
                        if nx < 0 || nz < 0 || nx >= self.width || nz >= self.height {
                            continue;
                        }
                        let span = self.spans[index];
                        for (layer, neighbour) in self.cell(nx, nz).enumerate() {
                            let neighbour = self.spans[neighbour];
                            let floor = span.y.max(neighbour.y);
                            let ceiling = (span.y + span.h).min(neighbour.y + neighbour.h);
                            if ceiling - floor >= self.walkable_height
                                && (neighbour.y - span.y).abs() as f32 <= self.walkable_climb as f32
                            {
                                let layer = layer as i32;
                                if layer <= MAX_LAYERS {
                                    self.spans[index].set_con(dir, layer);
                                    break;
                                }
                                too_many_layers = too_many_layers.max(layer);
                            }
                        }
                    }
                }
            }
        }
        if too_many_layers > MAX_LAYERS {
            return Err(Error::invalid_data(format!(
                "The heightfield has too many layers: {too_many_layers} (at most {MAX_LAYERS})."
            )));
        }
        Ok(())
    }

    /// The spans of a column. It must be inside the heightfield.
    pub(crate) fn cell(&self, x: i32, z: i32) -> std::ops::Range<usize> {
        let [index, count] = self.cells[(x + z * self.width) as usize];
        index as usize..(index + count) as usize
    }

    /// The span that this one is connected to in a direction.
    pub(crate) fn neighbour(&self, from: Place, dir: usize) -> Option<Place> {
        let con = self.spans[from.index].con(dir);
        if con == NOT_CONNECTED {
            return None;
        }
        let (x, z) = (from.x + DIR_OFFSET_X[dir], from.z + DIR_OFFSET_Z[dir]);
        let [index, _] = self.cells[(x + z * self.width) as usize];
        Some(Place { x, z, index: (index + con) as usize })
    }

    /// Every span, column by column and row by row.
    pub(crate) fn places(&self) -> impl DoubleEndedIterator<Item = Place> + '_ {
        (0..self.height).flat_map(move |z| {
            (0..self.width).flat_map(move |x| self.cell(x, z).map(move |index| Place { x, z, index }))
        })
    }
}

fn index_i32(index: usize) -> Result<i32> {
    i32::try_from(index).map_err(|_| crate::out_of_memory())
}
