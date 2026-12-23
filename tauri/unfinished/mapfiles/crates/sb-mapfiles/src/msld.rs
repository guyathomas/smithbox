use crate::util::{assert_zeros, count, len32, to_i32};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

const SECTION_VERSION: i32 = 1;
const AREA_SIZE: i64 = 0x40;
const EDGE_SIZE: i64 = 0x30;

/// The limits of an AC6 map's mission areas, in the space of the map. Each area is outlined by vertical walls and was
/// built from a collision part of the map's MSB, usually one named h98xxxx. Maps without limits have a file with no
/// areas. Extension: .msld
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Msld {
    /// Unknown; always 1.
    pub version: i32,
    /// Unknown; different for each map, and 0 in files with no areas. Not a CRC32 or FNV hash of the file or its map's
    /// name.
    pub hash: u32,
    pub areas: Vec<Area>,
}

/// An area of the mission, outlined by its edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    /// The entity ID of the collision part the area was built from. 0 for some areas that have no edges.
    pub entity_id: u32,
    /// The number in the name of the collision part the area was built from, such as 980010 for h980010.
    pub collision_number: i32,
    /// Unknown; always -1.
    pub unk0c: i32,
    /// The lowest corner of the box around the edges. Areas with no edges have a flat box.
    pub bounds_min: Vector3,
    /// The highest corner of the box around the edges, including their height.
    pub bounds_max: Vector3,
    /// The position of the collision part the area was built from. The edges already include it.
    pub collision_position: Vector3,
    /// Not stored in order around the area.
    pub edges: Vec<Edge>,
}

/// A vertical wall along the boundary of an area, rising from the line between its ends.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// One end of the bottom of the wall.
    pub start: Vector3,
    /// The other end of the bottom of the wall. Always at the same height as the start in the games' files.
    pub end: Vector3,
    /// The height of the wall above its ends.
    pub height: f32,
    /// Unknown; (0, 1, 0), except for collisions rotated about Y, where Y is the cosine of the rotation.
    pub unk_vector: Vector3,
}

impl Default for Msld {
    fn default() -> Self {
        Self { version: 1, hash: 0, areas: Vec::new() }
    }
}

impl Default for Area {
    fn default() -> Self {
        Self {
            entity_id: 0,
            collision_number: 0,
            unk0c: -1,
            bounds_min: Vector3::default(),
            bounds_max: Vector3::default(),
            collision_position: Vector3::default(),
            edges: Vec::new(),
        }
    }
}

impl Default for Edge {
    /// A 10 m wall along X with a height of 10 m.
    fn default() -> Self {
        Self {
            start: Vector3::new(-5.0, 0.0, 0.0),
            end: Vector3::new(5.0, 0.0, 0.0),
            height: 10.0,
            unk_vector: Vector3::new(0.0, 1.0, 0.0),
        }
    }
}

/// Like .NET's, unlike Rust's: NaN if either is, and -0 is lower than 0.
fn min(a: f32, b: f32) -> f32 {
    if a.is_nan() || !b.is_nan() && a.total_cmp(&b).is_le() {
        a
    } else {
        b
    }
}

fn max(a: f32, b: f32) -> f32 {
    -min(-a, -b)
}

