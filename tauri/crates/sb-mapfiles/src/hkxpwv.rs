use crate::util::assert_zeros;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// Settings for the bones of a character's animation and ragdoll skeletons. Extension: .hkxpwv
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hkxpwv {
    /// Read as little-endian, before the byte order is known: 1 in little-endian files, 0x1000000 in big-endian ones and 0
    /// in DeS. Set it to 1 to write a big-endian file that can be read again.
    pub version: i32,
    /// Decides the sizes of the entries. An empty file reads as BB.
    pub game: GameType,
    pub big_endian: bool,
    /// Unknown; 1 in every file. Only stored in DeS.
    pub des_unk0a: u16,
    /// How many of the bone map entries belong to each of six groups, in order. Only stored in DeS.
    pub des_group_counts: [u16; 6],
    /// Unknown; 0, 1, 2, or 5. Not stored in DeS.
    pub unk_c: u32,
    /// Items which affect bone map entries in the HKX. The only list of DeS.
    pub bone_map_entries: Vec<BoneMapEntry>,
    /// Items which affect bones in the animation skeleton.
    pub anim_bone_entries: Vec<AnimBoneEntry>,
    /// Items which affect ragdoll bones.
    pub ragdoll_bone_entries: Vec<RagdollBoneEntry>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum GameType {
    #[default]
    Ds1,
    Bb,
    Ds3,
    Des,
}

/// Both values are 16-bit except in BB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoneMapEntry {
    pub unknown_value_a: i32,
    pub unknown_value_b: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimBoneEntry {
    /// ID of the SkeletonParam entry of the bone.
    pub skeleton_param_id: i16,
    /// Unknown; 0 to 3 on PC, and 0, 0x10, 0x20 or 0x30 on PS3.
    pub unk2: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagdollBoneEntry {
    /// ID of the RagdollParam entry of the bone, or -1. 16-bit except in BB.
    pub ragdoll_param_id: i32,
    /// The animation ID to play when the bone is damaged: a99_XXXX in the TAE.
    pub damage_anim_id: i16,
    /// Defines which NPC part group (if any) the bone's collider is assigned to. Used for NPC part events in EMEVD or
    /// enemy weak points.
    pub npc_part_group_index: u8,
    pub unknown: u8,
    /// Only stored in BB.
    pub unknown_bb: i8,
    /// Only stored in DS3.
    pub unk0c: i32,
    /// Only stored in DS3.
    pub unk10: i32,
    /// Not stored in BB.
    pub unk_db: u8,
}

impl Default for BoneMapEntry {
    fn default() -> Self {
        Self { unknown_value_a: -1, unknown_value_b: 0 }
    }
}

impl Default for AnimBoneEntry {
    fn default() -> Self {
        Self { skeleton_param_id: -1, unk2: 0 }
    }
}

impl Default for RagdollBoneEntry {
    fn default() -> Self {
        Self {
            ragdoll_param_id: -1,
            damage_anim_id: -1,
            npc_part_group_index: 0,
            unknown: 0,
            unknown_bb: -1,
            unk0c: 0,
            unk10: 0,
            unk_db: 0,
        }
    }
}

fn wrong_size() -> Error {
    Error::invalid_data("Invalid struct sizes found in HKXPWV file.")
}

/// Longer lists lose the upper half of their count, as in SoulsFormats.
fn count16<T>(list: &[T]) -> u16 {
    list.len() as u16
}

impl SoulsFile for Hkxpwv {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("HKXPWV files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        let version = br.read_i32()?;
        // Version 0, with the header size in big-endian
        if version == 0 && br.length() >= 0x20 && br.get_u16(6)? == 0x2000 {
            return Self::read_des(br);
        }
        let big_endian = version == 0x1000000;
        if big_endian {
            br.big_endian = true;
        }

        br.assert_i16(&[0])?;
        let bone_map_count = br.read_u16()?;
        let anim_bone_count = br.read_u16()?;
        let ragdoll_bone_count = br.read_u16()?;

        let size = |bone_map_size: i64, ragdoll_bone_size: i64| {
            0x20 + i64::from(bone_map_count) * bone_map_size
                + i64::from(anim_bone_count) * 8
                + i64::from(ragdoll_bone_count) * ragdoll_bone_size
        };
        let game = match br.length() {
            length if length == size(8, 16) => GameType::Bb,
            length if length == size(4, 16) => GameType::Ds3,
            length if length == size(4, 8) => GameType::Ds1,
            _ => return Err(wrong_size()),
        };

        let unk_c = br.assert_u32(&[0, 1, 2, 5])?;
        assert_zeros(br, 4)?;
        Ok(Self {
            version,
            game,
            big_endian,
            des_unk0a: 0,
            des_group_counts: [0; 6],
            unk_c,
            bone_map_entries: (0..bone_map_count).map(|_| BoneMapEntry::read(br, game)).collect::<Result<_>>()?,
            anim_bone_entries: (0..anim_bone_count).map(|_| AnimBoneEntry::read(br)).collect::<Result<_>>()?,
            ragdoll_bone_entries: (0..ragdoll_bone_count)
                .map(|_| RagdollBoneEntry::read(br, game))
                .collect::<Result<_>>()?,
        })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        if self.game == GameType::Des {
            return self.write_des(bw);
        }
        bw.big_endian = self.big_endian;
        // 0x1000000 in big-endian is a little-endian 1, so what this writes for a big-endian file can't be read again.
        // SoulsFormats does the same
        bw.write_i32(self.version);
        bw.write_i16(0);
        bw.write_u16(count16(&self.bone_map_entries));
        bw.write_u16(count16(&self.anim_bone_entries));
        bw.write_u16(count16(&self.ragdoll_bone_entries));
        bw.write_u32(self.unk_c);
        bw.write_i32s(&[0; 4]);

        for entry in &self.bone_map_entries {
            entry.write(bw, self.game);
        }
        for entry in &self.anim_bone_entries {
            bw.write_i16(entry.skeleton_param_id);
            bw.write_bytes(&[entry.unk2, 0, 0, 0, 0, 0]);
        }
        for entry in &self.ragdoll_bone_entries {
            entry.write(bw, self.game);
        }
        Ok(())
    }
}

impl Hkxpwv {
    fn read_des(br: &mut Reader) -> Result<Self> {
        br.big_endian = true;
        br.set_position(4);
        br.assert_i16(&[0])?;
        br.assert_i16(&[0x20])?;
        let entry_count = br.read_u16()?;
        let des_unk0a = br.read_u16()?;
        let mut des_group_counts = [0; 6];
        for count in &mut des_group_counts {
            *count = br.read_u16()?;
        }
        assert_zeros(br, 2)?;

        let sum: u32 = des_group_counts.iter().copied().map(u32::from).sum();
        if sum != u32::from(entry_count) || br.length() != 0x20 + i64::from(entry_count) * 4 {
            return Err(wrong_size());
        }
        let game = GameType::Des;
        let bone_map_entries = (0..entry_count).map(|_| BoneMapEntry::read(br, game)).collect::<Result<_>>()?;
        Ok(Self { game, big_endian: true, des_unk0a, des_group_counts, bone_map_entries, ..Self::default() })
    }

    fn write_des(&self, bw: &mut Writer) -> Result<()> {
        let sum: usize = self.des_group_counts.iter().copied().map(usize::from).sum();
        if sum != self.bone_map_entries.len() {
            return Err(Error::invalid_operation(format!(
                "The Demon's Souls HKXPWV groups hold {sum} entries, but there are {}.",
                self.bone_map_entries.len()
            )));
        }
        bw.big_endian = true;
        bw.write_i32(0);
        bw.write_i16s(&[0, 0x20]);
        bw.write_u16s(&[count16(&self.bone_map_entries), self.des_unk0a]);
        bw.write_u16s(&self.des_group_counts);
        bw.write_i32s(&[0, 0]);
        for entry in &self.bone_map_entries {
            entry.write(bw, self.game);
        }
        Ok(())
    }
}

impl BoneMapEntry {
    fn read(br: &mut Reader, game: GameType) -> Result<Self> {
        Ok(if game == GameType::Bb {
            Self { unknown_value_a: br.read_i32()?, unknown_value_b: br.read_i32()? }
        } else {
            Self { unknown_value_a: br.read_i16()?.into(), unknown_value_b: br.read_i16()?.into() }
        })
    }

    fn write(&self, bw: &mut Writer, game: GameType) {
        if game == GameType::Bb {
            bw.write_i32s(&[self.unknown_value_a, self.unknown_value_b]);
        } else {
            bw.write_i16s(&[self.unknown_value_a as i16, self.unknown_value_b as i16]);
        }
    }
}

impl AnimBoneEntry {
    fn read(br: &mut Reader) -> Result<Self> {
        let entry = Self { skeleton_param_id: br.read_i16()?, unk2: br.read_u8()? };
        for _ in 0..5 {
            br.assert_u8(&[0])?;
        }
        Ok(entry)
    }
}

impl RagdollBoneEntry {
    fn read(br: &mut Reader, game: GameType) -> Result<Self> {
        let is_bb = game == GameType::Bb;
        let mut entry = Self {
            ragdoll_param_id: if is_bb { br.read_i32()? } else { br.read_i16()?.into() },
            damage_anim_id: br.read_i16()?,
            npc_part_group_index: br.read_u8()?,
            unknown: br.read_u8()?,
            ..Self::default()
        };
        if is_bb {
            entry.unknown_bb = br.read_i8()?;
            for _ in 0..3 {
                br.assert_u8(&[0])?;
            }
            br.assert_i32(&[0])?;
        } else {
            br.assert_u8(&[0])?;
            entry.unk_db = br.read_u8()?;
            if game == GameType::Ds3 {
                entry.unk0c = br.read_i32()?;
                entry.unk10 = br.read_i32()?;
            }
        }
        Ok(entry)
    }

    fn write(&self, bw: &mut Writer, game: GameType) {
        let is_bb = game == GameType::Bb;
        if is_bb {
            bw.write_i32(self.ragdoll_param_id);
        } else {
            bw.write_i16(self.ragdoll_param_id as i16);
        }
        bw.write_i16(self.damage_anim_id);
        bw.write_bytes(&[self.npc_part_group_index, self.unknown]);
        if is_bb {
            bw.write_i8(self.unknown_bb);
            bw.write_bytes(&[0; 3]);
            bw.write_i32(0);
        } else {
            bw.write_bytes(&[0, self.unk_db]);
            if game == GameType::Ds3 {
                bw.write_i32s(&[self.unk0c, self.unk10]);
            }
        }
    }
}
