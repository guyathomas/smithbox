use super::regions::{EnvironmentMapPoint, Region, RegionData, Section};
use crate::file::Sections;
use crate::{Entry, ReadCx, WriteCx};
use sb_io::{Error, Reader, Result, Writer};

/// Whether an entry has data of its kind (`TypeDataPresence`).
#[derive(PartialEq)]
enum Presence {
    Never,
    Sometimes,
    Always,
    /// It is there, but its offset is 0.
    AlwaysNull,
}

fn presence(region: &Region) -> Presence {
    match region.data {
        RegionData::EnvironmentMapPoint(_) => Presence::Sometimes,
        RegionData::MufflingBox(_) | RegionData::MufflingPortal(_) => Presence::AlwaysNull,
        _ if region.has(Section::type_data) => Presence::Always,
        _ => Presence::Never,
    }
}

fn has_data(region: &Region) -> bool {
    match &region.data {
        RegionData::EnvironmentMapPoint(point) => point.save_type_data,
        _ => region.has(Section::type_data),
    }
}

fn unexpected(v: &Region, offset: i64) -> Error {
    Error::invalid_data(format!("Unexpected offset type_data {offset:#X} of a {}", v.kind().name))
}

/// Checks the offset of the data of the kind.
pub mod region {
    use super::*;

    pub fn read(v: &mut Region, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        let offset = cx.offset("type_data");
        let wrong = match presence(v) {
            Presence::Never | Presence::AlwaysNull => offset != 0,
            Presence::Always => offset == 0,
            Presence::Sometimes => false,
        };
        if wrong && !r.ignore_asserts {
            return Err(unexpected(v, offset));
        }
        Ok(())
    }

    pub fn write(_v: &Region, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}

/// Reads the data of the kind, which follows the base data if it has no offset.
pub mod region_2 {
    use super::*;

    pub fn read(v: &mut Region, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        let offset = cx.offset("type_data");
        if offset != 0 {
            if presence(v) == Presence::Never {
                return Err(unexpected(v, offset));
            }
            r.set_position(cx.start().checked_add(offset).unwrap_or(-1));
        } else if presence(v) != Presence::AlwaysNull {
            return without_data(v, cx);
        }
        v.read_section(Section::type_data, r, cx)
    }

    /// Everything is 0 where the data is missing, not as in a new entry.
    fn without_data(v: &mut Region, cx: &mut ReadCx) -> Result<()> {
        if matches!(v.data, RegionData::Sound(_)) {
            return Err(unexpected(v, 0));
        }
        let mut zeroes = Reader::new(false, &[0; 0x100]);
        zeroes.ignore_asserts = true;
        v.read_section(Section::type_data, &mut zeroes, cx)?;
        if let RegionData::EnvironmentMapPoint(point) = &mut v.data {
            point.save_type_data = false;
        }
        Ok(())
    }

    pub fn write(_v: &Region, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}

pub mod region_3 {
    use super::*;

    pub fn read(_v: &mut Region, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(v: &Region, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        cx.fill_offset(w, "type_data", has_data(v) && presence(v) != Presence::AlwaysNull)
    }
}

pub mod region_4 {
    use super::*;

    pub fn read(_v: &mut Region, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(v: &Region, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        if has_data(v) {
            v.write_section(Section::type_data, w, cx)?;
        }
        Ok(())
    }
}

pub mod environment_map_point_type_data {
    use super::*;

    pub fn read(v: &mut EnvironmentMapPoint, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        v.save_type_data = true;
        Ok(())
    }

    pub fn write(_v: &EnvironmentMapPoint, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}

/// What follows the path to the SIB file.
pub mod part {
    use super::super::parts::Part;
    use super::*;

    pub fn read(_v: &mut Part, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(v: &Part, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        // Not for a new part, which has no path
        if v.sib_path.as_deref() == Some("") {
            w.write_pattern(0x24, 0x00);
        }
        w.pad(8)
    }
}
