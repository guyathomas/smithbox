//! Demon's Souls.

pub mod events;
mod hooks;
pub mod models;
pub mod parts;
pub mod regions;
pub mod trees;

use crate::{check_end, msb, Encoding, Format, Param};
use events::Event;
use models::Model;
use parts::Part;
use regions::Region;
use sb_io::{Reader, Result, SoulsFile, Writer};
use trees::Tree;

msb! {
    /// A map of Demon's Souls.
    pub struct MapFile: Format { encoding: Encoding::Ascii, fixed_versions: true, ..Format::DEFAULT } => {
        models "Models": Param<Model> = Param::default(),
        events "Events": Param<Event> = Param::default(),
        regions "Regions": Param<Region> = Param::default(),
        parts "Parts": Param<Part> = Param::default(),
        trees "Trees": Param<Tree> = Param::default(),
    }
}

impl MapFile {
    /// The byte order and the size of offsets.
    fn set_format(&self, w: &mut Writer) {
        w.big_endian = true;
        w.varint_long = false;
    }
}

impl SoulsFile for MapFile {
    /// There is no magic number, but the first param has a name.
    fn matches(r: &mut Reader) -> Result<bool> {
        r.big_endian = true;
        let name = r.get_i32(4)?;
        Ok(r.get_ascii(name.into())? == "MODEL_PARAM_ST")
    }

    fn read_from(r: &mut Reader) -> Result<Self> {
        r.big_endian = true;
        r.varint_long = false;
        let mut msb = Self::default();
        check_end(msb.read_params(r)?)?;
        Ok(msb)
    }

    fn write_to(&self, w: &mut Writer) -> Result<()> {
        self.set_format(w);
        self.write_params(w, false)?;
        Ok(())
    }
}
