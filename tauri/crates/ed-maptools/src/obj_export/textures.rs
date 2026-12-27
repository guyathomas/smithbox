use std::collections::{HashMap, HashSet};
use std::path::Path;

use sb_assets::tpf::{headerize, HeaderizedType, Texture};
use sb_contract::{Result, TaskContext};
use sb_project::locators::choose_container;
use sb_project::locators::textures::{common_textures, system_textures};
use sb_project::vfs::VfsPath;
use sb_render::resources::{containers_by_name, ContainerError, StoredFiles};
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
    /// Of the OBJ.
    pub folder: &'a Path,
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
    ) -> Result<WrittenTextures> {
        let (count, mut missing, mut written) = (names.len(), names, WrittenTextures::default());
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
            match self.write_one(&name, &texture) {
                Ok(file) => _ = written.files.insert(name, file),
                Err((key, error)) => self.warn(key, &name, &error),
            }
        }
        Ok(())
    }

    fn write_one(&self, name: &str, texture: &Texture) -> std::result::Result<Written, (&'static str, String)> {
        let cannot_decode = |error: String| ("Texture_Decode", error);
        let (dds, kind) = headerize(texture).map_err(|error| cannot_decode(error.to_string()))?;
        let (bytes, extension, has_alpha) = if self.as_png && kind == HeaderizedType::Dds {
            let image = decode_dds(&dds).map_err(|error| cannot_decode(error.to_string()))?;
            let png = write_image_file(&image, ExportFormat::Png).map_err(|error| cannot_decode(error.to_string()))?;
            (png.into(), ".png", is_transparent(&image))
        } else {
            (dds, kind.extension(), false)
        };
        let file = format!("{FOLDER}/{}{extension}", super::obj::sanitize(name));
        let write = || {
            std::fs::create_dir_all(self.folder.join(FOLDER))?;
            std::fs::write(self.folder.join(&file), &bytes)
        };
        write().map_err(|error| ("Texture_Write", error.to_string()))?;
        Ok(Written { file, has_alpha })
    }

    fn warn(&mut self, key: &str, what: &str, error: &str) {
        self.warnings.push(self.words.format(&format!("MAP_MapExtraction_Warning_{key}"), &[&what, &error]));
    }
}

/// It is RGBA with 8 bits a channel.
fn is_transparent(image: &Image) -> bool {
    image.pixels().as_chunks().0.iter().any(|[_, _, _, alpha]| *alpha < OPAQUE)
}
