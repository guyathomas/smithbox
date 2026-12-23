use crate::file::{Layout, ReadCx, WriteCx};
use crate::ParamId;
use sb_fields::{any_of, fields};
use sb_io::{Error, Reader, Result, Writer};

any_of! {
    /// The volume of a region.
    #[derive(Debug, Clone, PartialEq)]
    pub enum Shape as "SoulsFormats.MSB+Shape" {
        Point as "SoulsFormats.MSB+Shape+Point" {},
        /// Flat and horizontal.
        Circle as "SoulsFormats.MSB+Shape+Circle" { radius "Radius": f32 = 1.0 },
        Sphere as "SoulsFormats.MSB+Shape+Sphere" { radius "Radius": f32 = 1.0 },
        /// Its position is the middle of its base.
        Cylinder as "SoulsFormats.MSB+Shape+Cylinder" { radius "Radius": f32 = 1.0, height "Height": f32 = 1.0 },
        /// Flat and horizontal.
        Rectangle as "SoulsFormats.MSB+Shape+Rectangle" { width "Width": f32 = 1.0, depth "Depth": f32 = 1.0 },
        /// Its position is the middle of its base.
        Box as "SoulsFormats.MSB+Shape+Box" {
            width "Width": f32 = 1.0,
            depth "Depth": f32 = 1.0,
            height "Height": f32 = 1.0,
        },
        /// Made of other regions.
        Composite as "SoulsFormats.MSB+Shape+Composite" {
            children "Children" (private_set): [ShapeChild; 8] = Default::default(),
        },
    }
}

/// A region that a composite shape consists of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeChild {
    pub region_name: Option<String>,
    pub unk_shape_subtract_type: i32,
}

fields! {
    ShapeChild as "SoulsFormats.MSB+Shape+Composite+Child" {
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.IMsbRegion")],
        unk_shape_subtract_type "unkShapeSubtractType",
    }
}

const NAMES: [&str; 7] = ["Point", "Circle", "Sphere", "Cylinder", "Rectangle", "Box", "Composite"];

impl Default for Shape {
    fn default() -> Self {
        Self::Point {}
    }
}

impl Shape {
    /// The number of the shape in the file.
    pub fn number(&self) -> u32 {
        match self {
            Self::Point {} => 0,
            Self::Circle { .. } => 1,
            Self::Sphere { .. } => 2,
            Self::Cylinder { .. } => 3,
            Self::Rectangle { .. } => 4,
            Self::Box { .. } => 5,
            Self::Composite { .. } => 6,
        }
    }

    /// A new shape.
    pub fn from_number(number: u32) -> Option<Self> {
        let name = NAMES.get(usize::try_from(number).ok()?)?;
        Self::from_type_name(&format!("SoulsFormats.MSB+Shape+{name}"))
    }

    pub fn name(&self) -> &'static str {
        NAMES[self.number() as usize]
    }

    /// A point has nothing but its number.
    pub fn has_data(&self) -> bool {
        !matches!(self, Self::Point {})
    }

    /// A new shape of the kind that is next in the file.
    pub fn read_kind(number: u32) -> Result<Self> {
        Self::from_number(number).ok_or_else(|| Error::invalid_data(format!("Unknown shape {number}")))
    }

    /// For games that have no composite shapes.
    #[doc(hidden)]
    pub fn refuse_composite(&self) -> Result<()> {
        match self {
            Self::Composite { .. } => Err(Error::invalid_data("This game has no composite shapes")),
            _ => Ok(()),
        }
    }

    fn sizes(&mut self) -> Vec<&mut f32> {
        match self {
            Self::Point {} | Self::Composite { .. } => vec![],
            Self::Circle { radius } | Self::Sphere { radius } => vec![radius],
            Self::Cylinder { radius, height } => vec![radius, height],
            Self::Rectangle { width, depth } => vec![width, depth],
            Self::Box { width, depth, height } => vec![width, depth, height],
        }
    }
}

impl Layout for Shape {
    fn read(&mut self, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        if let Self::Composite { children } = self {
            return children.read(r, cx);
        }
        for size in self.sizes() {
            *size = r.read_f32()?;
        }
        Ok(())
    }

    fn write(&self, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        if let Self::Composite { children } = self {
            return children.write(w, cx);
        }
        for size in self.clone().sizes() {
            w.write_f32(*size);
        }
        Ok(())
    }
}

impl Layout for ShapeChild {
    fn read(&mut self, r: &mut Reader, cx: &mut ReadCx) -> Result<()> {
        let index = r.read_i32()?;
        self.region_name = cx.name_at(ParamId::Regions, None, index)?;
        self.unk_shape_subtract_type = r.read_i32()?;
        Ok(())
    }

    fn write(&self, w: &mut Writer, cx: &mut WriteCx) -> Result<()> {
        w.write_i32(cx.index_of(ParamId::Regions, None, self.region_name.as_deref()));
        w.write_i32(self.unk_shape_subtract_type);
        Ok(())
    }
}
