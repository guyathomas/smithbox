use super::events::Shadow;
use super::parts::Part;
use crate::{ReadCx, WriteCx};
use sb_io::{Reader, Result, Writer};

/// The light of a shadow. The C# reads it, but writes 0.
pub mod shadow_type_data {
    use super::*;

    pub fn read(v: &mut Shadow, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        v.light_id = r.read_u8()?;
        for _ in 0..3 {
            r.assert_u8(&[0])?;
        }
        Ok(())
    }

    pub fn write(v: &Shadow, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        w.write_u8(v.light_id);
        w.write_pattern(3, 0x00);
        Ok(())
    }
}

/// The same.
pub mod shadow_type_data_2 {
    use super::*;

    pub fn read(v: &mut Shadow, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        v.parsed_depth_offset = r.read_f32()?;
        Ok(())
    }

    pub fn write(v: &Shadow, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        w.write_f32(v.parsed_depth_offset);
        Ok(())
    }
}

/// The name has a smallest size.
pub mod part {
    use super::*;

    pub fn read(_v: &mut Part, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(_v: &Part, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        let size = w.position() - cx.position_of("name").unwrap_or_default();
        let smallest = if w.varint_long { 0x20 } else { 0x2C };
        if size < smallest {
            w.write_pattern((smallest - size) as usize, 0x00);
        }
        w.pad(w.varint_size())
    }
}
