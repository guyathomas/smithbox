use std::collections::HashSet;
use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::ProjectType;
use sb_project::locators::resource_name::normalize;
use sb_project::project_model::{containers_game, read_options};
use sb_settings::Settings;

use super::{AccessLevel, Kinds};

/// How a container is loaded. The defaults load all that is in it, to be drawn.
#[derive(Debug, Clone, Default)]
pub struct LoadOptions {
    pub kinds: Kinds,
    /// Only these, for when a container has much more than is needed
    pub only: Option<Names>,
    pub access: AccessLevel,
    /// Loads also what is loaded, to replace it. Only what came from the same container, or from one that was loaded later,
    /// is replaced.
    pub reload: bool,
    /// Nothing in a file says that it is meant as connect collision, so whoever loads it does.
    /// It goes into [`Resources::connect_collision_pool`](super::Resources::connect_collision_pool), as it has the names of
    /// other collision.
    pub connect_collision: bool,
    /// What the load belongs to in the [`Progress`](super::Progress). Loads with the same name are counted together.
    pub job: Option<String>,
    /// Leaves it out of the progress, for loads that nobody waits for
    pub hidden: bool,
}

impl LoadOptions {
    /// Whether a load with these also does what one with `others` would
    pub(super) fn cover(&self, others: &Self) -> bool {
        let has_names = match (&self.only, &others.only) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(names), Some(others)) => names.0.is_superset(&others.0),
        };
        has_names
            && self.kinds.contains_all(others.kinds)
            && self.access >= others.access
            && self.connect_collision == others.connect_collision
    }

    pub(super) fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|names| names.0.contains(name))
    }
}

/// Names of resources. They can be given as paths or file names too.
#[derive(Debug, Clone, Default)]
pub struct Names(Arc<HashSet<String>>);

impl<S: AsRef<str>> FromIterator<S> for Names {
    fn from_iter<I: IntoIterator<Item = S>>(names: I) -> Self {
        Self(Arc::new(names.into_iter().map(|name| normalize(name.as_ref())).collect()))
    }
}

/// What the user can set about loading, and the text it needs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadSettings {
    /// How many bytes may be in memory between their container and the graphics card. `None` for any number.
    pub budget: Option<u64>,
    /// How many containers are read at once
    pub readers: usize,
    pub missing_textures: MissingTextures,
    /// What the loads of missing textures are called in the progress: the text `REND_Job_Additional_Textures`
    pub missing_textures_job: String,
    pub read: ReadOptions,
}

/// Whose textures are looked for by their names when no loaded container has them. The index of texture names is always used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingTextures {
    pub map_pieces: bool,
    pub objects: bool,
    pub characters: bool,
}

const MEGABYTE: u64 = 1024 * 1024;
/// As the page that sets the number allows
const MAX_READERS: usize = 256;

impl LoadSettings {
    pub fn of(settings: &Settings, game: ProjectType, missing_textures_job: &str) -> Self {
        let cores = std::thread::available_parallelism().map_or(4, usize::from);
        let (viewport, map) = (&settings.viewport, &settings.map_editor);
        let (megabytes, readers) = memory_profile(
            viewport.Viewport_Load_Memory_Profile,
            viewport.Viewport_Load_Memory_Budget_MB,
            viewport.Viewport_Load_Container_Readers,
            cores,
        );
        Self {
            budget: (megabytes > 0).then_some(megabytes * MEGABYTE),
            // Without a limit the C# lets .NET decide, which starts with one for each core and adds more while they wait
            readers: if readers == 0 { cores * 2 } else { readers }.min(MAX_READERS),
            missing_textures: MissingTextures {
                map_pieces: map.MapEditor_TextureLoad_MapPieces,
                objects: map.MapEditor_TextureLoad_Objects,
                characters: map.MapEditor_TextureLoad_Characters,
            },
            missing_textures_job: missing_textures_job.to_owned(),
            read: containers_game(game).map(|game| read_options(game, settings)).unwrap_or_default(),
        }
    }
}

/// The budget in megabytes and the number of readers, 0 for no limit: `LoadMemoryBudget.cs`
pub(super) fn memory_profile(profile: i32, budget: i32, readers: i32, cores: usize) -> (u64, usize) {
    match profile {
        0 => (512, 2),
        1 => (1024, (cores / 2).max(2)),
        2 => (8192, cores.max(2)),
        3 => (0, 0),
        _ => (budget.max(0) as u64, readers.max(0) as usize),
    }
}
