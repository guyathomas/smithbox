use super::parts::Part;
use crate::{Entry, ReadCx, WriteCx};
use sb_io::{Reader, Result, Writer};

/// The number of the entry among those of its kind, which `Other` doesn't have.
pub mod part {
    use super::*;

    pub fn read(_v: &mut Part, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        r.read_i32()?;
        Ok(())
    }

    pub fn write(v: &Part, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        w.write_i32(if v.kind().name == "Other" { 0 } else { cx.id });
        Ok(())
    }
}

/// What follows the texts. Short ones are padded to an odd size.
pub mod part_2 {
    use super::*;

    pub fn read(_v: &mut Part, _r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        Ok(())
    }

    pub fn write(_v: &Part, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        let length = w.position() - cx.position_of("desc").unwrap_or_default();
        if length <= 0x38 {
            w.write_pattern(0x3C - length as usize, 0x00);
            return Ok(());
        }
        w.pad(8)
    }
}

/// The flags, which are bits of one byte.
pub mod part_3 {
    use super::*;

    pub fn read(v: &mut Part, r: &mut Reader, _cx: &mut ReadCx) -> Result<()> {
        let bits = r.read_u8()?;
        let flags = [
            &mut v.point_light_shadow_source,
            &mut v.shadow_source,
            &mut v.shadow_dest,
            &mut v.is_shadow_only,
            &mut v.draw_by_reflect_cam,
            &mut v.draw_only_reflect_cam,
            &mut v.use_depth_bias_float,
            &mut v.disable_point_light_effect,
        ];
        for (i, flag) in flags.into_iter().enumerate() {
            *flag = bits >> i & 1 != 0;
        }
        Ok(())
    }

    pub fn write(v: &Part, w: &mut Writer, _cx: &mut WriteCx) -> Result<()> {
        let flags = [
            v.point_light_shadow_source,
            v.shadow_source,
            v.shadow_dest,
            v.is_shadow_only,
            v.draw_by_reflect_cam,
            v.draw_only_reflect_cam,
            v.use_depth_bias_float,
            v.disable_point_light_effect,
        ];
        w.write_u8(flags.iter().enumerate().fold(0, |bits, (i, &flag)| bits | u8::from(flag) << i));
        Ok(())
    }
}

pub fn part_label(v: &Part) -> String {
    let label = format!("{} {}", v.kind().name, v.name);
    if v.description.is_empty() {
        label
    } else {
        format!("{label} - {}", v.description)
    }
}
