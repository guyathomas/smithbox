use crate::{ReadCx, WriteCx};
use sb_io::{Error, Reader, Result, Writer};

fn unexpected(label: &str, offset: i64) -> Error {
    Error::invalid_data(format!("Unexpected {label} {offset:#x}"))
}

/// The C# reads assets without what these offsets lead to, so it can't write them. It would write it right behind them.
pub mod asset_type_data {
    use super::super::parts::Asset;
    use super::*;
    use crate::file::Layout;

    const OFFSETS: [(&str, i64); 4] =
        [("offset68", 0xA0), ("offset70", 0xE0), ("offset78", 0x120), ("offset80", 0x160)];

    fn read_struct<T: Layout + Default>(label: &str, r: &mut Reader, cx: &mut ReadCx) -> Result<Option<T>> {
        r.set_position(cx.start() + cx.offset(label));
        let mut value = T::default();
        value.read(r, cx)?;
        Ok(Some(value))
    }

    fn write_struct(value: &Option<impl Layout>, label: &'static str, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        let Some(value) = value else {
            return Err(Error::invalid_operation("An asset lacks part of its data"));
        };
        cx.fill_offset(w, label, true)?;
        value.write(w, cx)
    }

    /// Where the offsets themselves are.
    const START: i64 = 0x80;
    /// The size of all that is known.
    const SIZE: usize = 0x1A0 - START as usize;

    pub fn read(v: &mut Asset, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        // No real file was seen with these, so anything else is kept as it is
        r.set_position(cx.start() + START);
        let rest = cx.rest(r)?;
        if rest.len() != SIZE || OFFSETS.iter().any(|&(label, offset)| cx.offset(label) != offset) {
            v.rest = rest;
            return Ok(());
        }
        v.inner_struct68 = read_struct("offset68", r, cx)?;
        v.inner_struct70 = read_struct("offset70", r, cx)?;
        v.inner_struct78 = read_struct("offset78", r, cx)?;
        v.inner_struct80 = read_struct("offset80", r, cx)?;
        Ok(())
    }

    pub fn write(v: &Asset, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        if let Some((offsets, data)) = v.rest.split_at_checked(OFFSETS.len() * 8) {
            for ((label, _), offset) in OFFSETS.into_iter().zip(offsets.as_chunks().0) {
                let offset = i64::from_le_bytes(*offset);
                // Something else may have moved there
                if offset != 0 && !(OFFSETS[0].1..START + v.rest.len() as i64).contains(&offset) {
                    let problem =
                        "The map has an asset whose data isn't laid out in a known way, so it can't be written";
                    return Err(Error::invalid_operation(problem));
                }
                cx.fill_offset_value(w, label, offset)?;
            }
            w.write_bytes(data);
            return Ok(());
        }
        write_struct(&v.inner_struct68, "offset68", w, cx)?;
        write_struct(&v.inner_struct70, "offset70", w, cx)?;
        write_struct(&v.inner_struct78, "offset78", w, cx)?;
        write_struct(&v.inner_struct80, "offset80", w, cx)
    }
}

/// The offset of the struct 98 of Nightreign, which these files don't have.
pub mod region {
    use super::super::regions::Region;
    use super::*;

    pub fn read(_v: &mut Region, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        // The C# would drop what it leads to
        match r.read_i64()? {
            offset if offset != 0 && !r.ignore_asserts => Err(unexpected("struct98", offset)),
            _ => Ok(()),
        }
    }

    pub fn write(_v: &Region, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        w.write_i64(0);
        Ok(())
    }
}

pub mod route {
    use super::super::routes::Route;
    use super::*;

    pub fn read(_v: &mut Route, _r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        if cx.offset("name") == 0 {
            Err(unexpected("name", 0))
        } else {
            Ok(())
        }
    }

    pub fn write(_v: &Route, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}
