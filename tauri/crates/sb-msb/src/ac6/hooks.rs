use super::parts::{EnemyBase, EnemyUnkStruct70};
use super::regions::{Region, RegionData, Section};
use super::routes::Route;
use crate::file::{write_text, Layout, Sections};
use crate::{Encoding, Entry, ReadCx, WriteCx};
use sb_io::{Error, Reader, Result, Writer};

/// What `Region::type_offset` is for a region that had data in the file. For a new one it is 0, or else what `missing`
/// gives. The kind is part of both, as another kind may need data or have none.
fn read(v: &Region) -> i64 {
    1 + v.kind_index() as i64
}

fn missing(v: &Region) -> i64 {
    -1 - v.kind_index() as i64
}

/// What the C# has where the file has no data.
fn without_data(v: &Region) -> RegionData {
    let mut data = Region::new_of(v.kind_index()).data;
    match &mut data {
        RegionData::EnvMapEffectBox(region) => (region.transition_dist, region.priority) = (0.0, 0),
        RegionData::NavmeshCostControl(region) => region.navmesh_cost_control_unk_t00 = 0,
        _ => {}
    }
    data
}

/// Kinds whose data is empty have an offset only if they had one.
fn is_empty(v: &Region) -> bool {
    matches!(
        v.data,
        RegionData::WindPlacement(_)
            | RegionData::AiInformationSharing(_)
            | RegionData::NaviGeneration(_)
            | RegionData::TopdownView(_)
            | RegionData::JumpEdgeRestriction(_)
            | RegionData::Other(_)
    )
}

/// The C# writes the data only if the file had it, and so loses that of new regions.
fn has_data(v: &Region) -> bool {
    match v.type_offset {
        offset if offset == read(v) => true,
        offset if offset == missing(v) => v.data != without_data(v),
        _ => !is_empty(v),
    }
}

/// `HasTypeDataPadding`, which is `HasStruct98Padding` for all but garage cameras.
fn is_padded(v: &Region) -> bool {
    !matches!(
        v.data,
        RegionData::OperationalArea(_)
            | RegionData::WwiseEnvironmentSound(_)
            | RegionData::NavmeshCostControl(_)
            | RegionData::ArenaControl(_)
            | RegionData::ArenaAppearance(_)
    )
}

/// The data of the kind, which is read in `region_3`.
pub mod region {
    use super::*;

    pub fn read(_v: &mut Region, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(v: &Region, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        let number = v.kind().number;
        if number >= 28 || number == -1 {
            w.pad(8)?;
        }
        let other = matches!(v.data, RegionData::Other(_)) && !v.other_type_data.is_empty();
        let has_data = has_data(v) || other;
        cx.fill_offset(w, "type", has_data)?;
        if has_data {
            v.write_section(Section::type_data, w, cx)?;
        }
        if other {
            w.write_bytes(&v.other_type_data);
        }
        if is_padded(v) {
            w.pad(if cx.version >= 52 && matches!(v.data, RegionData::GarageCamera(_)) { 4 } else { 8 })?;
        }
        Ok(())
    }
}

pub mod region_2 {
    use super::*;

    pub fn read(_v: &mut Region, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(v: &Region, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        if is_padded(v) && !matches!(v.data, RegionData::GarageCamera(_)) {
            w.write_i32(0);
        }
        Ok(())
    }
}

pub mod region_3 {
    use super::*;

    pub fn read(v: &mut Region, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        let offset = cx.offset("type");
        if offset == 0 {
            // The C# has no list of regions then, and fails
            if matches!(v.data, RegionData::Sound(_)) {
                return Err(Error::invalid_data(format!("The sound \"{}\" has no data", v.name)));
            }
            v.type_offset = missing(v);
            v.data = without_data(v);
            return Ok(());
        }
        v.type_offset = super::read(v);
        let position = cx.start().checked_add(offset).filter(|&position| position >= 0);
        r.set_position(position.ok_or_else(|| Error::invalid_data(format!("Unexpected offset type {offset:#X}")))?);
        v.read_section(Section::type_data, r, cx)?;
        // Everything up to what follows
        let size = cx.offset("struct98").saturating_sub(offset);
        if matches!(v.data, RegionData::Other(_)) && offset > 0 && size > 0 {
            v.other_type_data = r.read_bytes(size as usize)?.to_vec();
        }
        Ok(())
    }

    pub fn write(_v: &Region, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}

/// The name, which the C# reads but forgets.
pub mod route {
    use super::*;

    pub fn read(v: &mut Route, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        r.set_position(cx.start().checked_add(cx.offset("name")).unwrap_or(-1));
        v.name = cx.text(r, Encoding::Utf16)?;
        Ok(())
    }

    pub fn write(v: &Route, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        cx.fill_offset(w, "name", true)?;
        write_text(w, Encoding::Utf16, &v.name);
        w.pad(8)
    }
}

/// The first of the two structs, which an enemy can lack.
pub mod enemy_base_type_data {
    use super::*;

    pub fn read(_v: &mut EnemyBase, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(v: &EnemyBase, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        cx.fill_offset(w, "unk_enemy70", v.unk_enemy_struct70.is_some())?;
        v.unk_enemy_struct70.as_ref().map_or(Ok(()), |data| data.write(w, cx))
    }
}

pub mod enemy_base_type_data_2 {
    use super::*;

    pub fn read(v: &mut EnemyBase, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        let offset = cx.offset("unk_enemy70");
        v.unk_enemy_struct70 = None;
        if offset != 0 {
            r.set_position(cx.start().checked_add(offset).unwrap_or(-1));
            let mut data = EnemyUnkStruct70::default();
            data.read(r, cx)?;
            v.unk_enemy_struct70 = Some(data);
        }
        Ok(())
    }

    pub fn write(_v: &EnemyBase, _w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        Ok(())
    }
}
