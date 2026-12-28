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
pub(crate) mod reader;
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
use sb_io::{Error, Matrix4x4, Vector3};
use sb_nav::nva::Navmesh;
use std::cmp::Ordering;
use std::collections::HashMap;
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

/// Points without repeated ones, by their numbers. 0 and -0 are the same place.
#[derive(Default)]
pub(crate) struct Corners {
    pub points: Vec<Vector3>,
    known: HashMap<[u32; 3], usize>,
}

impl Corners {
    pub fn add(&mut self, at: Vector3) -> usize {
        *self.known.entry([at.x, at.y, at.z].map(|value| (value + 0.0).to_bits())).or_insert_with(|| {
            self.points.push(at);
            self.points.len() - 1
        })
    }
}

/// A number that isn't below 0 with some decimals, as in the C#: rounded to seven digits first, and then half up.
pub(crate) fn rounded(value: f32, decimals: usize) -> String {
    let text = format!("{value:.6e}");
    let Some((digits, power)) = text.split_once('e') else { return text };
    let (Ok(mut number), Ok(power)) = (digits.replace('.', "").parse::<u64>(), power.parse::<i32>()) else {
        return text;
    };
    // How many of the seven digits are after the last decimal
    let extra = 6 - power - decimals as i32;
    let mut zeros = 0;
    if extra > 0 {
        let unit = 10u64.checked_pow(extra as u32).unwrap_or(u64::MAX);
        number = number / unit + u64::from(number % unit >= unit.div_ceil(2));
    } else {
        zeros = -extra as usize;
    }
    let digits = format!("{number:0width$}{}", "0".repeat(zeros), width = decimals + 1);
    let (whole, part) = digits.split_at(digits.len() - decimals);
    format!("{whole}.{part}")
}

#[cfg(test)]
mod tests {
    use super::rounded;

    #[test]
    fn decimals() {
        for (value, decimals, text) in [
            (5.25, 1, "5.3"),
            (5.349_999, 1, "5.3"),
            (12.04, 1, "12.0"),
            (99.95, 1, "100.0"),
            (123_456.7, 1, "123456.7"),
            (1_234_567.0, 1, "1234567.0"),
            (123_456_789.0, 1, "123456800.0"),
            (0.0, 2, "0.00"),
            (0.054_999, 2, "0.05"),
            (0.055, 2, "0.06"),
            (0.004, 2, "0.00"),
            (1e-20, 2, "0.00"),
            (3.456, 2, "3.46"),
        ] {
            assert_eq!(rounded(value, decimals), text);
        }
    }
}