/// Returns the count of the section.
fn read_section_header(br: &mut Reader, r#type: i32) -> Result<i32> {
    br.assert_i32(&[r#type])?;
    br.assert_i32(&[SECTION_VERSION])?;
    br.read_i32()?; // Size
    br.read_i32()
}

fn write_section_header(bw: &mut Writer, r#type: i32, size: i64, count: i32) -> Result<()> {
    bw.write_i32s(&[r#type, SECTION_VERSION, to_i32(size)?, count]);
    Ok(())
}

impl SoulsFile for Msld {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0x10 && br.get_ascii_len(0, 4)? == "MSLD")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["MSLD"])?;
        let version = br.read_i32()?;
        br.read_i32()?; // File size
        br.assert_i32(&[3])?; // Section count

        read_section_header(br, 0)?;
        let hash = br.read_u32()?;
        assert_zeros(br, 3)?;

        let area_count = count(read_section_header(br, 1)?)?;
        let areas = (0..area_count).map(|_| Area::read(br)).collect::<Result<Vec<_>>>()?;

        // The edges of all areas are in one list, in the order of their areas
        let edge_count = i64::from(read_section_header(br, 2)?);
        let mut total = 0;
        let areas = areas
            .into_iter()
            .map(|(mut area, edge_count)| {
                total += edge_count as i64;
                area.edges = (0..edge_count).map(|_| Edge::read(br)).collect::<Result<_>>()?;
                Ok(area)
            })
            .collect::<Result<_>>()?;
        if total != edge_count {
            return Err(Error::invalid_data(format!(
                "The areas have {total} edges, but the edge section has {edge_count}."
            )));
        }
        Ok(Self { version, hash, areas })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let area_count = len32(&self.areas)?;
        let areas_size = i64::from(area_count) * AREA_SIZE;
        let edge_count = self.areas.iter().map(|area| area.edges.len() as i64).sum::<i64>();
        let edges_size = edge_count * EDGE_SIZE;

        bw.big_endian = false;
        bw.write_ascii("MSLD", false);
        bw.write_i32s(&[self.version, to_i32(0x10 + 0x20 + 0x10 + areas_size + 0x10 + edges_size)?, 3]);

        write_section_header(bw, 0, 0x10, 1)?;
        bw.write_u32(self.hash);
        bw.write_i32s(&[0, 0, 0]);

        write_section_header(bw, 1, areas_size, area_count)?;
        for area in &self.areas {
            bw.write_u32(area.entity_id);
            bw.write_i32s(&[len32(&area.edges)?, area.collision_number, area.unk0c]);
            bw.write_vector3(area.bounds_min);
            bw.write_f32(0.0);
            bw.write_vector3(area.bounds_max);
            bw.write_f32(0.0);
            bw.write_vector3(area.collision_position);
            bw.write_f32(1.0);
        }

        write_section_header(bw, 2, edges_size, to_i32(edge_count)?)?;
        for edge in self.areas.iter().flat_map(|area| &area.edges) {
            bw.write_vector3(edge.start);
            bw.write_f32(0.0);
            bw.write_vector3(edge.end);
            bw.write_f32(0.0);
            bw.write_f32(edge.height);
            bw.write_vector3(edge.unk_vector);
        }
        Ok(())
    }
}

impl Area {
    /// Returns the area without its edges, and how many it has.
    fn read(br: &mut Reader) -> Result<(Self, usize)> {
        let entity_id = br.read_u32()?;
        let edge_count = count(br.read_i32()?)?;
        let collision_number = br.read_i32()?;
        let unk0c = br.read_i32()?;
        let bounds_min = br.read_vector3()?;
        br.assert_f32(&[0.0])?;
        let bounds_max = br.read_vector3()?;
        br.assert_f32(&[0.0])?;
        let collision_position = br.read_vector3()?;
        br.assert_f32(&[1.0])?;
        let edges = Vec::new();
        Ok((Self { entity_id, collision_number, unk0c, bounds_min, bounds_max, collision_position, edges }, edge_count))
    }

    /// Grows the bounds to hold any edge that is outside them by more than the tolerance. The games' bounds are often
    /// wider than the edges, so they are never shrunk, and a tolerance (0.01 in the Map Editor) keeps edges that are
    /// outside them by a rounding error from changing them.
    pub fn expand_bounds_to_edges(&mut self, tolerance: f32) {
        let lower = |bound: &mut f32, a: f32, b: f32| {
            if min(a, b) < *bound - tolerance {
                *bound = min(a, b);
            }
        };
        let higher = |bound: &mut f32, a: f32, b: f32, height: f32| {
            let value = max(a, b) + height;
            if value > *bound + tolerance {
                *bound = value;
            }
        };
        for Edge { start, end, height, .. } in &self.edges {
            lower(&mut self.bounds_min.x, start.x, end.x);
            lower(&mut self.bounds_min.y, start.y, end.y);
            lower(&mut self.bounds_min.z, start.z, end.z);
            higher(&mut self.bounds_max.x, start.x, end.x, 0.0);
            higher(&mut self.bounds_max.y, start.y, end.y, *height);
            higher(&mut self.bounds_max.z, start.z, end.z, 0.0);
        }
    }
}

impl Edge {
    fn read(br: &mut Reader) -> Result<Self> {
        let start = br.read_vector3()?;
        br.assert_f32(&[0.0])?;
        let end = br.read_vector3()?;
        br.assert_f32(&[0.0])?;
        Ok(Self { start, end, height: br.read_f32()?, unk_vector: br.read_vector3()? })
    }
}
