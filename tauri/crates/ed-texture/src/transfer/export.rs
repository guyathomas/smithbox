//! Textures and TPFs as files in a folder of the user (`TextureExport.cs`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_assets::tpf::Texture;
use sb_assets::Tpf;
use sb_containers::DcxType;
use sb_contract::{AppError, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_project::project_model::compress_for_save;
use sb_project::project_model::names::{is_safe_file_name, to_file_name};
use sb_settings::settings::TextureExportType;
use sb_settings::{Localization, Settings};
use sb_texture::{export as to_file, get_dds_bytes, ExportFormat};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{text_of, ContainerFile, TextureBank, TpfContent};
use crate::edit::split_name;

/// What to export. A container has to be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum ExportWhat {
    /// One texture, as the menu of the list does it.
    Texture {
        texture: u32,
    },
    /// One texture, as the tool does it: in a folder with the name of the container if the settings say so, and not over a file
    /// that is there unless `overwrite` is set.
    Viewed {
        texture: u32,
        overwrite: bool,
    },
    /// A TPF as it is.
    Tpf {
        tpf: u32,
    },
    /// The textures of a TPF.
    TpfTextures {
        tpf: u32,
    },
    ContainerTpfs {
        doc: sb_contract::DocId,
    },
    ContainerTextures {
        doc: sb_contract::DocId,
    },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "TextureExportRequest")]
pub struct ExportRequest {
    pub what: ExportWhat,
    /// Null takes that of the settings.
    pub folder: Option<String>,
    /// Null takes that of the settings.
    pub format: Option<TextureExportType>,
}

/// How an export went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextureExportReport")]
pub struct ExportReport {
    /// The files that were written.
    pub files: Vec<String>,
    /// One line for each that failed.
    pub failed: Vec<String>,
    /// The question whether to write over a file that is there. Nothing was written then.
    pub exists: Option<String>,
}

enum Item {
    Texture(Arc<Tpf>, Texture),
    Tpf(Arc<Tpf>, DcxType),
}

struct Job {
    name: String,
    item: Item,
}

/// Writes textures or TPFs into a folder. Names that no file can have are changed, and two of one export with the same name get
/// numbers. Files that are there are replaced.
pub fn export(cx: &TaskContext, request: ExportRequest) -> Result<ExportReport> {
    let words = cx.shared().get::<Localization>();
    let settings = cx.shared().get::<Settings>();
    let settings = &settings.texture_viewer;
    let folder = request.folder.unwrap_or_else(|| settings.TextureViewerToolbar_ExportTextureLocation.clone());
    if folder.trim().is_empty() {
        return Err(AppError::invalid(words.get("TEXVIEW_TexExport_Log_Export_Dir_Not_Set")));
    }
    let mut folder = PathBuf::from(folder);
    if !folder.is_dir() {
        return Err(AppError::invalid(words.get("TEXVIEW_TexExport_Log_Invalid_Directory")));
    }
    let format = export_format(request.format.unwrap_or(settings.TextureViewerToolbar_ExportTextureType));
    let (container, jobs) = jobs(cx, request.what)?;

    let is_viewed = matches!(request.what, ExportWhat::Viewed { .. });
    if is_viewed && settings.TextureViewerToolbar_ExportTexture_IncludeFolder {
        folder.push(safe_name(&container));
    }
    let mut names = HashSet::new();
    let mut files: Vec<_> = Vec::new();
    for job in jobs {
        let extension = match &job.item {
            Item::Texture(..) => format.extension(),
            Item::Tpf(_, DcxType::None) => ".tpf",
            Item::Tpf(..) => ".tpf.dcx",
        };
        files.push((folder.join(unique(&mut names, &safe_name(&job.name), extension)), job));
    }
    if let (ExportWhat::Viewed { overwrite: false, .. }, Some((file, _))) = (request.what, files.first()) {
        if file.exists() {
            let shown = file.to_string_lossy();
            let exists = words.format("TEXVIEW_TexExport_Dialog_Overwrite_File", &[&shown.as_ref()]);
            return Ok(ExportReport { exists: Some(exists), ..ExportReport::default() });
        }
    }
    if is_viewed {
        std::fs::create_dir_all(&folder).map_err(|error| cannot_write(&folder, &error))?;
    }

    let mut report = ExportReport::default();
    let count = files.len();
    for (index, (file, job)) in files.into_iter().enumerate() {
        cx.progress(index, count)?;
        let phase = match job.item {
            Item::Texture(..) => "TEXVIEW_TexExport_Phase_Processing_Texture",
            Item::Tpf(..) => "TEXVIEW_TexExport_Phase_Processing_TPF",
        };
        cx.message(format!("{} {}", words.get(phase), job.name));
        let data = match &job.item {
            Item::Texture(tpf, texture) => get_dds_bytes(Some(tpf), texture)
                .map_err(AppError::from)
                .and_then(|dds| to_file(&dds, format).map_err(|error| AppError::invalid(error.0))),
            Item::Tpf(tpf, compression) => tpf
                .to_bytes()
                .map_err(AppError::from)
                .and_then(|data| compress_for_save(data, *compression, &text_of(words.clone()))),
        };
        let written = data.and_then(|data| std::fs::write(&file, data).map_err(|error| cannot_write(&file, &error)));
        match written {
            Ok(()) => report.files.push(file.to_string_lossy().into_owned()),
            Err(error) => {
                let failed = words.get("TEXVIEW_TexExport_Log_Texture_Export_Failed");
                tracing::error!("{failed} {}: {error}", job.name);
                report.failed.push(format!("{}: {}", job.name, error.message));
            }
        }
        let is_told = is_viewed && settings.TextureViewerToolbar_ExportTexture_DisplayConfirm;
        if is_told && report.failed.is_empty() {
            tracing::info!("{}", words.format("TEXVIEW_TexExport_Log_Exported_Texture", &[&job.name]));
        }
    }
    cx.progress(count, count)?;
    Ok(report)
}

