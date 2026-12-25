use std::path::Path;

use sb_contract::{AppError, Result, TaskContext};
use sb_project::project_model::names::{is_safe_file_name, to_file_name};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::settings::TextureExportType;
use sb_settings::{Localization, Settings};
use sb_texture::ExportFormat;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::previews::find;
use super::textures::{texture_name, TextureIndex};
use crate::containers::Containers;

/// The ends of the names of the files with textures that a model can have beside it.
const BESIDE: [&str; 6] = ["_h.texbnd.dcx", ".texbnd.dcx", "_l.texbnd.dcx", "_h.tpf.dcx", ".tpf.dcx", "_l.tpf.dcx"];

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ExportMaterialTexture {
    /// The name of the texture, or its path in a material.
    pub name: String,
    /// The file of the model that uses it. It and those beside it are looked at first, without a scan.
    pub model: Option<String>,
    /// Without it nothing is written over a file that is there.
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ExportedMaterialTexture {
    pub file: String,
    /// The question whether to write over the file, which is there. Nothing was written then.
    pub exists: Option<String>,
}

/// Writes a texture into the folder `output` of the project, in the format of the Texture Viewer
/// (`ModelPropertyDecorators.ExportMaterialTexture`). C# only has the textures that the viewport loaded.
pub(super) fn export(cx: &TaskContext, args: &ExportMaterialTexture) -> Result<ExportedMaterialTexture> {
    let (words, settings) = (cx.shared().get::<Localization>(), cx.shared().get::<Settings>());
    let name = texture_name(&args.name);
    let (model, scanned) = cx.read(|project| {
        let scanned: Vec<_> = project.parts.get::<TextureIndex>()?.containers(name).map(str::to_owned).collect();
        Ok((project.parts.get::<ProjectModel>()?.clone(), scanned))
    })?;
    let format = match settings.texture_viewer.TextureViewerToolbar_ExportTextureType {
        TextureExportType::PNG => ExportFormat::Png,
        TextureExportType::BMP => ExportFormat::Bmp,
        TextureExportType::TGA => ExportFormat::Tga,
        TextureExportType::TIFF => ExportFormat::Tiff,
        TextureExportType::JPEG => ExportFormat::Jpeg,
        TextureExportType::WEBP => ExportFormat::Webp,
        _ => ExportFormat::Dds,
    };
    let mut file_name = format!("{}{}", to_file_name(name), format.extension());
    if !is_safe_file_name(&file_name) {
        file_name = format!("texture{}", format.extension());
    }
    let folder = Path::new(&model.descriptor.project_path).join("output");
    let file = folder.join(file_name);
    let shown = file.to_string_lossy().into_owned();
    if file.exists() && !args.overwrite {
        let exists = words.format("TEXVIEW_TexExport_Dialog_Overwrite_File", &[&shown]);
        return Ok(ExportedMaterialTexture { file: shown, exists: Some(exists) });
    }

    let containers = Containers::new(model.descriptor.project_type, &settings)?;
    let mut dds = None;
    for path in args.model.iter().flat_map(|file| beside(file)).chain(scanned) {
        cx.check()?;
        dds = find(model.files.fs(), &VfsPath::new(&path)?, name, &containers)?;
        if dds.is_some() {
            break;
        }
    }
    let Some(dds) = dds else {
        return Err(AppError::not_found(words.format("MODEL_Properties_Material_Preview_No_Texture", &[&name])));
    };
    let data = sb_texture::export(&dds, format).map_err(|error| AppError::invalid(error.0))?;
    let failed = |error: std::io::Error| AppError::internal(format!("{shown}: {error}"));
    std::fs::create_dir_all(&folder).map_err(failed)?;
    std::fs::write(&file, data).map_err(failed)?;
    tracing::info!("{}", words.format("MODEL_Properties_Material_Preview_Log_Texture_Exported", &[&shown]));
    Ok(ExportedMaterialTexture { file: shown, exists: None })
}

/// The file of a model and those with textures beside it.
fn beside(file: &str) -> Vec<String> {
    let (folder, name) = file.split_at(file.rfind('/').map_or(0, |at| at + 1));
    let stem = name.split('.').next().unwrap_or(name);
    let others = BESIDE.iter().map(|end| format!("{folder}{stem}{end}"));
    std::iter::once(file.to_owned()).chain(others).collect()
}
