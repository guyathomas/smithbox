//! Where models and collisions are: `ModelLocator.cs`. `None` is C#'s "null asset" or an asset without paths: the game has
//! nothing of the kind, or the name is too short to be one.

use sb_contract::ProjectType;
use sb_settings::settings::HavokCollisionType;

use crate::project_model::{AssetLayout, ProjectModel};

use super::ignore_case::ignore_case_key;
use super::text::{skip, substring, to_upper};
use super::ResourceDescriptor;

fn game(project: &ProjectModel) -> ProjectType {
    project.profile.project_type
}

fn descriptor(name: &str, archive: Option<String>, virtual_path: String) -> ResourceDescriptor {
    ResourceDescriptor { asset_name: Some(name.to_owned()), archive, virtual_path: Some(virtual_path) }
}

/// The file name of a map's model, from its name in the map: `MapModelNameToAssetName`. `map` is that of
/// [`asset_map_id`](super::asset_map_id).
pub fn map_asset_name(project: &ProjectModel, map: &str, model: &str) -> Option<String> {
    Some(match game(project) {
        ProjectType::DES | ProjectType::DS2 | ProjectType::DS2S => model.to_owned(),
        ProjectType::DS1 | ProjectType::DS1R => format!("{model}A{}", substring(map, 1, 2)?),
        _ => format!("{map}_{}", skip(model, 1)?),
    })
}

/// The file name of a map's model, from that name in any form: `GetMapModelName`. For editors that list files.
pub fn map_model_name(project: &ProjectModel, map: &str, model: &str) -> Option<String> {
    Some(match game(project) {
        ProjectType::DES | ProjectType::DS2 | ProjectType::DS2S => model.to_owned(),
        ProjectType::DS1 | ProjectType::DS1R => {
            // The map calls it m2201B1, the file m2201B1A10
            let area = format!("A{}", substring(map, 1, 2)?);
            match ignore_case_key(model).ends_with(&ignore_case_key(&area)) {
                true => model.to_owned(),
                false => format!("{model}{area}"),
            }
        }
        _ => format!("m{}", skip(model, 1)?),
    })
}

/// A map piece, by the name of its file: `GetMapModel`.
pub fn map_piece(project: &ProjectModel, map: &str, name: &str) -> ResourceDescriptor {
    let folder = format!("map/{map}/model");
    match game(project) {
        ProjectType::DS2 | ProjectType::DS2S => {
            let path = format!("{folder}/{name}.flv.dcx");
            descriptor(name, Some(folder), path)
        }
        ProjectType::DES => descriptor(name, None, format!("{folder}/{name}")),
        ProjectType::DS1 | ProjectType::DS1R | ProjectType::BB => {
            descriptor(name, None, format!("{folder}/{name}/{name}.flver"))
        }
        _ => descriptor(name, Some(format!("{folder}/{name}")), format!("{folder}/{name}/{name}.flver")),
    }
}

/// The collision of a map in one layer, by the name of its file: `GetMapCollisionModel`. Where C# isn't given a layer, it
/// takes the one chosen in the Map Editor (`CurrentHavokCollisionType`).
pub fn map_collision(
    project: &ProjectModel,
    map: &str,
    name: &str,
    layer: HavokCollisionType,
) -> Option<ResourceDescriptor> {
    collision(project, &format!("map/{map}/hit"), name, layer)
}

/// A collision that joins two maps: `GetMapCollisionModel` with `isConnectCollision`.
pub fn connect_collision(project: &ProjectModel, map: &str, name: &str) -> Option<ResourceDescriptor> {
    let folder = format!("map/{map}/connect");
    match game(project) {
        ProjectType::DS2S => Some(ds2_high_collision(&folder, name)),
        _ => collision(project, &folder, name, HavokCollisionType::Low),
    }
}

fn collision(
    project: &ProjectModel,
    folder: &str,
    name: &str,
    layer: HavokCollisionType,
) -> Option<ResourceDescriptor> {
    use ProjectType::*;

    let game = game(project);
    let (part, prefix) = match layer {
        HavokCollisionType::Low => ("lo", "l"),
        _ if game == DS2S => return Some(ds2_high_collision(folder, name)),
        HavokCollisionType::High => ("hi", "h"),
        HavokCollisionType::FallProtection if matches!(game, ER | NR | AC6 | DB_NT | DB) => ("fa", "f"),
        _ => return None,
    };
    // The map calls each h0029B1, whatever the layer
    let archive = format!("{folder}/{part}");
    let file = format!("{archive}/{prefix}{}", skip(name, 1)?);
    match game {
        // Loose files, that of Remastered are in binders
        DES | DS1 => Some(descriptor(name, None, format!("{file}.hkx"))),
        DS2 | Undefined => None,
        _ => Some(descriptor(name, Some(archive), format!("{file}.hkx.dcx"))),
    }
}

