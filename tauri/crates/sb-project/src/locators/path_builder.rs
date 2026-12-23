use sb_contract::ProjectType;
use sb_io::encoding::to_lower_invariant;

use crate::project_model::{AssetLayout, GameProfile, MapCollision, MapNavmesh, ProjectModel};
use crate::vfs::VfsPath;

use super::resource_name::file_name;
use super::text::{skip, substring};

/// The file a game has a virtual path's resource in, often an archive: `PathBuilder.GetRelativePath`. It need not exist.
/// `None` when the game has nothing of the kind, and for what isn't a virtual path.
///
/// Demon's Souls and Dark Souls (not Remastered) have some files in two places, so for them this looks which one is there.
pub fn relative_path(project: &ProjectModel, virtual_path: &str) -> Option<VfsPath> {
    let parts: Vec<&str> = virtual_path.split('/').collect();
    let (kind, rest) = parts.split_first()?;
    let path = match (*kind, rest) {
        // The one path that keeps its case
        ("loose", ["flver", file, ..]) => return file_path(file),
        ("map", ["tex", map, id, ..]) => map_textures(project.profile, map, id)?,
        ("map", [map, rest @ ..]) if is_map_id(map) => map_file(project, map, rest)?,
        ("chr", [id, rest @ ..]) => character(project, id, rest)?,
        ("obj", [id, rest @ ..]) => object(project.profile, id, rest)?,
        ("parts", [id, rest @ ..]) => part(project.profile, id, rest)?,
        ("menu", [name, "tex", ..]) => menu_textures(project.profile, name),
        ("aet", [name, "tex", ..]) => asset_textures(project.profile, name)?,
        ("aat", [name, "tex", ..]) => {
            let is_plain =
                matches!(project.profile.project_type, ProjectType::DS1 | ProjectType::DS1R | ProjectType::DES);
            combine(&["parts", &format!("{name}{}", if is_plain { ".tpf" } else { ".tpf.dcx" })])
        }
        ("systex" | "other", [name, "tex", ..]) => combine(&["other", &format!("{name}.tpf.dcx")]),
        ("sfx", [name, "tex", ..]) => {
            combine(&["sfx", &format!("{name}{}", if project.profile.ds2_layout { ".ffxbnd" } else { ".ffxbnd.dcx" })])
        }
        _ => return None,
    };
    sanitise(&path)
}

/// The map whose folder has the models, collision and textures of a map: `PathBuilder.GetAssetMapID`. In most games the
/// first map of an area has them for all others. `None` for what isn't a map's name.
pub fn asset_map_id(project: &ProjectModel, map: &str) -> Option<String> {
    let game = project.profile.project_type;
    // The maps m99 of Dark Souls Remastered have their own
    if project.profile.assets_per_map || game == ProjectType::DS1R && map.starts_with("m99") {
        return Some(map.to_owned());
    }
    // All chalice dungeons share theirs
    if game == ProjectType::BB && map.starts_with("m29") {
        return Some("m29_00_00_00".to_owned());
    }
    Some(format!("{}_00_00", substring(map, 0, 6)?))
}

/// `mAA_BB_CC_DD`, or the three digits and more of older Armored Core maps. Digits of other scripts count in C#.
fn is_map_id(text: &str) -> bool {
    matches!(text.as_bytes(), [b'm', b'0'..=b'9', b'0'..=b'9', b'0'..=b'9', ..]) || is_souls_map_id(text)
}

fn is_souls_map_id(text: &str) -> bool {
    let is_number = |part: &str| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());
    text.strip_prefix('m').is_some_and(|numbers| numbers.split('_').count() == 4 && numbers.split('_').all(is_number))
}

/// The folder with everything of a map.
fn map_folder(profile: &GameProfile, map: &str) -> String {
    match map.get(..3) {
        Some(area) if profile.map_area_folders => combine(&["map", area, map]),
        _ => combine(&["map", map]),
    }
}

fn map_textures(profile: &GameProfile, map: &str, id: &str) -> Option<String> {
    let file = match (profile.project_type, id) {
        // The TPF of the map itself, beside its pieces. The others are those of the area
        (ProjectType::DES, "own") => format!("{map}.tpf"),
        (ProjectType::DES, _) => format!("{map}_{id}.tpf.dcx"),
        _ if profile.ds2_layout && id != "tex" => return None,
        _ if profile.ds2_layout => return Some(combine(&["model", "map", &format!("t{}.tpfbhd", skip(map, 1)?)])),
        // The lightmaps of Dark Souls III's map pieces, for all maps of the area
        (_, "gienv") => format!("gi_env_{map}.tpfbhd"),
        _ => format!("{map}_{id}.tpfbhd"),
    };
    Some(combine(&["map", map, &file]))
}

