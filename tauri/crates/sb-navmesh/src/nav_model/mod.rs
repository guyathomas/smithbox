//! The navigation data of a map, joined across its files, and what every part of the Navigation tool shares.
//!
//! Navmesh entries, gates and NVC files are named by their position in the list that holds them, where C# holds on to the
//! objects. An edit that moves entries says so.

pub mod edit;
pub mod gates;
pub mod overlay;
pub mod profile;
pub mod setups;
pub mod tree;

mod binder_ids;
mod data_bits;
mod issue;
pub(crate) mod map;
pub(crate) mod mesh;
pub(crate) mod queue;
mod reader;
mod remap;
mod settings;

pub use binder_ids::{model_id_of_name, packed_map_id, BinderKind};
pub use data_bits::{EDGE_DATA_BITS, FACE_DATA_BITS};
pub use issue::{NavIssue, NavIssueCode, NavIssueSeverity};
pub use map::{
    entry_in_set, entry_placement, entry_to_map, file_name_from_entry, map_uid, mesh_name, quarter_name, quarter_of,
    set_of, NavigationMap, NavmeshFile, NavmeshModel, NavmeshSet, NvcFile,
};
pub use mesh::{NavMeshExt, NO_FACE};
pub use profile::NavGameProfile;
pub use reader::{nva_path, nvc_names_for, nvc_path, nvm_path, read};
pub use remap::{connections, remap_navmesh, ConnectionView, RemapResult};
pub use settings::{NavFaceShape, NavGenParameters};

use sb_havok::HavokDocument;
use sb_io::{Error, Matrix4x4};
use sb_nav::nva::Navmesh;
use std::cmp::Ordering;
use std::sync::Arc;

/// Why an edit did nothing.
#[derive(Debug)]
pub enum EditError {
    /// The edit isn't possible. This is the name of the text that says why.
    Refused(&'static str),
    /// A Havok file couldn't be written or read back.
    Failed(Error),
}

impl From<Error> for EditError {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

pub type EditResult<T> = std::result::Result<T, EditError>;

/// A navmesh file of the map's binder that an edit changes: its document before and after. `None` before is a new file, and
/// `None` after a removed one.
#[derive(Debug, Clone)]
pub struct FileChange {
    pub name: String,
    pub before: Option<Arc<HavokDocument>>,
    pub after: Option<Arc<HavokDocument>>,
}

/// Where a navmesh is placed: gets the position of its entry in the NVA's list, and the entry.
pub type Placement<'a> = dyn Fn(usize, &Navmesh) -> Matrix4x4 + 'a;

/// How .NET orders floats: NaN comes first, and the zeros are equal.
pub fn compare_floats(a: f32, b: f32) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

/// `Math.Min`: NaN if either is, and -0 below +0.
pub(crate) fn min(a: f32, b: f32) -> f32 {
    if a.is_nan() || a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.Max`: NaN if either is, and +0 above -0.
pub(crate) fn max(a: f32, b: f32) -> f32 {
    if a.is_nan() || a > b || (a == b && b.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// The items of an iterator without the repeated ones, in the order they first come.
pub(crate) fn distinct<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut result = Vec::new();
    for item in items {
        if !result.contains(&item) {
            result.push(item);
        }
    }
    result
}

macro_rules! legacy_issue {
    ($issues:expr, $level:ident, $code:ident, $file:expr, $room:expr, $face:expr $(, $value:expr)* $(,)?) => {{
        use $crate::nav_model::{NavIssue, NavIssueCode, NavIssueSeverity};
        let mut issue = NavIssue::new(NavIssueSeverity::$level, NavIssueCode::$code, &$file, vec![$(($value).to_string()),*]);
        issue.room = $room;
        issue.face = $face;
        $issues.push(issue);
    }}
}

pub(crate) use legacy_issue;