/// The name of the container, and what of it to write.
fn jobs(cx: &TaskContext, what: ExportWhat) -> Result<(String, Vec<Job>)> {
    let textures = |content: &TpfContent| -> Vec<Job> {
        let job = |texture: &Texture| Job {
            name: texture.name.clone(),
            item: Item::Texture(content.tpf.clone(), texture.clone()),
        };
        content.tpf.textures.iter().map(job).collect()
    };
    let whole = |(file, content): (&ContainerFile, &TpfContent)| Job {
        name: split_name(&file.name).1.to_owned(),
        item: Item::Tpf(content.tpf.clone(), content.compression),
    };
    cx.read(|project| {
        let bank = project.parts.get::<TextureBank>()?;
        let (container, jobs) = match what {
            ExportWhat::Texture { texture } | ExportWhat::Viewed { texture, .. } => {
                let found = bank.texture(texture)?;
                let item = Item::Texture(found.tpf.tpf.clone(), found.texture.clone());
                (found.container, vec![Job { name: found.texture.name.clone(), item }])
            }
            ExportWhat::Tpf { tpf } => {
                let (container, file, content) = bank.tpf(tpf)?;
                (container, vec![whole((file, content))])
            }
            ExportWhat::TpfTextures { tpf } => {
                let (container, _, content) = bank.tpf(tpf)?;
                (container, textures(content))
            }
            ExportWhat::ContainerTpfs { doc } => {
                let container = bank.container(doc)?;
                (container, container.tpfs().map(whole).collect())
            }
            ExportWhat::ContainerTextures { doc } => {
                let container = bank.container(doc)?;
                (container, container.tpfs().flat_map(|(_, content)| textures(content)).collect())
            }
        };
        Ok((container.entry.name.clone(), jobs))
    })
}

pub(crate) fn cannot_write(path: &Path, error: &std::io::Error) -> AppError {
    AppError::internal(format!("{}: {error}", path.display()))
}

/// A name for a file that stays in its folder.
pub(crate) fn safe_name(name: &str) -> String {
    let name = to_file_name(name);
    // With the extension behind it a dot or space at the end is fine
    if is_safe_file_name(&format!("{name}.x")) && !name.trim().is_empty() {
        return name;
    }
    format!("_{name}")
}

/// The name with a number when another file of the export has it.
pub(crate) fn unique(names: &mut HashSet<String>, name: &str, extension: &str) -> String {
    let numbered = (1..).map(|number: u32| format!("{name}_{number}"));
    let mut all = std::iter::once(name.to_owned()).chain(numbered);
    let free = all.find(|name| names.insert(to_lower_invariant(name))).unwrap_or_default();
    format!("{free}{extension}")
}

fn export_format(kind: TextureExportType) -> ExportFormat {
    match kind {
        TextureExportType::PNG => ExportFormat::Png,
        TextureExportType::BMP => ExportFormat::Bmp,
        TextureExportType::TGA => ExportFormat::Tga,
        TextureExportType::TIFF => ExportFormat::Tiff,
        TextureExportType::JPEG => ExportFormat::Jpeg,
        TextureExportType::WEBP => ExportFormat::Webp,
        _ => ExportFormat::Dds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_the_folder() {
        assert_eq!(safe_name("..\\..\\a/b"), ".._.._a_b");
        assert_eq!(safe_name(".."), "..");
        assert_eq!(safe_name("con"), "_con");
        assert_eq!(safe_name(""), "_");
        assert_eq!(safe_name("c2010_h"), "c2010_h");
        let mut names = HashSet::new();
        assert_eq!(unique(&mut names, "a", ".png"), "a.png");
        assert_eq!(unique(&mut names, "A", ".png"), "A_1.png");
    }
}
