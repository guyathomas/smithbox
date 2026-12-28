use crate::containers::{Containers, Wanted};
pub use sb_assets::tpf::names::texture_names;
use sb_assets::tpf::names::{is_tpf, packed_files as read_headers};
use sb_containers::BinderFileHeader;

/// The TPFs in containers.
pub const TPFS: Wanted = Wanted { is_one: is_tpf, extension: ".tpf" };

pub fn packed_files(header: &[u8], containers: &Containers) -> Option<Vec<BinderFileHeader>> {
    read_headers(header, &containers.options)
}
