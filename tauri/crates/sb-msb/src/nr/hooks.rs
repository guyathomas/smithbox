use crate::{ReadCx, WriteCx};
use sb_io::{Error, Reader, Result, Writer};

fn unexpected(label: &str, offset: i64) -> Error {
    Error::invalid_data(format!("Unexpected {label} {offset:#x}"))
}

pub mod team_fight_type_data {
    use super::super::events::TeamFight;
    use super::*;

    pub fn read(v: &mut TeamFight, _r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        v.version = cx.version;
        Ok(())
    }

    pub fn write(v: &TeamFight, _w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        // The version of the param decides, unless it is none
        if cx.version < 0 {
            cx.version = if v.version >= 0 { v.version } else { 78 };
        }
        Ok(())
    }
}

pub mod region {
    use super::super::regions::{Region, RegionData, Section};
    use super::*;
    use crate::file::Sections;

    pub fn read(v: &mut Region, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        let offset = cx.offset("type_data");
        // Files of older versions have none for these
        let optional = matches!(
            v.data,
            RegionData::RollingObjectOverride(_)
                | RegionData::FastTravelOverride(_)
                | RegionData::MapPlaceNameOverride(_)
        );
        if !r.ignore_asserts && v.has(Section::type_data) != (offset != 0) && !(optional && offset == 0) {
            return Err(unexpected("type_data", offset));
        }
        Ok(())
    }

    pub fn write(_v: &Region, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}

pub mod region_2 {
    use super::super::regions::Region;
    use super::*;

    pub fn read(_v: &mut Region, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        r.assert_i32(&[0])?;
        Ok(())
    }

    pub fn write(_v: &Region, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        w.write_i32(0);
        Ok(())
    }
}

pub mod region_3 {
    use super::super::regions::Region;
    use super::*;

    pub fn read(_v: &mut Region, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        for _ in 0..3 {
            r.assert_i32(&[0])?;
        }
        Ok(())
    }

    pub fn write(_v: &Region, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        for _ in 0..3 {
            w.write_i32(0);
        }
        w.pad(8)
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

/// Checked even if asserts are ignored.
fn check_enemy(offset70: i64, cx: &ReadCx) -> Result<()> {
    if offset70 != 0 {
        return Err(unexpected("offset70", offset70));
    }
    if cx.offset("offset78") == 0 {
        return Err(unexpected("offset78", 0));
    }
    Ok(())
}

pub mod enemy_type_data {
    use super::super::parts::Enemy;
    use super::*;

    pub fn read(v: &mut Enemy, _r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        check_enemy(v.offset70, cx)
    }

    pub fn write(_v: &Enemy, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}

pub mod dummy_enemy_type_data {
    use super::super::parts::DummyEnemy;
    use super::*;

    pub fn read(v: &mut DummyEnemy, _r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        check_enemy(v.offset70, cx)
    }

    pub fn write(_v: &DummyEnemy, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}

pub mod asset_type_data {
    use super::super::parts::Asset;
    use super::*;

    pub fn read(_v: &mut Asset, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        for (label, expected) in [("offset68", 0x88), ("offset70", 0xC8), ("offset78", 0x108), ("offset80", 0x148)] {
            let offset = cx.offset(label);
            if !r.ignore_asserts && offset != expected {
                return Err(unexpected(label, offset));
            }
        }
        Ok(())
    }

    pub fn write(_v: &Asset, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}
