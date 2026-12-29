//! Map piece port, texture transfer and cross-map parts.
mod copy;
mod model;
mod parts;
mod piece;
mod profile;
pub mod rename;
mod scan;
mod textures;

pub(crate) use copy::DirtyBinder;
pub(crate) use parts::{placement, pull, transfer_options};
pub(crate) use piece::{assets as map_pieces, folder as asset_map, path as piece_path, register_piece};
pub(crate) use profile::{binder as texture_binder, key as texture_key, stem, textures as copies_textures, Piece};
use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.query("map/transfer/files", piece::files);
    r.query("map/transfer/plan", piece::plan);
    r.task("map/transfer/piece", piece::write);
    r.query("map/transfer/parts", parts::page);
    r.query("map/transfer/preview", parts::plan);
    r.task("map/transfer/duplicate", parts::transfer);
    r.task("map/transfer/scan", textures::scan);
    r.query("map/transfer/dirty", copy::dirty);
    r.task("map/transfer/copy", copy::copy);
}
