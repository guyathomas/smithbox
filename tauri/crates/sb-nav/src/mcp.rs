use crate::util::{check_index, count, get_i32s, len32, pos32, read_list, trailing_data, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// A basic graph of connected volumes in DeS and DS1. Extension: .mcp
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mcp {
    /// True for DeS, false for DS1.
    pub big_endian: bool,
    pub unk04: i32,
    pub rooms: Vec<Room>,
    /// Stale data after the last structure, which some DeS files have.
    pub trailing_data: Vec<u8>,
}

/// A volume of space with connections to other rooms.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Room {
    /// The map the room is in: mAA_BB_CC_DD as 0xAABBCCDD.
    pub map_id: u32,
    /// Index of the room among those with the same map ID, for files that span several maps.
    pub local_index: i32,
    pub bounding_box_min: Vector3,
    pub bounding_box_max: Vector3,
    pub connected_room_indices: Vec<i32>,
}

impl SoulsFile for Mcp {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("MCP files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = true;
        let big_endian = br.assert_i32(&[2, 0x2000000])? == 2;
        br.big_endian = big_endian;
        let unk04 = br.read_i32()?;
        let room_count = count(br.read_i32()?)?;
        let rooms_offset = br.read_i32()?;

        let budget = &mut Budget::new(br);
        br.set_position(rooms_offset.into());
        let mut end = br.position().max(0x10);
        let rooms = read_list(room_count, || {
            let map_id = br.read_u32()?;
            let local_index = br.read_i32()?;
            let index_count = br.read_i32()?;
            let indices_offset = br.read_i32()?;
            let room = Room {
                map_id,
                local_index,
                bounding_box_min: br.read_vector3()?,
                bounding_box_max: br.read_vector3()?,
                connected_room_indices: get_i32s(br, budget, indices_offset, index_count)?,
            };
            end = end.max(br.position()).max(i64::from(indices_offset) + i64::from(index_count) * 4);
            Ok(room)
        })?;
        Ok(Self { big_endian, unk04, rooms, trailing_data: trailing_data(br, end)? })
    }

    fn validate(&self) -> Result<()> {
        for (i, room) in self.rooms.iter().enumerate() {
            for &index in &room.connected_room_indices {
                check_index(self.rooms.len(), index, || format!("Connected room of room {i}"))?;
            }
        }
        Ok(())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = self.big_endian;
        bw.write_i32s(&[2, self.unk04, len32(&self.rooms)?]);
        bw.reserve_i32("RoomsOffset")?;

        let mut indices_offsets = Vec::with_capacity(self.rooms.len());
        for room in &self.rooms {
            indices_offsets.push(pos32(bw)?);
            bw.write_i32s(&room.connected_room_indices);
        }

        let rooms_offset = pos32(bw)?;
        bw.fill_i32("RoomsOffset", rooms_offset)?;
        for (room, indices_offset) in self.rooms.iter().zip(indices_offsets) {
            bw.write_u32(room.map_id);
            bw.write_i32s(&[room.local_index, len32(&room.connected_room_indices)?, indices_offset]);
            bw.write_vector3(room.bounding_box_min);
            bw.write_vector3(room.bounding_box_max);
        }
        bw.write_bytes(&self.trailing_data);
        Ok(())
    }
}
