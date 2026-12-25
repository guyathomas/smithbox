//! Textures: what the Texture Viewer and everything that imports, previews or patches a texture needs.

mod block;
mod compress;
mod convert;
pub mod dds;
mod encode;
mod error;
mod files;
mod format;
mod image;
mod info;
mod patch;
mod resample;
mod resize;
mod shown;
mod targa;
mod tiff;

pub use compress::{compress, decompress};
pub use convert::convert;
pub use encode::{encode, encode_image, with_game_four_cc, EncodeRequest, EncodedTexture};
pub use error::{CodecError, Result, TextureError};
pub use files::{
    decode_dds, decode_image_file, export, image_file_size, is_image_file, write_image_file, ExportFormat,
    IMAGE_EXTENSIONS,
};
pub use format::{bits_per_pixel, compute_pitch, full_mip_chain, is_compressed, is_srgb, make_srgb, Pitch};
pub use image::{Image, MAX_SIZE};
pub use info::{format_label, get_dds_bytes, get_info, is_editable, suggest_format_byte, TextureInfo, CHOICES};
pub use patch::{grow, patch, CellImage, CellPatch};
pub use resize::{generate_mipmaps, resize};
pub use shown::{part_to_rgba8, thumbnail, to_rgba8};
