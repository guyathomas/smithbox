//! The other files of a map, beside its MSB, its lights and its Havok files.
//!
//! Those with a list of things that are somewhere in the map have an object for each ([`lists`]): invasion points, walls
//! of multiplayer, fog, map limits, light atlases, light probes, and how Dark Souls II draws its models.
//!
//! The others are held whole by [`CompanionFiles`]: forbidden regions, walls and edges of Sekiro, the NVM and NGP nav
//! meshes, and the NVC files that connect the nav meshes of two maps. A file never changes there: a tool makes another one
//! and puts it in its place with [`replace_companions`], which is a step to undo. [`navigation`] does that for everything
//! that an edit of nav meshes changes.

mod disk;
mod edges;
mod files;
mod list_bank;
mod lists;
mod navigation;
mod prefabs;
mod steps;
mod walls;
mod whole_bank;

use std::sync::Arc;

use sb_contract::{AppError, Registry};
use sb_project::vfs::Text;

pub use edges::{edge_file_name, EdgeFiles};
pub use files::{Companion, CompanionFile, CompanionFiles, NvmFiles};
pub use navigation::{
    navigation_map, ngp_map, nvm_map, replace_navigation, vanilla_navigation_map, vanilla_ngp_map, vanilla_nvm_map,
};
pub use prefabs::{is_prefab_model, prefab_members, PrefabMember};
pub use steps::{replace_companions, CompanionStep};
pub use walls::{WallFiles, WallMarks};

use crate::session::{explained, FileKind, MapBank};
use lists::ListBank;
use whole_bank::WholeBank;

pub fn register(r: &mut Registry) {
    r.service::<dyn MapBank>(Arc::new(ListBank::<lists::InvadePoints>::new()));
    r.service::<dyn MapBank>(Arc::new(ListBank::<lists::MultiplayerWalls>::new()));
    r.service::<dyn MapBank>(Arc::new(ListBank::<lists::FogVolumes>::new()));
    r.service::<dyn MapBank>(Arc::new(ListBank::<lists::MapLimits>::new()));
    r.service::<dyn MapBank>(Arc::new(ListBank::<lists::LightAtlases>::new()));
    r.service::<dyn MapBank>(Arc::new(ListBank::<lists::LightProbes>::new()));
    r.service::<dyn MapBank>(Arc::new(ListBank::<lists::AssetConfigurations>::new()));
    for kind in [FileKind::Navmesh, FileKind::NVC, FileKind::MFR, FileKind::Wall, FileKind::Edge] {
        r.service::<dyn MapBank>(Arc::new(WholeBank(kind)));
    }
}

fn failed(text: &Text, key: &str, name: &str, error: AppError) -> AppError {
    explained(text(key, &[name]), error)
}

fn log(error: &AppError) {
    tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}");
}

/// The name of a file in a binder, without its folder and extensions.
fn stem(path: &str) -> &str {
    let name = in_binder(path);
    name.split('.').next().unwrap_or(name)
}

/// The name of a file in a binder, without its folder.
fn in_binder(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}
