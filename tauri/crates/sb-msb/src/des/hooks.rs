use super::parts::Part;
use crate::{ReadCx, WriteCx};
use sb_io::{Reader, Result, Writer};

/// What follows the texts, which take at least 0x10 bytes.
pub mod part {
    use super::*;

    pub fn read(_v: &mut Part, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(_v: &Part, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        w.pad(4)?;
        let length = w.position() - cx.position_of("name").unwrap_or_default();
        w.write_pattern(usize::try_from(0x10 - length).unwrap_or_default(), 0x00);
        Ok(())
    }
}
