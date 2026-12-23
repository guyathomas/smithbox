//! Dark Souls III.

pub mod events;
mod hooks;
pub mod layers;
pub mod models;
pub mod parts;
pub mod parts_poses;
pub mod regions;
pub mod routes;

use crate::{check_end, msb, read_file_header, write_file_header, BoneNames, Format, Param};
use events::Event;
use layers::Layer;
use models::Model;
use parts::Part;
use parts_poses::PartsPose;
use regions::Region;
use routes::Route;
use sb_io::{Reader, Result, SoulsFile, Writer};

msb! {
    /// A map of Dark Souls III.
    pub struct MapFile: Format { fixed_versions: true, ..Format::DEFAULT } => {
        models "Models": Param<Model> = Param::default(),
        events "Events": Param<Event> = Param::default(),
        regions "Regions": Param<Region> = Param::default(),
        routes "Routes": Param<Route> = Param::default(),
        layers "Layers": Param<Layer> = Param::default(),
        parts "Parts": Param<Part> = Param::default(),
        parts_poses "PartsPoses": Param<PartsPose> = Param::default(),
        /// The C# leaves the ` {2}` of a duplicate name in the file, which then is another bone.
        bone_names: BoneNames = BoneNames::new("MAPSTUDIO_BONE_NAME_STRING", true),
    }
}

impl MapFile {
    /// The byte order and the size of offsets.
    fn set_format(&self, w: &mut Writer) {
        w.big_endian = false;
        w.varint_long = true;
    }
}

impl SoulsFile for MapFile {
    fn matches(r: &mut Reader) -> Result<bool> {
        Ok(r.data().starts_with(b"MSB "))
    }

    fn read_from(r: &mut Reader) -> Result<Self> {
        read_file_header(r)?;
        let mut msb = Self::default();
        check_end(msb.read_params(r)?)?;
        Ok(msb)
    }

    fn write_to(&self, w: &mut Writer) -> Result<()> {
        self.set_format(w);
        write_file_header(w);
        self.write_params(w, false)?;
        Ok(())
    }
}
