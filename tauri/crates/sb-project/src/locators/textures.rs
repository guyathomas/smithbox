//! Where the textures of models and maps are: `TextureLocator.cs`.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_io::encoding::to_lower_invariant;

use crate::project_model::{FileKind, ProjectModel};
use crate::vfs::VfsPath;

use super::path_builder::exists;
use super::text::substring;
use super::ResourceDescriptor;

/// The textures all models of a map share: `GetMapTextureVirtualPaths`. `map` is that of
/// [`asset_map_id`](super::asset_map_id). Empty for the newer games, whose assets have their own.
pub fn map_textures(project: &ProjectModel, map: &str) -> Vec<ResourceDescriptor> {
    use ProjectType::*;

    let game = project.profile.project_type;
    if project.profile.ds2_layout {
        return vec![ResourceDescriptor::of_archive(format!("map/tex/{map}/tex"))];
    }
    let Some(area) = substring(map, 0, 3) else { return Vec::new() };
    let mut textures: Vec<_> = match game {
        DES => return des_map_textures(project, map, &area),
        DS2S => return vec![ResourceDescriptor::of_archive(format!("map/tex/{map}/tex"))],
        ER | NR | AC6 | DB_NT | DB => return Vec::new(),
        _ => (0..4).map(|n| ResourceDescriptor::of_archive(format!("map/tex/{area}/000{n}"))).collect(),
    };
    let env = format!("map/tex/{area}/env");
    match game {
        DS1R => textures.push(ResourceDescriptor::of_archive(env)),
        BB | DS3 => textures.push(ResourceDescriptor::of_file(env)),
        _ => {}
    }
    textures
}

/// The TPFs of the area that are in the file list, and the map's own one, for textures the others don't have.
fn des_map_textures(project: &ProjectModel, map: &str, area: &str) -> Vec<ResourceDescriptor> {
    let folder = to_lower_invariant(&format!("/map/{area}/"));
    let is_in_area = |path: &VfsPath| path.key().strip_prefix(&folder).is_some_and(|name| !name.contains('/'));
    let files = project.locator.list(FileKind::Textures).iter();
    let in_area = files.filter(|file| &*file.extension == "tpf" && is_in_area(&file.path));
    // Their names are m02_0000. C# fails for the whole map when there is a shorter one
    let mut textures: Vec<_> = in_area
        .filter_map(|file| {
            Some(ResourceDescriptor::of_file(format!("map/tex/{area}/{}", substring(&file.name, 4, 4)?)))
        })
        .collect();
    if map != area && exists(project, &format!("map/{map}/{map}.tpf")) {
        textures.push(ResourceDescriptor::of_file(format!("map/tex/{map}/own")));
    }
    textures
}

/// `GetCharacterTextureVirtualPath`. C# makes two for its callers, `binder` or not, which lead to the same file.
pub fn character_textures(project: &ProjectModel, id: &str) -> ResourceDescriptor {
    use ProjectType::*;

    let path = format!("chr/{id}/tex");
    match project.profile.project_type {
        DES | DS1 | DS1R | BB => ResourceDescriptor::of_file(path),
        _ => ResourceDescriptor::of_archive(path),
    }
}

/// `GetObjectTextureVirtualPath`
pub fn object_textures(id: &str) -> ResourceDescriptor {
    ResourceDescriptor::of_archive(format!("obj/{id}/tex"))
}

/// `GetPartTextureVirtualPath`
pub fn part_textures(id: &str) -> ResourceDescriptor {
    ResourceDescriptor::of_archive(format!("parts/{id}/tex"))
}

/// Those of an asset of the newer games, `aeg` or `aet`: `GetAssetTextureVirtualPath`.
pub fn asset_textures(id: &str) -> ResourceDescriptor {
    let name = id.replace("AEG", "AET");
    let name = if name.contains("aeg") { id.replace("aeg", "aet") } else { name };
    ResourceDescriptor::of_file(format!("aet/{name}/tex"))
}

/// Those that characters and parts share: `GetCharacterCommonTextureVirtualPath`. Most games have only `common_body`.
pub fn common_textures(id: &str) -> ResourceDescriptor {
    ResourceDescriptor::of_file(format!("aat/{id}/tex"))
}

