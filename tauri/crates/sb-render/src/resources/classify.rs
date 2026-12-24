//! What a file is, by its name: `ResourceClassifier.cs`

use sb_io::encoding::to_lower_invariant;
use sb_project::locators::resource_name::file_name;

use super::{Kind, Kinds};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    /// BND3 or BND4
    Binder,
    /// The header of a BXF3 or BXF4. Its data is in a file of its own.
    SplitBinder,
    Tpf,
    /// A resource by itself, or nothing we know
    File,
}

/// The name of a file in lower case, without the extension that says that it is compressed
fn plain_name(path: &str) -> String {
    let mut name = to_lower_invariant(file_name(path));
    if name.ends_with(".dcx") {
        name.truncate(name.len() - 4);
    }
    name
}

pub(super) fn format_of(path: &str) -> Format {
    let name = plain_name(path);
    if name.ends_with(".tpf") {
        Format::Tpf
    } else if name.ends_with("bhd") {
        Format::SplitBinder
    } else if name.ends_with("bnd") {
        Format::Binder
    } else {
        Format::File
    }
}

/// The kind of a resource, if it is one of those that are wanted. `container` tells collision from navmeshes, which are both
/// `.hkx`, as are animations and skeletons.
pub(super) fn kind_of(path: &str, container: &str, is_loose: bool, wanted: Kinds) -> Option<Kind> {
    let name = plain_name(path);
    let kind = if name.ends_with(".flver") || name.ends_with(".flv") {
        Kind::Model
    } else if name.ends_with(".nvm") {
        Kind::Navmesh
    } else if name.ends_with(".hkx") {
        let either = Kinds::from([Kind::Collision, Kind::HavokNavmesh]);
        if wanted.contains_all(either) {
            of_havok(container, is_loose)?
        } else if wanted.contains(Kind::Collision) {
            // Whoever asks for one of the two knows what is in the container
            Kind::Collision
        } else {
            Kind::HavokNavmesh
        }
    } else {
        return None;
    };
    wanted.contains(kind).then_some(kind)
}

fn of_havok(container: &str, is_loose: bool) -> Option<Kind> {
    let container = to_lower_invariant(container).replace('\\', "/");
    let has = |parts: &[&str]| parts.iter().any(|part| container.contains(part));
    if has(&["nvmhktbnd", "nvvhktbnd", "/nav"]) {
        Some(Kind::HavokNavmesh)
    } else if is_loose || has(&["hkxb", "/hit", "/connect"]) {
        Some(Kind::Collision)
    } else {
        None
    }
}
