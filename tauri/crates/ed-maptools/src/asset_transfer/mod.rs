//! Brings map pieces, objects and textures of one map into another. Package `maptools-asset-transfer`
//! (tauri/docs/packages/maptools-asset-transfer.md).

mod apply;
pub mod names;
mod parts;
mod pieces;
mod port;
mod rename;
mod scan;
mod textures;

pub use apply::{copy, Copied, TextureRequest};
pub use port::{plan, source_path, with_number, write, NewPiece, Plan};
pub use rename::{rename, replace_stem, NewNames};
pub use scan::{binders_of, scan, MissingTexture, Model, ScanInput, TextureScan, UnknownTexture};

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    parts::register(r);
    pieces::register(r);
    textures::register(r);
}
