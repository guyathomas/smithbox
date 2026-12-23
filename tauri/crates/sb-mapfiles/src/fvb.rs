use crate::util::{assert_zeros, count, len32, read_array, to_i32, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// Offsets in the file are relative to the end of the header.
const HEADER_SIZE: i64 = 0x3C;

/// The boxes of volumetric fog in an AC6, ER or NR map. Extension: .fvb
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fvb {
    /// 1 in AC6 and ER, 2 in NR, which adds two textures to each volume.
    pub version: i32,
    pub volumes: Vec<Volume>,
}

/// An oriented box of fog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    /// As stored: the first three parts are little-endian. Volumes of different maps can have the same one, so it may
    /// identify what the volume was copied from.
    pub guid: [u8; 16],
    /// Usually Japanese and often starts with "Fog_".
    pub name: String,
    /// Unknown; 1 in all known files.
    pub unk1c: i32,
    /// The value ID of the "FogVolume ParamEditor" group in a GPARAM: the map's own, that of mapbase or a
    /// weatheroutdoor one.
    pub fog_id: i32,
    /// The asset texture that gives the fog a height map, such as "AET822_009_1m". Usually a BC4 texture seen from
    /// above, scaled to the box.
    pub height_map_name: Option<String>,
    /// The asset texture that colors the fog, such as "AET586_946_a". Not stored before version 2.
    pub color_map_name: Option<String>,
    /// A third asset texture, named like a height map; only one volume of NR has it. Not stored before version 2.
    pub texture_name3: Option<String>,
    /// The center of the box.
    pub position: Vector3,
    /// In radians.
    pub rotation: Vector3,
    /// The full size of the box.
    pub scale: Vector3,
    /// AC6 has none, ER only property 0, and NR properties 0, 10, 11 and 20 to 29.
    pub properties: Vec<Property>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Property {
    /// Its meaning is unknown.
    pub id: i32,
    pub value: PropertyValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PropertyValue {
    Int(i32),
    /// Only seen on property 10 in NR.
    Enum(i32),
    Float(f32),
    /// 0 or 1 in all known files.
    Bool(u8),
}

impl Default for Fvb {
    fn default() -> Self {
        Self { version: 1, volumes: Vec::new() }
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self {
            guid: [0; 16],
            name: String::new(),
            unk1c: 1,
            fog_id: 0,
            height_map_name: None,
            color_map_name: None,
            texture_name3: None,
            position: Vector3::default(),
            rotation: Vector3::default(),
            scale: Vector3::new(1.0, 1.0, 1.0),
            properties: Vec::new(),
        }
    }
}

impl Default for Property {
    fn default() -> Self {
        Self { id: 0, value: PropertyValue::Int(-1) }
    }
}

fn volume_size(version: i32) -> i32 {
    if version == 1 {
        0x60
    } else {
        0x70
    }
}

impl SoulsFile for Fvb {
    fn matches(br: &mut Reader) -> Result<bool> {
        if br.length() < HEADER_SIZE {
            return Ok(false);
        }
        let version = br.get_i32(4)?;
        Ok(br.get_i32(0)? == 1 && matches!(version, 1 | 2) && br.get_i32(0x14)? == volume_size(version))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_i32(&[1])?;
        let version = br.assert_i32(&[1, 2])?;
        let volume_count = count(br.read_i32()?)?;
        let data_size = br.read_i32()?;
        br.assert_i32(&[0])?;
        br.assert_i32(&[volume_size(version)])?;
        assert_zeros(br, 9)?;

        br.set_position(HEADER_SIZE + i64::from(data_size));
        let mut budget = Budget::new(br);
        let volumes = (0..volume_count).map(|_| Volume::read(br, version, &mut budget)).collect::<Result<_>>()?;
        Ok(Self { version, volumes })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_i32s(&[1, self.version, len32(&self.volumes)?]);
        bw.reserve_i32("DataSize")?;
        bw.write_i32s(&[0, volume_size(self.version)]);
        bw.write_i32s(&[0; 9]);

        let offsets =
            self.volumes.iter().map(|volume| volume.write_data(bw, self.version)).collect::<Result<Vec<_>>>()?;
        let data_size = data_offset(bw)?;
        bw.fill_i32("DataSize", data_size)?;
        for (volume, offsets) in self.volumes.iter().zip(offsets) {
            volume.write(bw, self.version, offsets)?;
        }
        Ok(())
    }
}

fn data_offset(bw: &Writer) -> Result<i32> {
    to_i32(bw.position() - HEADER_SIZE)
}

/// Writes a string into a buffer of whole 8-character blocks, as the game's tools store them. Returns its offset.
fn write_buffered_utf16(bw: &mut Writer, text: &str) -> Result<i32> {
    let offset = data_offset(bw)?;
    bw.write_utf16(text, true);
    let length = text.encode_utf16().count();
    bw.write_pattern(((length | 7) - length) * 2, 0);
    Ok(offset)
}

/// Where a volume's data is, relative to the end of the header.
#[derive(Default)]
struct DataOffsets {
    name: i32,
    textures: [i32; 3],
    properties: i32,
}

impl Volume {
    fn read(br: &mut Reader, version: i32, budget: &mut Budget) -> Result<Self> {
        let guid = read_array(br)?;
        let name_offset = br.read_i32()?;
        assert_zeros(br, 2)?;
        let unk1c = br.read_i32()?;
        let fog_id = br.read_i32()?;
        br.assert_i32(&[0])?;
        let mut texture_offsets = [0; 3];
        for offset in texture_offsets.iter_mut().take(if version >= 2 { 3 } else { 1 }) {
            *offset = br.read_i32()?;
            br.assert_i32(&[0])?;
        }
        let position = br.read_vector3()?;
        let rotation = br.read_vector3()?;
        let scale = br.read_vector3()?;
        let property_count = count(br.read_i32()?)?;
        let properties_offset = br.read_i32()?;
        br.assert_i32(&[0])?;

        let name = budget.get_utf16(br, HEADER_SIZE + i64::from(name_offset))?;
        // The name is always first in a volume's data, so an offset of 0 means no texture
        let mut texture = |offset: i32| match offset {
            0 => Ok(None),
            _ => budget.get_utf16(br, HEADER_SIZE + i64::from(offset)).map(Some),
        };
        let [height_map, color_map, texture3] = texture_offsets;
        let (height_map_name, color_map_name, texture_name3) =
            (texture(height_map)?, texture(color_map)?, texture(texture3)?);
        budget.take_list(property_count, 0x10)?;
        let properties = br.at(HEADER_SIZE + i64::from(properties_offset), |br| {
            (0..property_count).map(|_| Property::read(br)).collect::<Result<_>>()
        })?;
        Ok(Self {
            guid,
            name,
            unk1c,
            fog_id,
            height_map_name,
            color_map_name,
            texture_name3,
            position,
            rotation,
            scale,
            properties,
        })
    }

    fn write_data(&self, bw: &mut Writer, version: i32) -> Result<DataOffsets> {
        let mut offsets = DataOffsets { name: write_buffered_utf16(bw, &self.name)?, ..DataOffsets::default() };
        let textures = [&self.height_map_name, &self.color_map_name, &self.texture_name3];
        for (texture, offset) in textures.into_iter().zip(&mut offsets.textures).take(if version >= 2 { 3 } else { 1 })
        {
            if let Some(texture) = texture {
                *offset = write_buffered_utf16(bw, texture)?;
            }
        }

        // An empty list has an offset of 0
        if self.properties.is_empty() {
            return Ok(offsets);
        }
        offsets.properties = data_offset(bw)?;
        let mut value_offset = i64::from(offsets.properties) + self.properties.len() as i64 * 0x10;
        for property in &self.properties {
            bw.write_i32s(&[property.id, property.value.type_id(), to_i32(value_offset)?, 0]);
            value_offset += property.value.size();
        }
        for property in &self.properties {
            match property.value {
                PropertyValue::Int(value) | PropertyValue::Enum(value) => bw.write_i32(value),
                PropertyValue::Float(value) => bw.write_f32(value),
                PropertyValue::Bool(value) => bw.write_u8(value),
            }
        }
        Ok(offsets)
    }

    fn write(&self, bw: &mut Writer, version: i32, offsets: DataOffsets) -> Result<()> {
        bw.write_bytes(&self.guid);
        bw.write_i32s(&[offsets.name, 0, 0, self.unk1c, self.fog_id, 0]);
        for offset in offsets.textures.into_iter().take(if version >= 2 { 3 } else { 1 }) {
            bw.write_i32s(&[offset, 0]);
        }
        bw.write_vector3(self.position);
        bw.write_vector3(self.rotation);
        bw.write_vector3(self.scale);
        bw.write_i32s(&[len32(&self.properties)?, offsets.properties, 0]);
        Ok(())
    }
}

impl Property {
    fn read(br: &mut Reader) -> Result<Self> {
        let id = br.read_i32()?;
        let r#type = br.read_i32()?;
        let value_offset = br.read_i32()?;
        br.assert_i32(&[0])?;
        let value = br.at(HEADER_SIZE + i64::from(value_offset), |br| {
            Ok(match r#type {
                0 => PropertyValue::Int(br.read_i32()?),
                1 => PropertyValue::Enum(br.read_i32()?),
                2 => PropertyValue::Float(br.read_f32()?),
                3 => PropertyValue::Bool(br.read_u8()?),
                _ => return Err(Error::invalid_data(format!("0x{type:X} is not a known fog property type"))),
            })
        })?;
        Ok(Self { id, value })
    }
}

impl PropertyValue {
    fn type_id(self) -> i32 {
        match self {
            Self::Int(_) => 0,
            Self::Enum(_) => 1,
            Self::Float(_) => 2,
            Self::Bool(_) => 3,
        }
    }

    /// The number of bytes the value takes in the file.
    fn size(self) -> i64 {
        if matches!(self, Self::Bool(_)) {
            1
        } else {
            4
        }
    }
}