/// The two files of them in Demon's Souls: `GetDesCommonTextureVirtualPaths`.
pub fn des_common_textures() -> [ResourceDescriptor; 2] {
    [common_textures("common_body"), common_textures("common_ghost")]
}

/// Those that models of every kind share: `GetSystexTextureVirtualPath`.
pub fn system_textures() -> ResourceDescriptor {
    ResourceDescriptor::of_file("systex/systex/tex".to_owned())
}

/// The baked light of the map pieces in an area of Dark Souls III: `GetDolLightmapVirtualPath`.
pub fn dol_lightmaps(map: &str) -> Option<ResourceDescriptor> {
    Some(ResourceDescriptor::of_archive(format!("map/tex/{}/gienv", substring(map, 0, 3)?)))
}

/// A file with irradiance volumes of a map, such as `m10_00_00_00_envmap_00_high_00`: `GetEnvMapTextureVirtualPath`.
pub fn env_map_textures(map: &str, file: &str) -> ResourceDescriptor {
    let path = format!("map/{map}/envmap/{file}");
    ResourceDescriptor { asset_name: Some(file.to_owned()), ..ResourceDescriptor::of_file(path) }
}

/// Finds the files that the texture paths of Demon's Souls models name. Those models often use textures of another model,
/// and their paths still say where from: `...\chr\c2000\tex\`, `...\map\m02\tex\`.
///
/// Thousands of paths name the same few files, and finding those of a map takes long, so it remembers them. It is for one
/// load: files that are added to the project later aren't found by it.
pub struct DesReferences {
    project: ProjectModel,
    found: Mutex<HashMap<String, Arc<[VfsPath]>>>,
}

impl DesReferences {
    pub fn new(project: ProjectModel) -> Self {
        Self { project, found: Mutex::default() }
    }

    /// The files that exist of those a path names: `GetDesReferencedTextureContainers`.
    pub fn containers(&self, texture_path: &str) -> Arc<[VfsPath]> {
        let path = to_lower_invariant(texture_path);
        let Some(source) = TextureSource::of(&path) else { return Arc::default() };
        // Not locked while it looks, as others may need what is known already. Two may then look for the same
        let key = source.key();
        if let Some(found) = self.found.lock().get(&key) {
            return found.clone();
        }
        let found: Arc<[_]> = source.find(&self.project).into();
        self.found.lock().entry(key).or_insert(found).clone()
    }
}

/// Where a texture came from, by its path.
enum TextureSource<'a> {
    Character(&'a str),
    Object(&'a str),
    Map(&'a str),
    Part(&'a str),
    Common,
}

impl<'a> TextureSource<'a> {
    fn of(path: &'a str) -> Option<Self> {
        let parts: Vec<&str> = path.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
        let folders = &parts[..parts.iter().rposition(|part| *part == "tex")?];
        let kind = folders.iter().rposition(|part| matches!(*part, "chr" | "obj" | "map" | "parts"))?;
        let (kind, below) = folders[kind..].split_first()?;
        Some(match (*kind, below) {
            ("chr", [id, ..]) => Self::Character(id),
            ("obj", [id, ..]) => Self::Object(id),
            ("map", [id, ..]) => Self::Map(id),
            // parts\Weapon\WP_A_1509\tex
            ("parts", [.., id]) => Self::Part(id),
            ("parts", []) => Self::Common,
            _ => return None,
        })
    }

    fn key(&self) -> String {
        match self {
            Self::Character(id) => format!("chr/{id}"),
            Self::Object(id) => format!("obj/{id}"),
            Self::Map(id) => format!("map/{id}"),
            Self::Part(id) => format!("parts/{id}"),
            Self::Common => "parts".to_owned(),
        }
    }

    fn find(&self, project: &ProjectModel) -> Vec<VfsPath> {
        let textures = match self {
            Self::Character(id) => vec![character_textures(project, id)],
            Self::Object(id) => vec![object_textures(id)],
            Self::Map(id) => map_textures(project, id),
            Self::Part(id) => vec![part_textures(id)],
            Self::Common => des_common_textures().into(),
        };
        let files = textures.iter().filter_map(|textures| textures.container(project));
        files.filter(|file| project.files.fs().exists(file)).collect()
    }
}
