//! FFX: an effect of Demon's Souls or Dark Souls 2. Extension: .ffx
//!
//! The file is a stream of nested objects. Each starts with the number of its class, whose names are listed at the
//! start of the file, and a class version. DS2 objects also have their length.

mod classes;
mod effect;
mod evaluatable;
mod param;
mod schema;

pub(crate) use classes::{count, stored_count};
use classes::{Class, ClassTable};
pub use effect::{Action, FxEffect, ParamList, ResourceSet, State, StateMap, Trigger, Variant};
pub use evaluatable::{BinaryOperator, Evaluatable, EvaluatableBody};
pub use param::{
    ConstantValue, Param, ParamBody, PrimitiveColor, TickColor, TickColor3, TickFloat, TickFloat3, TickInt,
    DES_BODY_TYPES,
};
pub use schema::{
    ActionDef, ActionLayout, ActionView, EnumDef, EnumMemberDef, FfxGame, FfxSchema, LayoutVariant, ParamDef, Slots,
    ValueTypeDef,
};

use sb_io::{Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// How deep params, conditions and effects can be nested. Far more than an effect uses, and little enough for a stack of
/// 1 MB, which the main thread has on Windows, even without optimizations.
pub const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StreamFormat {
    /// DS2 and DS2S: "DLsE" 1.3, objects have a length.
    #[default]
    DS2,
    /// "DLSE" 2.1, without lengths and with older class versions.
    DES,
}

/// Every object keeps the class version it was read with. One without a version is new, and is written with the one
/// the format uses: its last, for DES.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FfxDlse {
    pub format: StreamFormat,
    pub effect: FxEffect,
}

impl SoulsFile for FfxDlse {
    /// Also true for a Demon's Souls ESD, which has the same magic.
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(matches!(br.get_ascii_len(0, 4)?.as_str(), "DLsE" | "DLSE"))
    }

    /// Anything after the effect is ignored.
    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        let format = match br.assert_ascii(&["DLsE", "DLSE"])?.as_str() {
            "DLSE" => StreamFormat::DES,
            _ => StreamFormat::DS2,
        };
        match format {
            StreamFormat::DS2 => {
                br.assert_u8(&[1])?;
                br.assert_u8(&[3])?;
                br.assert_u8(&[0])?;
                br.assert_u8(&[0])?;
                br.assert_i32(&[0])?;
                br.assert_i32(&[0])?;
                br.assert_u8(&[0])?;
                br.assert_i32(&[1])?;
            }
            StreamFormat::DES => {
                br.assert_i16(&[2])?;
                br.assert_i16(&[1])?;
            }
        }
        let mut classes = ClassTable::read(br, format)?;
        Ok(Self { format, effect: FxEffect::read(br, &mut classes)? })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let mut classes = ClassTable::new(self.format);
        self.effect.add_classes(&mut classes)?;

        bw.big_endian = false;
        match self.format {
            StreamFormat::DS2 => {
                bw.write_ascii("DLsE", false);
                bw.write_bytes(&[1, 3, 0, 0]);
                bw.write_i32(0);
                bw.write_i32(0);
                bw.write_u8(0);
                bw.write_i32(1);
            }
            StreamFormat::DES => {
                bw.write_ascii("DLSE", false);
                bw.write_i16(2);
                bw.write_i16(1);
            }
        }
        classes.write(bw);
        self.effect.write(bw, &classes)
    }
}
