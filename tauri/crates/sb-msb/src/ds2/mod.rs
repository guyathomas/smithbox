//! Dark Souls II, as it first came out and as Scholar of the First Sin.

pub mod events;
mod hooks;
pub mod models;
pub mod part_poses;
pub mod parts;
pub mod regions;

use crate::{check_end, msb, read_file_header, write_file_header, BoneNames, EmptyParam, Format, Param};
use events::Event;
use models::Model;
use part_poses::PartPose;
use parts::Part;
use regions::Region;
use sb_io::{Reader, Result, SoulsFile, Writer};

/// The version of the game a map is for (`MSBFormat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapFormat {
    /// The first version on PC, with 32-bit offsets and no file header.
    DarkSouls2Le,
    /// The first version on consoles, which is the same but big-endian.
    DarkSouls2Be,
    /// Scholar of the First Sin, with 64-bit offsets.
    #[default]
    DarkSouls2Scholar,
}

msb! {
    /// A map of Dark Souls II.
    pub struct MapFile: Format { fixed_versions: true, align_entries: true, last_name_wins: true, ..Format::DEFAULT }, also {
        format: MapFormat = MapFormat::default(),
    } => {
        models "Models": Param<Model> = Param::default(),
        events "Events": Param<Event> = Param::default(),
        regions "Regions": Param<Region> = Param::default(),
        routes: EmptyParam = EmptyParam::new(5, "ROUTE_PARAM_ST"),
        layers: EmptyParam = EmptyParam::new(5, "LAYER_PARAM_ST"),
        parts "Parts": Param<Part> = Param::default(),
        part_poses "PartPoses": Param<PartPose> = Param::default(),
        bone_names: BoneNames = BoneNames::new("MAPSTUDIO_BONE_NAME_STRING", true),
    }
}

impl MapFile {
    /// The byte order and the size of offsets.
    fn set_format(&self, w: &mut Writer) {
        w.big_endian = self.format == MapFormat::DarkSouls2Be;
        w.varint_long = self.format == MapFormat::DarkSouls2Scholar;
    }
}

impl SoulsFile for MapFile {
    /// Only recognizes Scholar of the First Sin, as in the C#: the others have nothing to tell them by.
    fn matches(r: &mut Reader) -> Result<bool> {
        r.big_endian = false;
        Ok(r.length() >= 0x14 && r.data().starts_with(b"MSB ") && r.get_i32(0x10)? == 5)
    }

    fn read_from(r: &mut Reader) -> Result<Self> {
        r.big_endian = false;
        r.varint_long = false;
        let format = if r.data().starts_with(b"MSB ") {
            read_file_header(r)?;
            MapFormat::DarkSouls2Scholar
        } else if r.get_u32(0)? == 5 {
            MapFormat::DarkSouls2Le
        } else {
            r.big_endian = true;
            MapFormat::DarkSouls2Be
        };
        let mut msb = Self { format, ..Self::default() };
        check_end(msb.read_params(r)?)?;
        Ok(msb)
    }

    fn write_to(&self, w: &mut Writer) -> Result<()> {
        self.set_format(w);
        if self.format == MapFormat::DarkSouls2Scholar {
            write_file_header(w);
        }
        self.write_params(w, false)?;
        Ok(())
    }
}