fn map_file(project: &ProjectModel, map: &str, rest: &[&str]) -> Option<String> {
    let profile = project.profile;
    let game = profile.project_type;
    let file = match *rest {
        ["model", ..] if profile.ds2_layout => return Some(combine(&["model", "map", &format!("{map}.mapbhd")])),
        ["model", piece, ..] => {
            let extension = match game {
                ProjectType::DES | ProjectType::DS1 => "flver",
                ProjectType::DS1R | ProjectType::BB => "flver.dcx",
                _ => "mapbnd.dcx",
            };
            let path = combine(&[&map_folder(profile, map), &format!("{piece}.{extension}")]);
            return Some(prefer_compressed(project, path));
        }
        ["hit", layer, ref rest @ ..] => return map_collision(profile, map, layer, false, rest),
        // In the binder of the low collision
        ["connect", _, ref rest @ ..] => return map_collision(profile, map, "lo", true, rest),
        ["nav", ..] => {
            let extension = match profile.navmesh {
                MapNavmesh::None => return None,
                MapNavmesh::Nvmbnd => "nvmbnd",
                MapNavmesh::NvmbndDcx => "nvmbnd.dcx",
                MapNavmesh::NvmHktBnd => "nvmhktbnd.dcx",
            };
            format!("{map}.{extension}")
        }
        // For flying enemies
        ["navvol", ..] if game == ProjectType::AC6 => format!("{map}.nvvhktbnd.dcx"),
        // With the irradiance volumes: a TPF for each texture in Armored Core VI, a binder of them in the others
        ["envmap", file, ..] if game == ProjectType::AC6 => format!("{file}.tpf.dcx"),
        ["envmap", file, ..] if matches!(game, ProjectType::ER | ProjectType::NR) => format!("{file}.tpfbnd.dcx"),
        _ => return None,
    };
    Some(combine(&[&map_folder(profile, map), &file]))
}

fn map_collision(profile: &GameProfile, map: &str, layer: &str, is_connect: bool, rest: &[&str]) -> Option<String> {
    let folder = match profile.map_collision {
        MapCollision::None => return None,
        MapCollision::LooseHkx => return Some(combine(&["map", map, rest.first()?])),
        MapCollision::Ds2Binders => "model/map".to_owned(),
        MapCollision::HkxBhd | MapCollision::LayeredHkxBhd => map_folder(profile, map),
    };
    let prefix = match (profile.map_collision, layer) {
        // Dark Souls II has low collision too, but the program doesn't look for it
        (MapCollision::Ds2Binders, "lo") if !is_connect && profile.project_type == ProjectType::DS2 => "h",
        (_, "lo") => "l",
        (MapCollision::LayeredHkxBhd, "fa") => "f",
        (MapCollision::LayeredHkxBhd, layer) if layer != "hi" => return None,
        _ => "h",
    };
    Some(combine(&[&folder, &format!("{prefix}{}.hkxbhd", skip(map, 1)?)]))
}

fn character(project: &ProjectModel, id: &str, rest: &[&str]) -> Option<String> {
    use ProjectType::*;

    let profile = project.profile;
    let game = profile.project_type;
    Some(match rest {
        ["model", ..] => match game {
            DES => prefer_compressed(project, combine(&["chr", id, &format!("{id}.chrbnd")])),
            DS1 => combine(&["chr", &format!("{id}.chrbnd")]),
            _ if profile.ds2_layout => combine(&["model", "chr", &format!("{id}.bnd")]),
            _ => combine(&["chr", &format!("{id}.chrbnd.dcx")]),
        },
        ["tex", rest @ ..] => {
            let is_low = *rest == ["low"];
            let file = match game {
                DES => return Some(combine(&["chr", id, &format!("{id}.tpf")])),
                DS1 => {
                    let own = combine(&["chr", id, &format!("{id}.tpf")]);
                    return Some(if exists(project, &own) { own } else { combine(&["chr", &format!("{id}.chrbnd")]) });
                }
                DS2 | DS2S => return Some(combine(&["model", "chr", &format!("{id}.texbnd")])),
                DS1R | BB => format!("{id}.chrbnd.dcx"),
                ER | NR | AC6 if is_low => format!("{id}_l.texbnd.dcx"),
                ER | NR => format!("{id}_h.texbnd.dcx"),
                DS3 | SDT | AC6 | DB_NT | DB => format!("{id}.texbnd.dcx"),
                Undefined => return None,
            };
            combine(&["chr", &file])
        }
        _ => return None,
    })
}

fn object(profile: &GameProfile, id: &str, rest: &[&str]) -> Option<String> {
    let (name, extension) = match rest {
        ["model" | "tex", ..] => (id, "geombnd.dcx"),
        ["collision", binder, ..] => (without_extension(binder), "geomhkxbnd.dcx"),
        _ => return None,
    };
    Some(match profile.asset_layout {
        // In a folder that is named after the start of the asset's name
        AssetLayout::Aeg => combine(&["asset", "aeg", &substring(id, 0, 6)?, &format!("{name}.{extension}")]),
        AssetLayout::Ac6Environment if id.encode_utf16().count() < 6 => return None,
        AssetLayout::Ac6Environment => combine(&["asset", "environment", "geometry", &format!("{name}.{extension}")]),
        AssetLayout::Objects if profile.ds2_layout => combine(&["model", "obj", &format!("{id}.bnd")]),
        AssetLayout::Objects if profile.project_type == ProjectType::DS1 => combine(&["obj", &format!("{id}.objbnd")]),
        AssetLayout::Objects => combine(&["obj", &format!("{id}.objbnd.dcx")]),
    })
}

