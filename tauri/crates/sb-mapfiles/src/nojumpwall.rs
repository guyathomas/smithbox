use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// Lists the triangles of a Sekiro collision that can't be jumped off. Extension: .nojumpwall
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoJumpWall {
    /// The shape keys of triangles of the low collision with the same ID, in ascending order. See
    /// [`Triangle::shape_key`](crate::wall::Triangle::shape_key) for their layout.
    pub shape_keys: Vec<u32>,
}

impl SoulsFile for NoJumpWall {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0x20 && br.get_i32(0)? == 1 && br.get_i64(8)? == 0x10)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_i32(&[1])?;
        br.assert_i32(&[1])?;
        let list_offset = br.read_i64()?;

        br.set_position(list_offset);
        let keys_offset = br.read_i64()?;
        let count = br.read_i64()?;
        let count = usize::try_from(count).map_err(|_| Error::invalid_data(format!("Bad count: 0x{count:X}")))?;

        br.set_position(keys_offset);
        Ok(Self { shape_keys: br.read_u32s(count)? })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_i32s(&[1, 1]);
        bw.write_i64s(&[0x10, 0x20, self.shape_keys.len() as i64]);
        bw.write_u32s(&self.shape_keys);
        Ok(())
    }
}
