use crate::util::{count, len32, to_i32, Budget};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// Spherical harmonics light probes for lighting characters and objects in a map. Extension: .btpb
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Btpb {
    /// Decides the byte order and the fields.
    pub version: BtpbVersion,
    /// Unknown; probably bounding box min.
    pub unk1c: Vector3,
    /// Unknown; probably bounding box max.
    pub unk28: Vector3,
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BtpbVersion {
    /// DS2 on PC, and SotFS on all platforms.
    DarkSouls2LE,
    /// DS2 on PS3 and X360.
    DarkSouls2BE,
    Bloodborne,
    DarkSouls3,
}

/// A volume containing light probes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// Only stored when the lowest bit of `flags08` is set, and needed then.
    pub name: Option<String>,
    /// Probably flags.
    pub flags08: i32,
    pub unk10: i32,
    pub unk14: i32,
    pub unk18: i32,
    pub unk1c: f32,
    pub unk20: f32,
    pub unk24: f32,
    /// Unknown; probably bounding box min.
    pub unk28: Vector3,
    /// Unknown; probably bounding box max.
    pub unk34: Vector3,
    pub probes: Vec<Probe>,
    /// Only stored since DS3, like the fields after it.
    pub unk48: f32,
    pub unk4c: f32,
    pub unk50: f32,
    pub unk94: u8,
    pub unk95: u8,
    pub unk96: u8,
}

/// Directional lighting information at a point.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    /// First-order spherical harmonics coefficients in R0G0B0R1G1B1... order.
    pub coefficients: [i16; 12],
    /// Multiplies sun lighting, where 0 is 0% sun and 1024 is 100%.
    pub light_mask: i16,
    /// Unknown; always 0 outside the chalice BTPB.
    pub unk1a: i16,
    /// Not stored in DS2.
    pub position: Vector3,
}

impl BtpbVersion {
    const ALL: [Self; 4] = [Self::DarkSouls2LE, Self::DarkSouls2BE, Self::Bloodborne, Self::DarkSouls3];

    fn big_endian(self) -> bool {
        self == Self::DarkSouls2BE
    }

    /// The first two values of the header, the group size and the probe size.
    fn header(self) -> [i32; 4] {
        match self {
            Self::DarkSouls2LE | Self::DarkSouls2BE => [2, 1, 0x40, 0x1C],
            Self::Bloodborne => [2, 1, 0x48, 0x48],
            Self::DarkSouls3 => [3, 0, 0x98, 0x48],
        }
    }
}

impl Default for Btpb {
    fn default() -> Self {
        Self {
            version: BtpbVersion::DarkSouls3,
            unk1c: Vector3::default(),
            unk28: Vector3::default(),
            groups: Vec::new(),
        }
    }
}

impl SoulsFile for Btpb {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("BTPB files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let big_endian = br.get_bool(0x10)?;
        br.big_endian = big_endian;

        let unk00 = br.assert_i32(&[2, 3])?;
        let unk04 = br.assert_i32(&[0, 1])?;
        let group_count = count(br.read_i32()?)?;
        let data_length = br.read_i32()?;
        br.assert_bool(big_endian)?;
        br.assert_pattern(3, 0)?;
        let group_size = br.assert_i32(&[0x40, 0x48, 0x98])?;
        let probe_size = br.assert_i32(&[0x1C, 0x48])?;
        let unk1c = br.read_vector3()?;
        let unk28 = br.read_vector3()?;
        br.assert_i64(&[0])?;

        let header = [unk00, unk04, group_size, probe_size];
        let version = BtpbVersion::ALL
            .into_iter()
            .find(|version| version.big_endian() == big_endian && version.header() == header)
            .ok_or_else(|| {
                Error::invalid_data(format!("Unknown BTPB format: {header:X?}, big-endian: {big_endian}"))
            })?;
        br.varint_long = version >= BtpbVersion::Bloodborne;

        let data_start = br.position();
        br.skip(data_length.into());
        let mut budget = Budget::new(br);
        let groups =
            (0..group_count).map(|_| Group::read(br, version, data_start, &mut budget)).collect::<Result<_>>()?;
        Ok(Self { version, unk1c, unk28, groups })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let [unk00, unk04, group_size, probe_size] = self.version.header();
        bw.big_endian = self.version.big_endian();
        bw.varint_long = self.version >= BtpbVersion::Bloodborne;

        bw.write_i32s(&[unk00, unk04, len32(&self.groups)?]);
        bw.reserve_i32("DataLength")?;
        bw.write_bytes(&[bw.big_endian.into(), 0, 0, 0]);
        bw.write_i32s(&[group_size, probe_size]);
        bw.write_vector3(self.unk1c);
        bw.write_vector3(self.unk28);
        bw.write_i64(0);

        let data_start = bw.position();
        let offsets = self
            .groups
            .iter()
            .map(|group| group.write_data(bw, self.version, data_start))
            .collect::<Result<Vec<_>>>()?;
        let data_length = to_i32(bw.position() - data_start)?;
        bw.fill_i32("DataLength", data_length)?;
        for (group, (name_offset, probes_offset)) in self.groups.iter().zip(offsets) {
            group.write(bw, self.version, name_offset, probes_offset)?;
        }
        Ok(())
    }
}

