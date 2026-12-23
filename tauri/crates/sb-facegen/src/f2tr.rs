use crate::util::{check_length, count};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// Links the vertices of a FLVER to those of FaceGen TRI files, so that FaceGen morphs can move the game's mesh.
/// Extension: .flver2tri
///
/// Entry n belongs to mesh n of the FLVER and has an index for each vertex of that mesh: the TRI vertex it takes its
/// position from, with Z negated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct F2tr {
    pub big_endian: bool,
    /// 1 in the facegen.fgbnd of DS1 to ER, 4 (with 64-bit offsets) in the face parts of BB, DS3 and ER.
    pub version: i16,
    /// One for each mesh of the FLVER, in the same order.
    pub entries: Vec<Entry>,
    /// Groups of points on the TRI. Not written in version 1.
    pub groups: Vec<Group>,
}

/// The TRI vertex of each vertex of one FLVER mesh.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The TRI file.
    pub name: String,
    pub indices: Vec<i16>,
    /// Three bytes and a zero for each vertex. The meaning isn't known, but meshes that sit off the TRI's surface have
    /// them (e.g. the extra 349-vertex mesh of ER's FG_A_0130). Not written in version 1.
    pub extra_data: Option<Vec<i32>>,
    /// Another value for each vertex, on the heads of BB and DS3. Not written in version 1.
    pub extra_data2: Option<Vec<i32>>,
}

/// A set of landmark points on the TRI. The heads of BB, DS3 and ER have five. Groups 0 and 1 mirror each other, and
/// are likely the eyes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// The TRI file.
    pub name: String,
    /// 0 to 4 in the groups seen so far.
    pub id: i16,
    pub points: Vec<Point>,
}

/// A copy of a TRI vertex. Z isn't negated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub position: Vector3,
    /// The TRI vertex.
    pub index: i32,
}

impl Default for F2tr {
    fn default() -> Self {
        Self { big_endian: false, version: 1, entries: Vec::new(), groups: Vec::new() }
    }
}

impl F2tr {
    fn is_wide(&self) -> bool {
        self.version >= 4
    }
}

/// How many bytes more may be read. The names and arrays of a sound file have their own data, so together they can't
/// have much more than the file, but damaged offsets can make thousands of entries read the same.
struct Budget(u64);

impl Budget {
    fn take(&mut self, size: usize) -> Result<()> {
        self.0 = self
            .0
            .checked_sub(size as u64)
            .ok_or_else(|| Error::invalid_data("The entries overlap too much. The file is likely damaged."))?;
        Ok(())
    }

    fn get_name(&mut self, br: &mut Reader, offset: i64) -> Result<String> {
        let name = br.get_utf16(offset)?;
        self.take(name.len())?;
        Ok(name)
    }
}

fn count16<T>(list: &[T], what: &str) -> Result<i16> {
    i16::try_from(list.len()).map_err(|_| Error::invalid_operation(format!("There are too many {what}.")))
}

/// Offsets are 32-bit in version 1, 64-bit in version 4.
fn fill_position(bw: &mut Writer, name: String) -> Result<()> {
    let position = bw.position();
    bw.fill_varint(name, position)
}

impl Entry {
    fn read(br: &mut Reader, wide: bool, budget: &mut Budget) -> Result<Self> {
        let name_offset = br.read_varint()?;
        let indices_offset = br.read_varint()?;
        let mut extra_offsets = [0; 2];
        let index_count = if wide {
            extra_offsets = [br.read_i64()?, br.read_i64()?];
            count(br.read_i64()?)?
        } else {
            let index_count = br.read_i16()?;
            br.assert_i16(&[0])?;
            count(index_count)?
        };

        let name = budget.get_name(br, name_offset)?;
        let indices = br.get_i16s(indices_offset, index_count)?;
        budget.take(index_count * 2)?;
        let [extra_data, extra_data2] = extra_offsets.map(|offset| -> Result<_> {
            if offset == 0 {
                return Ok(None);
            }
            let data = br.get_i32s(offset, index_count)?;
            budget.take(index_count * 4)?;
            Ok(Some(data))
        });
        Ok(Self { name, indices, extra_data: extra_data?, extra_data2: extra_data2? })
    }

    fn write(&self, bw: &mut Writer, index: usize, wide: bool) -> Result<()> {
        bw.reserve_varint(format!("NameOffset{index}"))?;
        bw.reserve_varint(format!("IndicesOffset{index}"))?;
        if wide {
            bw.reserve_varint(format!("ExtraOffset{index}"))?;
            bw.reserve_varint(format!("SecondExtraOffset{index}"))?;
            bw.write_i64(self.indices.len() as i64);
        } else {
            bw.write_i16(count16(&self.indices, "vertices in a mesh for version 1")?);
            bw.write_i16(0);
        }
        Ok(())
    }

