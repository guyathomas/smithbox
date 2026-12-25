//! The user's favorite effects, which are kept with the project, and those that were opened lately (`FxFavorites.cs`).

use sb_contract::{AppError, Part, Project, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::json;
use std::collections::{BTreeSet, HashSet};

use super::text_of;

const MOST_RECENT: usize = 20;

#[derive(Debug, Default)]
pub struct FxFavorites {
    /// None until somebody asked.
    ids: Option<BTreeSet<i32>>,
    /// The last one first.
    recent: Vec<i32>,
}

impl Part for FxFavorites {}

fn path() -> Result<VfsPath> {
    VfsPath::new("/.smithbox/Project/FX/Favorites.json")
}

fn read(project: &Project) -> Result<BTreeSet<i32>> {
    let files = &project.parts.get::<ProjectModel>()?.files;
    let Some(data) = files.project().try_read(&path()?)? else { return Ok(BTreeSet::new()) };
    // `null` is a file too
    Ok(json::from_str::<Option<BTreeSet<i32>>>(&json::decode(&data))?.unwrap_or_default())
}

impl FxFavorites {
    /// In the order of their ids. A file that can't be read is in the log, and has none.
    pub fn ids(project: &mut Project) -> Result<&BTreeSet<i32>> {
        if project.parts.get_or_default::<Self>().ids.is_none() {
            let ids = read(project).unwrap_or_else(|error| {
                let message = text_of(project)("FX_Favorites_Failed_Load", &["Favorites.json"]);
                tracing::error!("{message} {error}");
                BTreeSet::new()
            });
            project.parts.get_mut::<Self>()?.ids = Some(ids);
        }
        Ok(project.parts.get_or_default::<Self>().ids.get_or_insert_default())
    }

    /// Those that are known, for what can't read the file: `fx/index` does. None before that.
    pub fn known(project: &Project) -> HashSet<i32> {
        let ids = project.parts.get::<Self>().ok().and_then(|favorites| favorites.ids.as_ref());
        ids.into_iter().flatten().copied().collect()
    }

    /// Adds effects or takes them away, and writes the file. If that fails they are as before.
    pub fn set(project: &mut Project, ids: &[i32], is_favorite: bool) -> Result<()> {
        let mut new = Self::ids(project)?.clone();
        for id in ids {
            if is_favorite {
                new.insert(*id);
            } else {
                new.remove(id);
            }
        }
        let files = &project.parts.get::<ProjectModel>()?.files;
        let data = json::to_line(&new, json::Encoder::Default)?;
        let failed = |error: AppError| {
            let message = text_of(project)("FX_Favorites_Failed_Save", &["Favorites.json"]);
            AppError { message, ..error.clone().with_details(error.message) }
        };
        files.write(&path()?, data.as_bytes(), &WriteOptions::NO_COPIES).map_err(failed)?;
        project.parts.get_mut::<Self>()?.ids = Some(new);
        Ok(())
    }

    pub fn recent(project: &Project) -> Vec<i32> {
        project.parts.get::<Self>().map(|favorites| favorites.recent.clone()).unwrap_or_default()
    }

    /// Notes that an effect was opened.
    pub fn visit(project: &mut Project, id: i32) {
        let recent = &mut project.parts.get_or_default::<Self>().recent;
        recent.retain(|other| *other != id);
        recent.insert(0, id);
        recent.truncate(MOST_RECENT);
    }
}
