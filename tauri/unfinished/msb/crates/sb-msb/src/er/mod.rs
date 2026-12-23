//! Elden Ring.

pub mod events;
pub mod models;
pub mod parts;
pub mod regions;
pub mod routes;

use crate::{msb, EmptyParam, Format, Param};
use events::Event;
use models::Model;
use parts::Part;
use regions::Region;
use routes::Route;
use sb_io::{Error, Reader, Result, SoulsFile, Writer};

msb! {
    /// A map of Elden Ring.
    pub struct MapFile: Format::DEFAULT => {
        models "Models": Param<Model> = Param::default(),
        events "Events": Param<Event> = Param::default(),
        regions "Regions": Param<Region> = Param::default(),
        routes "Routes": Param<Route> = Param::default(),
        layers "Layers": EmptyParam = EmptyParam::new(0x23, "LAYER_PARAM_ST"),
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
        r.big_endian = false;
        r.varint_long = true;
        r.assert_ascii(&["MSB "])?;
        r.assert_i32(&[1])?;
        r.assert_i32(&[0x10])?;
        r.assert_bool(false)?;
        r.assert_bool(false)?;
        r.assert_u8(&[1])?;
        r.assert_u8(&[0xFF])?;

        let mut msb = Self::default();
        if msb.read_params(r)? != 0 {
            return Err(Error::invalid_data("The next param offset of the final param should be 0, but it wasn't."));
        }
        Ok(msb)
    }

    fn write_to(&self, w: &mut Writer) -> Result<()> {
        self.set_format(w);
        w.write_ascii("MSB ", false);
        w.write_i32(1);
        w.write_i32(0x10);
        w.write_bool(false);
        w.write_bool(false);
        w.write_u8(1);
        w.write_u8(0xFF);
        self.write_params(w, false)?;
        Ok(())
    }
}
