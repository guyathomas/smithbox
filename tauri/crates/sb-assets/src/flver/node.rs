use crate::util::{fill_position, get_text, write_text};
use sb_io::{Reader, Result, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// A row-major matrix for row vectors, as `System.Numerics.Matrix4x4`: the translation is the last row.
pub type Matrix4x4 = [[f32; 4]; 4];

/// A joint, a mesh's place in the hierarchy, or an owner of dummy points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    /// Index of this node's parent, or -1 for none; the other indices likewise.
    pub parent_index: i16,
    pub first_child_index: i16,
    pub next_sibling_index: i16,
    pub previous_sibling_index: i16,
    pub translation: Vector3,
    /// Euler angles in radians, applied in XZY order.
    pub rotation: Vector3,
    pub scale: Vector3,
    /// Minimum extent of the vertices weighted to this node.
    pub bounding_box_min: Vector3,
    pub bounding_box_max: Vector3,
    /// A combination of the constants below.
    pub flags: i32,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            name: String::new(),
            parent_index: -1,
            first_child_index: -1,
            next_sibling_index: -1,
            previous_sibling_index: -1,
            translation: Vector3::default(),
            rotation: Vector3::default(),
            scale: Vector3::new(1.0, 1.0, 1.0),
            bounding_box_min: Vector3::default(),
            bounding_box_max: Vector3::default(),
            flags: 0,
        }
    }
}

impl Node {
    pub const DISABLED: i32 = 1;
    pub const DUMMY_OWNER: i32 = 1 << 1;
    pub const MESH: i32 = 1 << 2;
    pub const BONE: i32 = 1 << 3;

    /// The transform from this node's space to its parent's.
    pub fn compute_local_transform(&self) -> Matrix4x4 {
        let Vector3 { x: sx, y: sy, z: sz } = self.scale;
        let scale = [[sx, 0.0, 0.0, 0.0], [0.0, sy, 0.0, 0.0], [0.0, 0.0, sz, 0.0], [0.0, 0.0, 0.0, 1.0]];
        let (s, c) = self.rotation.x.sin_cos();
        let rotation_x = [[1.0, 0.0, 0.0, 0.0], [0.0, c, s, 0.0], [0.0, -s, c, 0.0], [0.0, 0.0, 0.0, 1.0]];
        let (s, c) = self.rotation.z.sin_cos();
        let rotation_z = [[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        let (s, c) = self.rotation.y.sin_cos();
        let rotation_y = [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]];
        let Vector3 { x: tx, y: ty, z: tz } = self.translation;
        let translation = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [tx, ty, tz, 1.0]];
        [rotation_x, rotation_z, rotation_y, translation].iter().fold(scale, |result, m| multiply(&result, m))
    }

    pub(crate) fn read(br: &mut Reader, unicode: bool) -> Result<Self> {
        let translation = br.read_vector3()?;
        let name_offset = br.read_i32()?;
        let rotation = br.read_vector3()?;
        let parent_index = br.read_i16()?;
        let first_child_index = br.read_i16()?;
        let scale = br.read_vector3()?;
        let next_sibling_index = br.read_i16()?;
        let previous_sibling_index = br.read_i16()?;
        let bounding_box_min = br.read_vector3()?;
        let flags = br.read_i32()?;
        let bounding_box_max = br.read_vector3()?;
        br.assert_pattern(0x34, 0)?;
        Ok(Self {
            name: get_text(br, unicode, name_offset)?,
            parent_index,
            first_child_index,
            next_sibling_index,
            previous_sibling_index,
            translation,
            rotation,
            scale,
            bounding_box_min,
            bounding_box_max,
            flags,
        })
    }

    pub(crate) fn write(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.write_vector3(self.translation);
        bw.reserve_i32(format!("BoneNameOffset{index}"))?;
        bw.write_vector3(self.rotation);
        bw.write_i16(self.parent_index);
        bw.write_i16(self.first_child_index);
        bw.write_vector3(self.scale);
        bw.write_i16(self.next_sibling_index);
        bw.write_i16(self.previous_sibling_index);
        bw.write_vector3(self.bounding_box_min);
        bw.write_i32(self.flags);
        bw.write_vector3(self.bounding_box_max);
        bw.write_pattern(0x34, 0);
        Ok(())
    }

    pub(crate) fn write_strings(&self, bw: &mut Writer, unicode: bool, index: usize) -> Result<()> {
        fill_position(bw, format!("BoneNameOffset{index}"))?;
        write_text(bw, unicode, &self.name);
        Ok(())
    }
}

fn multiply(a: &Matrix4x4, b: &Matrix4x4) -> Matrix4x4 {
    a.map(|row| {
        let mut result = [0.0; 4];
        for (value, other) in row.iter().zip(b) {
            for (sum, factor) in result.iter_mut().zip(other) {
                *sum += value * factor;
            }
        }
        result
    })
}

/// The transform from a node's space to the model's. None when a node in the chain doesn't exist or the parents form
/// a loop.
pub fn compute_bone_world_matrix(nodes: &[Node], index: usize) -> Option<Matrix4x4> {
    let mut node = nodes.get(index)?;
    let mut matrix = node.compute_local_transform();
    for _ in 0..nodes.len() {
        if node.parent_index == -1 {
            return Some(matrix);
        }
        node = nodes.get(usize::try_from(node.parent_index).ok()?)?;
        matrix = multiply(&matrix, &node.compute_local_transform());
    }
    None
}
