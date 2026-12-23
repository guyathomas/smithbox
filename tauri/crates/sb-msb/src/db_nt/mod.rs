//! The Duskbloods, as of its network test.

pub mod events;
mod hooks;
pub mod models;
pub mod parts;
pub mod regions;
pub mod routes;

use crate::{msb, read_file_header, write_file_header, EmptyParam, Format, Param};
use events::Event;
use models::Model;
use parts::Part;
use regions::Region;
use routes::Route;
use sb_io::{Reader, Result, SoulsFile, Writer};

msb! {
    /// A map of The Duskbloods.
    pub struct MapFile: Format::DEFAULT => {
        models "Models": Param<Model> = Param::default(),
        events "Events": Param<Event> = Param::default(),
        regions "Regions": Param<Region> = Param::default(),
        routes "Routes": Param<Route> = Param::default(),
        layers "Layers": EmptyParam = EmptyParam::new(66, "LAYER_PARAM_ST"),
        parts "Parts": Param<Part> = Param::default(),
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
        // The C# doesn't check that nothing follows the last param
        msb.read_params(r)?;
        Ok(msb)
    }

    fn write_to(&self, w: &mut Writer) -> Result<()> {
        self.set_format(w);
        write_file_header(w);
        self.write_params(w, false)?;
        Ok(())
    }
}
