use std::collections::HashMap;

use indexmap::IndexMap;
use sb_contract::Result;
use sb_settings::settings::json;
use serde::Deserialize;

use crate::project_model::ProjectModel;
use crate::vfs::VfsPath;

use super::ignore_case::ignore_case_key;
use super::shipped::Shipped;

/// By the name of the smaller texture.
type Upgrades = HashMap<String, Upgrade>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Upgrade {
    /// The name of the larger copy.
    to: String,
    /// The file with the smaller one.
    from: VfsPath,
}

static UPGRADES: Shipped<Upgrades> = Shipped::new("Texture Upgrades", parse);

fn parse(text: &str) -> Result<Upgrades> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct File {
        upgrades: IndexMap<String, Upgrade>,
    }
    let File { upgrades } = json::from_str(text)?;
    Ok(upgrades.into_iter().map(|(name, upgrade)| (ignore_case_key(&name), upgrade)).collect())
}

/// The texture to use for a [`normalize`](super::resource_name::normalize)d name: a larger copy if the game has one under
/// another name, else the name itself. `TextureUpgrades.Resolve`; the table is `Assets/Texture Upgrades`.
///
/// Characters of Bloodborne have such copies in the file of another character. A project that has the file with the
/// smaller one keeps it, as it may have been edited.
pub fn upgraded_texture<'a>(project: &ProjectModel, name: &'a str) -> &'a str {
    let upgrades = UPGRADES.of(project.profile.project_type);
    match upgrades.and_then(|upgrades| upgrades.get(&ignore_case_key(name))) {
        Some(upgrade) if !project.files.project().exists(&upgrade.from) => &upgrade.to,
        _ => name,
    }
}
