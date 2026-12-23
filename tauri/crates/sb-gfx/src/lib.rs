//! Scaleform GFx movies: SWF files with extension tags, which hold FromSoftware's menus and HUDs from DS3 on.

mod gfx;
mod records;
mod shapes;
mod swf;
mod tags;
mod zlib;

pub use gfx::{AllTags, Gfx};
pub use records::{ColorTransform, Filter, FilterType, Matrix, Rect, TWIPS_PER_PIXEL};
pub use shapes::{FillKind, ShapeFill};
pub use tags::{
    DefineEditText, DefineExternalImage2, DefineShape, DefineSprite, EditTextLayout, FrameLabel, PlaceObject,
    RemoveObject2, Tag, TagBody, TagCode, TextAlign,
};