impl Group {
    fn has_name(&self) -> bool {
        self.flags08 & 1 != 0
    }

    fn read(br: &mut Reader, version: BtpbVersion, data_start: i64, budget: &mut Budget) -> Result<Self> {
        let name_offset = br.read_varint()?;
        let flags08 = br.read_i32()?;
        let probe_count = count(br.read_i32()?)?;
        let mut group = Self {
            flags08,
            unk10: br.read_i32()?,
            unk14: br.read_i32()?,
            unk18: br.read_i32()?,
            unk1c: br.read_f32()?,
            unk20: br.read_f32()?,
            unk24: br.read_f32()?,
            unk28: br.read_vector3()?,
            unk34: br.read_vector3()?,
            ..Self::default()
        };
        let probes_offset = br.read_varint()?;
        if version >= BtpbVersion::DarkSouls3 {
            group.unk48 = br.read_f32()?;
            group.unk4c = br.read_f32()?;
            group.unk50 = br.read_f32()?;
            br.assert_pattern(0x40, 0)?;
            group.unk94 = br.read_u8()?;
            group.unk95 = br.read_u8()?;
            group.unk96 = br.read_u8()?;
            br.assert_u8(&[0])?;
        }

        if group.has_name() {
            group.name = Some(budget.get_utf16(br, data_start.saturating_add(name_offset))?);
        }
        budget.take_list(probe_count, version.header()[3] as usize)?;
        group.probes = br.at(data_start.saturating_add(probes_offset), |br| {
            (0..probe_count).map(|_| Probe::read(br, version)).collect::<Result<_>>()
        })?;
        Ok(group)
    }

    /// Returns the offsets of the name and the probes.
    fn write_data(&self, bw: &mut Writer, version: BtpbVersion, data_start: i64) -> Result<(i64, i64)> {
        let mut name_offset = 0;
        if self.has_name() {
            let name = self.name.as_deref().ok_or_else(|| {
                Error::invalid_operation("A light probe group has no name, but its flags say that it has one")
            })?;
            name_offset = bw.position() - data_start;
            bw.write_utf16(name, true);
            bw.pad_relative(data_start, 8)?;
        }
        let probes_offset = bw.position() - data_start;
        for probe in &self.probes {
            probe.write(bw, version);
        }
        Ok((name_offset, probes_offset))
    }

    fn write(&self, bw: &mut Writer, version: BtpbVersion, name_offset: i64, probes_offset: i64) -> Result<()> {
        bw.write_varint(name_offset);
        bw.write_i32s(&[self.flags08, len32(&self.probes)?, self.unk10, self.unk14, self.unk18]);
        bw.write_f32s(&[self.unk1c, self.unk20, self.unk24]);
        bw.write_vector3(self.unk28);
        bw.write_vector3(self.unk34);
        bw.write_varint(probes_offset);
        if version >= BtpbVersion::DarkSouls3 {
            bw.write_f32s(&[self.unk48, self.unk4c, self.unk50]);
            bw.write_pattern(0x40, 0);
            bw.write_bytes(&[self.unk94, self.unk95, self.unk96, 0]);
        }
        Ok(())
    }
}

impl Probe {
    fn read(br: &mut Reader, version: BtpbVersion) -> Result<Self> {
        let mut coefficients = [0; 12];
        for coefficient in &mut coefficients {
            *coefficient = br.read_i16()?;
        }
        let mut probe =
            Self { coefficients, light_mask: br.read_i16()?, unk1a: br.read_i16()?, position: Vector3::default() };
        if version >= BtpbVersion::Bloodborne {
            probe.position = br.read_vector3()?;
            br.assert_pattern(0x20, 0)?;
        }
        Ok(probe)
    }

    fn write(&self, bw: &mut Writer, version: BtpbVersion) {
        bw.write_i16s(&self.coefficients);
        bw.write_i16s(&[self.light_mask, self.unk1a]);
        if version >= BtpbVersion::Bloodborne {
            bw.write_vector3(self.position);
            bw.write_pattern(0x20, 0);
        }
    }
}
