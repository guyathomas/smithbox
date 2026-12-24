/// The material of a marker, or of a grid, as shaders read it with `DebugMaterial.wgsl`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebugMaterial {
    /// RGBA
    pub color: [u8; 4],
    /// How many cells the grid has on each side of its middle
    pub grid_cells: f32,
    /// How far from the camera the grid is gone, or 0 if it doesn't fade
    pub fade_distance: f32,
    /// Whether the lines through the origin of the grid have the colours of the axes
    pub axis_lines: bool,
    /// Every how many cells a line stands out. 0 or 1 for none.
    pub major_interval: u16,
    /// Where the middle of the plane is, in cells from the origin of the grid. Whole numbers, for a grid that follows the
    /// camera while its lines stay where they are.
    pub offset: [f32; 2],
    /// 1 for lines of the usual width
    pub line_width: f32,
}

impl DebugMaterial {
    pub const SIZE: u64 = 32;

    /// For what isn't a grid
    pub fn new(color: [u8; 4]) -> Self {
        Self {
            color,
            grid_cells: 0.0,
            fade_distance: 0.0,
            axis_lines: false,
            major_interval: 0,
            offset: [0.0; 2],
            line_width: 0.0,
        }
    }

    pub fn to_bytes(&self) -> [u8; Self::SIZE as usize] {
        let flags = u32::from(self.axis_lines) | u32::from(self.major_interval) << 16;
        let mut bytes = [0; Self::SIZE as usize];
        let words = [
            self.color,
            self.grid_cells.to_le_bytes(),
            self.fade_distance.to_le_bytes(),
            flags.to_le_bytes(),
            self.offset[0].to_le_bytes(),
            self.offset[1].to_le_bytes(),
            self.line_width.to_le_bytes(),
        ];
        bytes.as_chunks_mut().0.iter_mut().zip(words).for_each(|(to, word)| *to = word);
        bytes
    }
}