fn part(profile: &GameProfile, id: &str, rest: &[&str]) -> Option<String> {
    use ProjectType::*;

    let (kind, rest) = rest.split_first()?;
    if !matches!(*kind, "model" | "tex") {
        return None;
    }
    if profile.ds2_layout {
        let folder = match &*substring(id, 0, 2)? {
            "as" => "accessories",
            "am" => "arm",
            "bd" => "body",
            "fa" | "fc" | "fg" => "face",
            "hd" => "head",
            // C# compares these two letters with "leg", so it never finds them
            "lg" => "leg",
            "sd" => "shield",
            "wp" => "weapon",
            _ => "",
        };
        return Some(combine(&["model", "parts", folder, &format!("{id}.bnd")]));
    }
    let is_low = *rest == ["low"];
    let file = match profile.project_type {
        DS1 => format!("{id}.partsbnd"),
        ER | NR | DB_NT | DB if id == "common_body" => format!("{id}.tpf.dcx"),
        ER | NR | DB_NT | DB if is_low => format!("{id}_l.partsbnd.dcx"),
        AC6 if *kind == "tex" => match rest {
            ["low"] => format!("{id}_l.partsbnd.dcx"),
            ["tpf"] if substring(id, 0, 2)? == "wp" => {
                // Weapons share theirs: "wp_a_0100_l" has that of "wp_0100_l"
                let (id, low) = id.strip_suffix("_l").map_or((id, ""), |id| (id, "_l"));
                format!("wp_{}{low}.tpf.dcx", id.rsplit('_').next()?)
            }
            ["tpf"] => format!("{id}_u.tpf.dcx"),
            [_] => format!("{id}.partsbnd.dcx"),
            _ => return None,
        },
        _ => format!("{id}.partsbnd.dcx"),
    };
    Some(combine(&["parts", &file]))
}

/// Outside of Dark Souls II the name is the path of the file.
fn menu_textures(profile: &GameProfile, name: &str) -> String {
    const FOLDERS: [(&str, &str); 7] = [
        ("ic_area_", "bonfire_area"),
        ("ic_list_", "bonfire_list"),
        ("ic_cm_", "charamaking"),
        ("ei_", "effect"),
        ("ic_ca", "item_category"),
        ("map_name_", "mapname/english"),
        ("vi_", "vow"),
    ];
    match FOLDERS.iter().find(|(part, _)| profile.ds2_layout && name.contains(part)) {
        Some((_, folder)) => combine(&["menu", "tex", "icon", folder, &format!("{name}.tpf")]),
        None => name.to_owned(),
    }
}

fn asset_textures(profile: &GameProfile, name: &str) -> Option<String> {
    let file = format!("{name}.tpf.dcx");
    match profile.asset_layout {
        AssetLayout::Objects => None,
        AssetLayout::Aeg => Some(combine(&["asset", "aet", &substring(name, 0, 6)?, &file])),
        AssetLayout::Ac6Environment => Some(combine(&["asset", "environment", "texture", &file])),
    }
}

/// Demon's Souls has most files as `X` and `X.dcx` with the same content. The second is the one that file lists have and saves
/// write first, so it is used where it is there: `DesPreferDcx`.
fn prefer_compressed(project: &ProjectModel, path: String) -> String {
    let compressed = format!("{path}.dcx");
    if project.profile.project_type == ProjectType::DES && exists(project, &compressed) {
        compressed
    } else {
        path
    }
}

pub(super) fn exists(project: &ProjectModel, path: &str) -> bool {
    sanitise(path).is_some_and(|path| project.files.fs().exists(&path))
}

/// `SanitiseRelativePath`: forward slashes and lower case. `None` for what can't be the path of a file.
pub(super) fn sanitise(path: &str) -> Option<VfsPath> {
    file_path(&format!("/{}", to_lower_invariant(path)))
}

fn file_path(path: &str) -> Option<VfsPath> {
    VfsPath::new(path).ok().filter(|path| !path.file_name().is_empty())
}

/// `Path.Combine` as on Windows: a part that starts with a slash of either kind drops those before it. One that starts with a
/// drive does so too, but a path with a colon is no path of a project anyway.
fn combine(parts: &[&str]) -> String {
    let start = parts.iter().rposition(|part| part.starts_with(['/', '\\'])).unwrap_or(0);
    let mut path = String::new();
    for part in parts[start..].iter().filter(|part| !part.is_empty()) {
        if !path.is_empty() && !path.ends_with(['/', '\\']) {
            path.push('/');
        }
        path.push_str(part);
    }
    path
}

/// `Path.GetFileNameWithoutExtension` as on Windows, where both slashes count.
fn without_extension(path: &str) -> &str {
    let name = file_name(path);
    name.rfind('.').map_or(name, |dot| &name[..dot])
}
