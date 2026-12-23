use crate::util::{assert_zeros, count, pos32};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// Skeletons of a model, since Sekiro.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkeletonSet {
    /// The standard skeleton of the model.
    pub base_skeleton: Vec<SkeletonBone>,
    /// All skeletons, including the bones of cloth and such.
    pub all_skeletons: Vec<SkeletonBone>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkeletonBone {
    /// Index in the same skeleton of this bone's parent, or -1 for none; the other indices likewise.
    pub parent_index: i16,
    pub first_child_index: i16,
    pub next_sibling_index: i16,
    pub previous_sibling_index: i16,
    /// Index of the bone's node in the FLVER.
    pub node_index: i32,
}

/// Of the first node, and beside no other bone.
impl Default for SkeletonBone {
    fn default() -> Self {
        Self::new(0)
    }
}

impl SkeletonBone {
    pub fn new(node_index: i32) -> Self {
        Self { parent_index: -1, first_child_index: -1, next_sibling_index: -1, previous_sibling_index: -1, node_index }
    }

    fn read(br: &mut Reader) -> Result<Self> {
        let bone = Self {
            parent_index: br.read_i16()?,
            first_child_index: br.read_i16()?,
            next_sibling_index: br.read_i16()?,
            previous_sibling_index: br.read_i16()?,
            node_index: br.read_i32()?,
        };
        br.assert_i32(&[0])?;
        Ok(bone)
    }

    fn write(&self, bw: &mut Writer) {
        bw.write_i16s(&[
            self.parent_index,
            self.first_child_index,
            self.next_sibling_index,
            self.previous_sibling_index,
        ]);
        bw.write_i32s(&[self.node_index, 0]);
    }
}

impl SkeletonSet {
    pub(super) fn read(br: &mut Reader) -> Result<Self> {
        let base_count = count(br.read_i16()?.into())?;
        let all_count = count(br.read_i16()?.into())?;
        let base_offset = br.read_u32()?;
        let all_offset = br.read_u32()?;
        assert_zeros(br, 5)?;
        let mut read = |offset: u32, count: usize| {
            br.at(offset.into(), |br| (0..count).map(|_| SkeletonBone::read(br)).collect::<Result<Vec<_>>>())
        };
        Ok(Self { base_skeleton: read(base_offset, base_count)?, all_skeletons: read(all_offset, all_count)? })
    }

    pub(super) fn write(&self, bw: &mut Writer) -> Result<()> {
        for skeleton in [&self.base_skeleton, &self.all_skeletons] {
            let count = i16::try_from(skeleton.len());
            bw.write_i16(count.map_err(|_| Error::invalid_operation("A skeleton has too many bones"))?);
        }
        bw.reserve_u32("BaseSkeletonOffset")?;
        bw.reserve_u32("ControlSkeletonOffset")?;
        bw.write_i32s(&[0; 5]);

        for (name, skeleton) in
            [("BaseSkeletonOffset", &self.base_skeleton), ("ControlSkeletonOffset", &self.all_skeletons)]
        {
            let position = pos32(bw)?;
            bw.fill_u32(name, position as u32)?;
            skeleton.iter().for_each(|bone| bone.write(bw));
        }
        Ok(())
    }
}
