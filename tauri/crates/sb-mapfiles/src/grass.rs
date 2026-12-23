use crate::util::{count, len32};
use sb_io::{Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

const HEADER_SIZE: i32 = 0x28;
const VOLUME_SIZE: i32 = 0x14;
const VERTEX_SIZE: i32 = 0x24;
const FACE_SIZE: i32 = 0x18;
const BOUNDING_BOX_SIZE: i32 = 0x18;

/// The mesh grass grows on, attached to a model. Extension: .grass
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Grass {
    /// A recursive subdivision of space for efficient culling or collision testing.
    pub bounding_volume_hierarchy: Vec<Volume>,
    pub vertices: Vec<Vertex>,
    pub faces: Vec<Face>,
}

/// A volume of space in the bounding volume hierarchy.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub start_child_index: i32,
    /// Exclusive.
    pub end_child_index: i32,
    pub start_face_index: i32,
    /// Exclusive.
    pub end_face_index: i32,
    pub unk10: i32,
    pub bounding_box: BoundingBox,
}

/// A point of the mesh, with a weight for each grass type.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    /// Relative to the model.
    pub position: Vector3,
    /// Densities of the six possible grass types; usually 0 to 1, but higher is supported.
    pub grass_densities: [f32; 6],
}

/// A triangular patch of grass.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub vertex_index_a: i32,
    pub vertex_index_b: i32,
    pub vertex_index_c: i32,
    pub normal: Vector3,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub min: Vector3,
    pub max: Vector3,
}

impl SoulsFile for Grass {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= HEADER_SIZE.into()
            && br.get_i32(0)? == 1
            && br.get_i32(4)? == HEADER_SIZE
            && br.get_i32(8)? == VOLUME_SIZE
            && br.get_i32(0x10)? == VERTEX_SIZE
            && br.get_i32(0x18)? == FACE_SIZE
            && br.get_i32(0x20)? == BOUNDING_BOX_SIZE)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_i32(&[1])?; // Version?
        br.assert_i32(&[HEADER_SIZE])?;
        br.assert_i32(&[VOLUME_SIZE])?;
        let volume_count = br.read_i32()?;
        br.assert_i32(&[VERTEX_SIZE])?;
        let vertex_count = br.read_i32()?;
        br.assert_i32(&[FACE_SIZE])?;
        let face_count = br.read_i32()?;
        br.assert_i32(&[BOUNDING_BOX_SIZE])?;
        br.assert_i32(&[volume_count])?; // Bounding box count

        let mut bounding_volume_hierarchy = (0..count(volume_count)?)
            .map(|_| {
                Ok(Volume {
                    start_child_index: br.read_i32()?,
                    end_child_index: br.read_i32()?,
                    start_face_index: br.read_i32()?,
                    end_face_index: br.read_i32()?,
                    unk10: br.read_i32()?,
                    bounding_box: BoundingBox::default(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let vertices = (0..count(vertex_count)?)
            .map(|_| {
                let position = br.read_vector3()?;
                let mut grass_densities = [0.0; 6];
                for density in &mut grass_densities {
                    *density = br.read_f32()?;
                }
                Ok(Vertex { position, grass_densities })
            })
            .collect::<Result<_>>()?;
        let faces = (0..count(face_count)?)
            .map(|_| {
                Ok(Face {
                    normal: br.read_vector3()?,
                    vertex_index_a: br.read_i32()?,
                    vertex_index_b: br.read_i32()?,
                    vertex_index_c: br.read_i32()?,
                })
            })
            .collect::<Result<_>>()?;
        for volume in &mut bounding_volume_hierarchy {
            volume.bounding_box = BoundingBox { min: br.read_vector3()?, max: br.read_vector3()? };
        }
        Ok(Self { bounding_volume_hierarchy, vertices, faces })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let volume_count = len32(&self.bounding_volume_hierarchy)?;
        bw.big_endian = false;
        bw.write_i32s(&[1, HEADER_SIZE]);
        bw.write_i32s(&[VOLUME_SIZE, volume_count]);
        bw.write_i32s(&[VERTEX_SIZE, len32(&self.vertices)?]);
        bw.write_i32s(&[FACE_SIZE, len32(&self.faces)?]);
        bw.write_i32s(&[BOUNDING_BOX_SIZE, volume_count]);

        for volume in &self.bounding_volume_hierarchy {
            bw.write_i32s(&[volume.start_child_index, volume.end_child_index]);
            bw.write_i32s(&[volume.start_face_index, volume.end_face_index]);
            bw.write_i32(volume.unk10);
        }
        for vertex in &self.vertices {
            bw.write_vector3(vertex.position);
            bw.write_f32s(&vertex.grass_densities);
        }
        for face in &self.faces {
            bw.write_vector3(face.normal);
            bw.write_i32s(&[face.vertex_index_a, face.vertex_index_b, face.vertex_index_c]);
        }
        for volume in &self.bounding_volume_hierarchy {
            bw.write_vector3(volume.bounding_box.min);
            bw.write_vector3(volume.bounding_box.max);
        }
        Ok(())
    }
}