    fn write_extra_data(&self, bw: &mut Writer, name: String, data: Option<&[i32]>) -> Result<()> {
        let Some(data) = data else { return bw.fill_varint(name, 0) };
        check_length(&format!("Extra data of entry {}", self.name), self.indices.len() as i64, data)?;
        fill_position(bw, name)?;
        bw.write_i32s(data);
        Ok(())
    }
}

impl Group {
    fn read(br: &mut Reader, budget: &mut Budget) -> Result<Self> {
        let name_offset = br.read_i64()?;
        let points_offset = br.read_i64()?;
        let point_count = br.read_i16()?;
        let id = br.read_i16()?;
        br.assert_i32(&[0])?;

        let name = budget.get_name(br, name_offset)?;
        let point_count = count(point_count)?;
        let read_point = |br: &mut Reader| Ok(Point { position: br.read_vector3()?, index: br.read_i32()? });
        let points = br.at(points_offset, |br| (0..point_count).map(|_| read_point(br)).collect())?;
        budget.take(point_count * 16)?;
        Ok(Self { name, id, points })
    }

    fn write(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.reserve_varint(format!("GroupNameOffset{index}"))?;
        bw.reserve_varint(format!("GroupPointsOffset{index}"))?;
        bw.write_i16(count16(&self.points, "points in a group")?);
        bw.write_i16(self.id);
        bw.write_i32(0);
        Ok(())
    }
}

impl SoulsFile for F2tr {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 4 && br.get_ascii_len(0, 4)? == "F2TR")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.assert_ascii(&["F2TR"])?;
        let mut f2tr = Self { big_endian: br.assert_u8(&[0, 0xFF])? == 0xFF, ..Self::default() };
        br.big_endian = f2tr.big_endian;
        br.assert_u8(&[0])?;
        f2tr.version = br.assert_i16(&[1, 4])?;
        let wide = f2tr.is_wide();
        br.varint_long = wide;
        br.assert_i16(&[0])?;
        br.assert_i16(&[if wide { 0x18 } else { 0x10 }])?; // Header size
        let entry_count = count(br.read_i16()?)?;
        br.assert_i16(&[if wide { 0x28 } else { 0xC }])?; // Entry size
        let mut group_count = 0;
        if wide {
            group_count = count(br.read_i16()?)?;
            br.assert_i16(&[0x18])?; // Group size
            br.assert_i32(&[0])?;
        }

        let mut budget = Budget(br.length() as u64 * 4 + 0x10000);
        f2tr.entries = (0..entry_count).map(|_| Entry::read(br, wide, &mut budget)).collect::<Result<_>>()?;
        f2tr.groups = (0..group_count).map(|_| Group::read(br, &mut budget)).collect::<Result<_>>()?;
        Ok(f2tr)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let wide = self.is_wide();
        bw.big_endian = self.big_endian;
        bw.varint_long = wide;
        bw.write_ascii("F2TR", false);
        bw.write_u8(if self.big_endian { 0xFF } else { 0 });
        bw.write_u8(0);
        bw.write_i16(self.version);
        bw.write_i16(0);
        bw.write_i16(if wide { 0x18 } else { 0x10 });
        bw.write_i16(count16(&self.entries, "entries")?);
        bw.write_i16(if wide { 0x28 } else { 0xC });
        // Version 1 has none of what only version 4 has
        let groups = if wide { &self.groups[..] } else { &[] };
        if wide {
            bw.write_i16(count16(groups, "groups")?);
            bw.write_i16(0x18);
            bw.write_i32(0);
        }

        for (i, entry) in self.entries.iter().enumerate() {
            entry.write(bw, i, wide)?;
        }
        for (i, group) in groups.iter().enumerate() {
            group.write(bw, i)?;
        }

        for (i, entry) in self.entries.iter().enumerate() {
            fill_position(bw, format!("IndicesOffset{i}"))?;
            bw.write_i16s(&entry.indices);
        }
        if wide {
            bw.pad(4)?;
            for (i, entry) in self.entries.iter().enumerate() {
                entry.write_extra_data(bw, format!("ExtraOffset{i}"), entry.extra_data.as_deref())?;
            }
            for (i, entry) in self.entries.iter().enumerate() {
                entry.write_extra_data(bw, format!("SecondExtraOffset{i}"), entry.extra_data2.as_deref())?;
            }
        }
        for (i, group) in groups.iter().enumerate() {
            fill_position(bw, format!("GroupPointsOffset{i}"))?;
            for point in &group.points {
                bw.write_vector3(point.position);
                bw.write_i32(point.index);
            }
        }

        for (i, entry) in self.entries.iter().enumerate() {
            fill_position(bw, format!("NameOffset{i}"))?;
            bw.write_utf16(&entry.name, true);
        }
        for (i, group) in groups.iter().enumerate() {
            fill_position(bw, format!("GroupNameOffset{i}"))?;
            bw.write_utf16(&group.name, true);
        }
        Ok(())
    }
}
