//! DCX compression, binders (BND/BXF), BHD5 archives and the encryption around them.

mod archive;
pub mod bhd5;
mod bhd_dictionary;
pub mod binder;
pub mod crypto;
pub mod dcx;
mod deflate;
mod file;
mod game;
pub mod keys;
pub mod oodle;
mod path_hash;
mod regulation;
mod save;
mod sort;

pub use archive::BinderArchive;
pub use bhd5::Bhd5;
pub use bhd_dictionary::BhdDictionary;
pub use binder::{
    Binder, BinderFile, BinderFileHeader, BinderReader, Bnd3, Bnd3Reader, Bnd4, Bnd4Reader, Bxf3, Bxf3Reader, Bxf4,
    Bxf4Reader,
};
pub use dcx::{compress, decompress, decompress_with, is_dcx, unwrap_dcx, DcxType};
pub use file::{is_file, read_file, read_file_with, write_file, ReadOptions};
pub use game::Game;
pub use path_hash::from_path_hash;
pub use regulation::{decrypt_regulation, encrypt_regulation};
pub use save::{decrypt_sl2_file, encrypt_sl2_file};
pub use sort::sort_unstable_dotnet;
