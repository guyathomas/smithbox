//! The settings a navmesh is generated with. The tool shows and changes them, so they are here rather than with the
//! generation.

use sb_io::Vector3;

/// The general shape of generated faces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NavFaceShape {
    /// Recast's faces cut along a world grid of [`NavGenParameters::face_size`]: even, square tiles.
    #[default]
    Tiles,
    /// Recast's own triangulation, with edges longer than [`NavGenParameters::triangle_edge`] halved and slivers flipped.
    /// Shaped by the walkable area, as the game's navmeshes are.
    Triangles,
}

impl NavFaceShape {
    /// The [`contour_error`](NavGenParameters::contour_error) a shape starts with: a fine mesh close to the collision for
    /// tiles, and for triangles a coarser one, so that they keep the size of the game's.
    pub const fn default_contour_error(self) -> f32 {
        match self {
            Self::Tiles => 0.15,
            Self::Triangles => 0.4,
        }
    }
}

/// In metres and degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct NavGenParameters {
    /// The horizontal size of a voxel.
    pub cell_size: f32,
    /// The vertical size of a voxel.
    pub cell_height: f32,
    /// The steepest slope a character walks up.
    pub max_slope: f32,
    /// The headroom a character needs.
    pub agent_height: f32,
    /// How far the navmesh is kept from walls and ledges.
    pub agent_radius: f32,
    /// The highest step a character climbs.
    pub max_climb: f32,
    /// Islands smaller than this many square metres are dropped.
    pub min_region_area: f32,
    /// Regions smaller than this many square metres are merged into their neighbours.
    pub merge_region_area: f32,
    /// The longest a boundary edge may be; 0 for no limit.
    pub max_edge_length: f32,
    /// How far a simplified boundary may stray from the voxels' outline.
    pub max_edge_error: f32,
    /// The most corners a face may have, 3 to 6.
    pub max_vertices_per_face: i32,
    /// Moves each vertex onto the collision surface below or just above it, as the game's sit.
    pub snap_to_collision: bool,
    /// The size of the world grid every face is split along, for faces of an even size (links and face data are set per
    /// face); 0 keeps Recast's faces, which can be large.
    pub face_size: f32,
    pub shape: NavFaceShape,
    /// For triangles: the longest an edge may be across; longer ones are halved, in both their faces, until none is. 0
    /// keeps Recast's triangles, which can be long across open ground.
    pub triangle_edge: f32,
    /// How far a face may stand off the collision under it before it is split so that its new corners lie on the
    /// collision; 0 for none. Recast's faces only have corners on their outline, so a mound or dip inside one is lost.
    pub contour_error: f32,
    /// The shortest edge the contour split makes: below it a face is left as it is.
    pub contour_min_edge: f32,
    /// Cleans the finished mesh up: short edges collapsed and slivers flipped, as long as every face stays within
    /// `simplify_error` of the collision, none turns over or gets thinner, and the outline keeps its shape. The result
    /// is triangles.
    pub simplify: bool,
    /// How far a simplified face may stand off the collision.
    pub simplify_error: f32,
    /// Splits every face into triangles, after the grid.
    pub triangles_only: bool,
    /// How far the navmesh reaches out past a ledge of its collision; 0 for none. Only boundary vertices at a drop move,
    /// level, so that the ends of a jump or fall are close, as the game's AI needs.
    pub spill: f32,
    /// Adds jump and fall links between faces across gaps and down drops.
    pub links: bool,
    /// Lines the navmesh must reach, in its space: the edges joined to another map. Recast keeps the mesh the agent radius
    /// and up to the max edge error in from where the collision ends, too far for a stitch, so boundary vertices just
    /// inside a line, on an edge along it, are moved onto it.
    pub borders: Vec<(Vector3, Vector3)>,
    /// A link whose ends differ in height by no more than this, either way, is a jump, both ways; 0 for none.
    pub jump_height: f32,
    /// The deepest drop a fall link goes down, one way.
    pub fall_height: f32,
    /// How far out from a boundary edge a link's landing is looked for, across.
    pub link_reach: f32,
}

impl NavGenParameters {
    /// Defaults for the n set (normal characters): a fine mesh close to the collision.
    pub fn default_n() -> Self {
        Self {
            cell_size: 0.2,
            cell_height: 0.1,
            max_slope: 60.0,
            agent_height: 1.8,
            agent_radius: 0.1,
            max_climb: 0.8,
            min_region_area: 2.0,
            merge_region_area: 20.0,
            max_edge_length: 8.0,
            max_edge_error: 1.0,
            max_vertices_per_face: 6,
            snap_to_collision: true,
            face_size: 2.0,
            shape: NavFaceShape::Tiles,
            triangle_edge: 6.0,
            contour_error: NavFaceShape::Tiles.default_contour_error(),
            contour_min_edge: 0.5,
            simplify: false,
            simplify_error: 0.2,
            triangles_only: false,
            spill: 0.0,
            links: false,
            borders: Vec::new(),
            jump_height: 2.5,
            fall_height: 15.0,
            link_reach: 5.0,
        }
    }

    /// Defaults for the o set (large characters): a coarser mesh, whose links are falls only and reach further across.
    pub fn default_o() -> Self {
        Self {
            cell_size: 0.3,
            agent_height: 2.5,
            agent_radius: 0.3,
            max_climb: 1.2,
            min_region_area: 6.0,
            max_edge_length: 12.0,
            jump_height: 0.0,
            link_reach: 9.0,
            ..Self::default_n()
        }
    }

    /// How far above or below a face its collision is looked for.
    pub(crate) fn surface_range(&self) -> f32 {
        self.max_climb + 2.0 * self.cell_height
    }

    /// These settings with another face shape. The contour error moves to the new shape's default when it is at the old
    /// one's, so a value chosen by hand is kept.
    #[must_use]
    pub fn with_shape(mut self, shape: NavFaceShape) -> Self {
        if self.contour_error == self.shape.default_contour_error() {
            self.contour_error = shape.default_contour_error();
        }
        self.shape = shape;
        self
    }
}

impl Default for NavGenParameters {
    fn default() -> Self {
        Self::default_n()
    }
}
