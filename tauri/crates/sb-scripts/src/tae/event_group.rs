use super::TaeFormat;
use crate::util::{count, stored_count};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// A group of events in an animation, with a type that does not necessarily match theirs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventGroup {
    pub group_type: i64,
    /// What a group of type 128 applies to (DES, DS1 and DESR). DES files leave it out.
    pub cutscene_entity: Option<CutsceneEntity>,
    /// SDT and later: the group's data block as read, from its data offset up to its values; None when the offset was
    /// 0. AC6 type 192 groups have 16 bytes here. Not decoded.
    pub raw_group_data: Option<Vec<u8>>,
    /// The `read_index` of the group's events in the order the file listed them (not always ascending in AC6), used
    /// while the group holds the same events. Kept when the group changes, so undoing that gives the bytes read.
    pub read_order: Vec<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutsceneEntity {
    pub entity_type: CutsceneEntityType,
    pub entity_id_part1: i16,
    pub entity_id_part2: i16,
    pub area: i8,
    pub block: i8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutsceneEntityType {
    #[default]
    Character = 0,
    Object = 1,
    MapPiece = 2,
    DummyNode = 4,
}

impl EventGroup {
    /// The type of the groups that apply to a cutscene entity.
    pub const CUTSCENE_ENTITY: i64 = 128;

    pub fn new(group_type: i64) -> Self {
        let cutscene_entity = (group_type == Self::CUTSCENE_ENTITY).then(CutsceneEntity::default);
        Self { group_type, cutscene_entity, ..Self::default() }
    }

    /// Reads a group and the offsets of its events' headers.
    pub(super) fn read(br: &mut Reader, format: TaeFormat) -> Result<(Self, Vec<i64>)> {
        let entry_count = count(br.read_varint()?)?;
        let values_offset = br.read_varint()?;
        let type_offset = br.read_varint()?;
        if format != TaeFormat::DS1 && format != TaeFormat::DESR {
            br.assert_varint(&[0])?;
        }
        // DES group headers are 0x20 long: the four fields, then 16 zero bytes
        if format == TaeFormat::DES {
            br.assert_pattern(0x10, 0)?;
        }

        let mut group = Self::default();
        br.at(type_offset, |br| {
            group.group_type = br.read_varint()?;
            let after_offset = br.position() + br.varint_size();
            match format {
                TaeFormat::SOTFS => {
                    br.assert_varint(&[after_offset])?;
                    br.assert_varint(&[0])?;
                    br.assert_varint(&[0])?;
                }
                TaeFormat::DS3 | TaeFormat::SDT => {
                    // A data offset, 0 for most groups. AC6 type 192 groups point it right after itself, at a data
                    // block that runs up to the group values (16 bytes, 01 01 01 00 …), kept as read.
                    let data_offset = br.get_varint(br.position())?;
                    if format == TaeFormat::SDT && data_offset == after_offset && values_offset > data_offset {
                        let size = (values_offset - data_offset) as usize;
                        group.raw_group_data = Some(br.get_bytes(data_offset, size)?.to_vec());
                    } else {
                        br.assert_varint(&[0])?;
                    }
                }
                TaeFormat::DES | TaeFormat::DS1 | TaeFormat::DESR => {
                    let data_offset = br.read_varint()?;
                    if data_offset != 0 && group.group_type == Self::CUTSCENE_ENTITY {
                        group.cutscene_entity = Some(br.at(data_offset, CutsceneEntity::read)?);
                    }
                }
            }
            Ok(())
        })?;

        let header_offsets = if format == TaeFormat::SOTFS {
            br.get_varints(values_offset, entry_count)?
        } else {
            br.get_i32s(values_offset, entry_count)?.into_iter().map(i64::from).collect()
        };
        Ok((group, header_offsets))
    }

    pub(super) fn write_header(
        &self,
        bw: &mut Writer,
        animation: usize,
        index: usize,
        event_count: usize,
        format: TaeFormat,
    ) -> Result<()> {
        bw.write_varint(stored_count(event_count)?.into());
        bw.reserve_varint(format!("EventGroupValuesOffset{animation}:{index}"))?;
        bw.reserve_varint(format!("EventGroupTypeOffset{animation}:{index}"))?;
        if format != TaeFormat::DS1 && format != TaeFormat::DESR {
            bw.write_varint(0);
        }
        if format == TaeFormat::DES {
            bw.write_pattern(0x10, 0);
        }
        Ok(())
    }

    pub(super) fn write_data(
        &self,
        bw: &mut Writer,
        animation: usize,
        index: usize,
        event_header_offsets: &[i64],
        format: TaeFormat,
    ) -> Result<()> {
        bw.fill_varint(format!("EventGroupTypeOffset{animation}:{index}"), bw.position())?;
        bw.write_varint(self.group_type);

        let after_offset = bw.position() + bw.varint_size();
        match (format, &self.raw_group_data, &self.cutscene_entity) {
            (TaeFormat::SOTFS, ..) => bw.write_varints(&[after_offset, 0, 0]),
            (TaeFormat::SDT, Some(data), _) => {
                bw.write_varint(after_offset);
                bw.write_bytes(data);
            }
            (TaeFormat::DES | TaeFormat::DS1 | TaeFormat::DESR, _, Some(entity))
                if self.group_type == Self::CUTSCENE_ENTITY =>
            {
                bw.write_varint(after_offset);
                entity.write(bw);
            }
            _ => bw.write_varint(0),
        }

        // DES pads the type struct to 0x10 before the values
        if format == TaeFormat::DES {
            bw.pad(0x10)?;
        }
        bw.fill_varint(format!("EventGroupValuesOffset{animation}:{index}"), bw.position())?;
        for &offset in event_header_offsets {
            if format == TaeFormat::SOTFS {
                bw.write_varint(offset);
            } else {
                bw.write_i32(offset as i32);
            }
        }
        if format != TaeFormat::DS1 {
            bw.pad(0x10)?;
        }
        Ok(())
    }
}

impl CutsceneEntity {
    fn read(br: &mut Reader) -> Result<Self> {
        let entity_type = match br.read_u16()? {
            0 => CutsceneEntityType::Character,
            1 => CutsceneEntityType::Object,
            2 => CutsceneEntityType::MapPiece,
            4 => CutsceneEntityType::DummyNode,
            v => return Err(Error::invalid_data(format!("Unknown cutscene entity type: 0x{v:X}"))),
        };
        let entity_id_part1 = br.read_i16()?;
        let entity_id_part2 = br.read_i16()?;
        let block = br.read_i8()?;
        let area = br.read_i8()?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[0])?;
        Ok(Self { entity_type, entity_id_part1, entity_id_part2, area, block })
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_u16(self.entity_type as u16);
        bw.write_i16(self.entity_id_part1);
        bw.write_i16(self.entity_id_part2);
        bw.write_i8(self.block);
        bw.write_i8(self.area);
        bw.write_i32(0);
        bw.write_i32(0);
    }
}
