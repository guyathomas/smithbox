use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::Arc;

use crate::extraction::Output;

use sb_assets::tpf::{headerize, HeaderizedType, Texture};
use sb_contract::{Result, TaskContext};
use sb_project::locators::choose_container;
use sb_project::locators::textures::{common_textures, system_textures};
use sb_project::vfs::VfsPath;
use sb_render::resources::{containers_by_name, ContainerError, Source, StoredFiles};
use sb_settings::Localization;
use sb_texture::{decode_dds, write_image_file, ExportFormat, Image};

/// The folder beside the OBJ.
const FOLDER: &str = "Textures";
/// Pixels with less alpha than this make a texture count as transparent.
const OPAQUE: u8 = 250;

/// The textures that were written, by their names.
#[derive(Debug, Default)]
pub struct WrittenTextures {
    files: HashMap<String, Written>,
    names: HashSet<String>,
}

#[derive(Debug)]
pub struct Written {
    /// From the folder of the OBJ.
    pub file: String,
    /// Only known of those that were decoded.
    pub has_alpha: bool,
}

impl WrittenTextures {
    pub fn get(&self, name: &str) -> Option<&Written> {
        self.files.get(name)
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }
}

/// Finds textures and writes them beside the OBJ.
pub struct TextureExport<'a> {
    pub files: &'a StoredFiles<'a>,
    pub output: &'a mut Output,
    pub as_png: bool,
    pub words: &'a Localization,
    pub warnings: &'a mut Vec<String>,
}

impl TextureExport<'_> {
    /// Looks first in the files that belong to the models, then where the names of textures say, and then in the index of all
    /// textures of the game. That is where the viewport gets them from.
    pub fn write(
        mut self,
        cx: &TaskContext,
        names: HashSet<String>,
        containers: &[VfsPath],
        sources: &HashMap<String, Arc<Source>>,
    ) -> Result<WrittenTextures> {
        let (count, mut missing, mut written) = (names.len(), names, WrittenTextures::default());
        // The viewport knows the exact binder entry. If unavailable, search the
        // game's model containers and texture index for the same texture.
        for (name, source) in sources {
            cx.check()?;
            if missing.contains(name) {
                match source.read_texture(self.files.project, self.files.options) {
                    Ok(texture) => {
                        self.write_one(name, &texture, &mut written)?;
                        missing.remove(name);
                    }
                    Err(error) => self.warn("Texture_Container_Read", &source.container.path(), &error.to_string()),
                }
            }
        }
        let mut tried = HashSet::new();
        let project = self.files.project;
        let common = [common_textures("common_body"), system_textures()];
        let common = common.iter().filter_map(|common| common.container(project));
        let common: Vec<_> = common.filter(|path| project.files.fs().exists(path)).collect();
        for container in containers.iter().chain(&common) {
            self.take(cx, container, count, &mut missing, &mut tried, &mut written)?;
        }
        let mut rest: Vec<_> = missing.iter().cloned().collect();
        rest.sort();
        for name in rest {
            for container in containers_by_name(project, &name) {
                self.take(cx, &container, count, &mut missing, &mut tried, &mut written)?;
            }
            while missing.contains(&name) {
                let container = choose_container(project, &name, |_| false, |path| tried.contains(path));
                let Some(container) = container else { break };
                self.take(cx, container, count, &mut missing, &mut tried, &mut written)?;
            }
        }
        // The viewport draws these with a default, and C# says nothing of them either
        if !missing.is_empty() {
            tracing::info!("{} textures of the exported models weren't found", missing.len());
        }
        Ok(written)
    }

    fn take(
        &mut self,
        cx: &TaskContext,
        container: &VfsPath,
        count: usize,
        missing: &mut HashSet<String>,
        tried: &mut HashSet<VfsPath>,
        written: &mut WrittenTextures,
    ) -> Result<()> {
        if missing.is_empty() || !tried.insert(container.clone()) {
            return cx.check();
        }
        cx.progress(count - missing.len(), count)?;
        let mut found = Vec::new();
        let result = self.files.take_textures(container, missing, &mut |name, texture| found.push((name, texture)));
        match result {
            Ok(()) | Err(ContainerError::Missing) => {}
            Err(error) => self.warn("Texture_Container_Read", container.as_str(), &error.to_string()),
        }
        for (name, texture) in found {
            cx.check()?;
            self.write_one(&name, &texture, written)?;
        }
        Ok(())
    }

    fn write_one(&mut self, name: &str, texture: &Texture, written: &mut WrittenTextures) -> Result<()> {
        let Encoded { bytes, extension, has_alpha } = match image(texture, self.as_png) {
            Ok(image) => image,
            Err(error) => {
                self.warn("Texture_Decode", name, &error);
                return Ok(());
            }
        };
        let stem = super::sanitize(name);
        let mut file = format!("{FOLDER}/{stem}{extension}");
        let mut suffix = 0;
        while !written.names.insert(file.to_lowercase()) {
            suffix += 1;
            file = format!("{FOLDER}/{stem}_{suffix}{extension}");
        }
        // A failed write invalidates the entire staged set.
        self.output.create(&file)?.write_all(&bytes)?;
        written.files.insert(name.into(), Written { file, has_alpha });
        Ok(())
    }

    fn warn(&mut self, key: &str, what: &str, error: &str) {
        self.warnings.push(self.words.format(&format!("MAP_MapExtraction_Warning_{key}"), &[&what, &error]));
    }
}

struct Encoded {
    bytes: Arc<[u8]>,
    extension: &'static str,
    has_alpha: bool,
}

fn image(texture: &Texture, png: bool) -> std::result::Result<Encoded, String> {
    let (dds, kind) = headerize(texture).map_err(|error| error.to_string())?;
    if !png || kind != HeaderizedType::Dds {
        return Ok(Encoded { bytes: dds, extension: kind.extension(), has_alpha: false });
    }
    let image = decode_dds(&dds).map_err(|error| error.to_string())?;
    let png = write_image_file(&image, ExportFormat::Png).map_err(|error| error.to_string())?;
    Ok(Encoded { bytes: png.into(), extension: ".png", has_alpha: is_transparent(&image) })
}

/// It is RGBA with 8 bits a channel.
fn is_transparent(image: &Image) -> bool {
    image.pixels().as_chunks().0.iter().any(|[_, _, _, alpha]| *alpha < OPAQUE)
}