fn ds2_high_collision(folder: &str, name: &str) -> ResourceDescriptor {
    descriptor(name, Some(format!("{folder}/hi")), format!("{folder}/hi/{name}.hkx.dcx"))
}

/// A navmesh of the older games: `GetMapNVMModel`.
pub fn nvm(project: &ProjectModel, map: &str, name: &str) -> Option<ResourceDescriptor> {
    let has_them = matches!(game(project), ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R);
    has_them.then(|| descriptor(name, Some(format!("map/{map}/nav")), format!("map/{map}/nav/{name}.nvm")))
}

/// All Havok navmeshes of a map: `GetHavokNavmeshes`.
pub fn navmeshes(map: &str) -> ResourceDescriptor {
    ResourceDescriptor { asset_name: Some(map.to_owned()), ..ResourceDescriptor::of_archive(format!("map/{map}/nav")) }
}

/// `GetHavokNavmeshModel`
pub fn navmesh(map: &str, name: &str) -> ResourceDescriptor {
    descriptor(name, Some(format!("map/{map}/nav")), format!("map/{map}/nav/{name}.hkx"))
}

/// The archive with the volume for flying enemies in a map of Armored Core VI: `GetHavokNavVolumes`.
pub fn nav_volumes(map: &str) -> ResourceDescriptor {
    let archive = format!("map/{map}/navvol");
    ResourceDescriptor { asset_name: Some(map.to_owned()), ..ResourceDescriptor::of_archive(archive) }
}

/// The volume in it: `GetHavokNavVolumeModel`.
pub fn nav_volume(map: &str) -> Option<ResourceDescriptor> {
    let name = format!("n{}_navivolume", skip(map, 1)?);
    Some(descriptor(&name, Some(format!("map/{map}/navvol")), format!("map/{map}/navvol/{name}.hkx")))
}

/// `GetChrModel`
pub fn character(project: &ProjectModel, id: &str) -> ResourceDescriptor {
    model(project, "chr", id, id)
}

/// An object, or an asset of the newer games: `GetObjModel`.
pub fn object(project: &ProjectModel, id: &str) -> ResourceDescriptor {
    model(project, "obj", id, &object_file(project, id))
}

/// A piece of armor or a weapon: `GetPartsModel`.
pub fn part(project: &ProjectModel, id: &str) -> ResourceDescriptor {
    let file = if game(project) == ProjectType::DS1 { to_upper(id) } else { id.to_owned() };
    model(project, "parts", id, &file)
}

fn model(project: &ProjectModel, kind: &str, id: &str, file: &str) -> ResourceDescriptor {
    let archive = format!("{kind}/{id}/model");
    let extension = if project.profile.ds2_layout { "flv" } else { "flver" };
    let path = format!("{archive}/{file}.{extension}");
    descriptor(id, Some(archive), path)
}

/// Assets are in upper case in their archives.
fn object_file(project: &ProjectModel, id: &str) -> String {
    if project.profile.asset_layout == AssetLayout::Objects {
        id.to_owned()
    } else {
        to_upper(id)
    }
}

/// A collision of an object: `GetObjCollision`. `binder` is the file it is in, for games that don't have it with the model.
pub fn object_collision(project: &ProjectModel, object: &str, name: &str, binder: Option<&str>) -> ResourceDescriptor {
    let folder = format!("obj/{object}/collision");
    let archive = format!("{folder}/{}.hkx", binder.unwrap_or(name));
    descriptor(name, Some(archive), format!("{folder}/{}.hkx", object_file(project, name)))
}

/// The collision of an object that is placed in a map: `GetMapObjCollision`. The newer games have it in files of its own, not
/// always in both layers, so it can be the other layer than asked for. `None` when the asset has none.
pub fn placed_object_collision(
    project: &ProjectModel,
    model: &str,
    layer: HavokCollisionType,
) -> Option<ResourceDescriptor> {
    if project.profile.ds2_layout {
        return Some(object_collision(project, model, &format!("{model}_h"), Some(model)));
    }
    if project.profile.asset_layout == AssetLayout::Objects {
        return (game(project) != ProjectType::Undefined).then(|| object_collision(project, model, model, None));
    }
    let layers = if layer == HavokCollisionType::High { ["h", "l"] } else { ["l", "h"] };
    layers.iter().find_map(|layer| {
        let found = object_collision(project, model, &format!("{model}_{layer}"), None);
        found.container(project).is_some_and(|file| project.files.fs().exists(&file)).then_some(found)
    })
}
