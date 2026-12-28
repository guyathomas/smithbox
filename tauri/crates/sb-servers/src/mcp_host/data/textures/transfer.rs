use super::*;
use ed_texture::edit::TextureField;
use sb_assets::tpf::DxgiFormat;
use sb_contract::InFile;
use sb_project::project_model::{
    names::{is_safe_file_name, to_file_name},
    ProjectModel,
};
use sb_settings::stage_file;
use sb_texture::{
    dds::HeaderStyle, encode, export, full_mip_chain, get_dds_bytes, is_image_file, suggest_format_byte, EncodeRequest,
    ExportFormat, TextureInfo,
};
use std::path::{Path, PathBuf};

pub(super) fn export_texture(c: &ToolCall) -> ToolResult<Value> {
    c.require_file_access()?;
    let path = c
        .trimmed("path")
        .ok_or_else(|| ToolError::new("A path is required: a folder, or a file path without extension."))?;
    let format = c.trimmed("format").unwrap_or("png");
    let format = ExportFormat::ALL
        .into_iter()
        .find(|f| f.extension()[1..].eq_ignore_ascii_case(format))
        .ok_or_else(|| ToolError::new("format must be png, dds, tga, tiff, bmp, jpeg or webp."))?;
    let open = Open::load(c)?;
    let (file, tpf, texture) = c.read_at(open.project, |p| {
        let container = open.get(p)?;
        let (content, _, texture) = require(c, container)?;
        Ok((container.entry.path.as_str().to_owned(), content.tpf.clone(), texture.clone()))
    })?;
    let mut stem = PathBuf::from(path);
    if stem.is_dir() {
        let name = to_file_name(&texture.name);
        stem.push(if is_safe_file_name(&name) { name } else { "texture".into() });
    }
    let mut destination = stem.into_os_string();
    destination.push(format.extension());
    let dest = std::path::absolute(&destination).in_file(Path::new(&destination))?;
    if let Some(folder) = dest.parent().filter(|p| !p.is_dir()) {
        return Err(ToolError::new(format!("The folder '{}' doesn't exist.", folder.display())));
    }
    let error = |message: String| ToolError::new(format!("{} could not be exported: {message}", texture.name));
    let dds = get_dds_bytes(Some(&tpf), &texture).map_err(|e| error(e.to_string()))?;
    let bytes = export(&dds, format).map_err(|e| error(e.to_string()))?;
    c.require_file_access()?;
    source::publish(c, open.project, stage_file(&dest, &bytes)?)?;
    Ok(json!({"file":file,"texture":texture.name,"written":dest.display().to_string(),"bytes":bytes.len()}))
}

fn request(c: &ToolCall, info: &TextureInfo) -> ToolResult<EncodeRequest> {
    let format = match c.trimmed("format") {
        None => info.format,
        Some(given) => {
            let wanted = given.to_ascii_uppercase();
            let wanted = wanted.strip_prefix("DXGI_FORMAT_").unwrap_or(&wanted);
            (0..)
                .map(DxgiFormat)
                .take_while(|f| f.name().is_some())
                .find(|f| f.name() == Some(wanted))
                .ok_or_else(|| ToolError::new(format!("'{given}' is not a DXGI format (e.g. BC7_UNORM_SRGB).")))?
        }
    };
    let width = info.width.max(0) as usize;
    let height = info.height.max(0) as usize;
    let mip_levels = match c.text("mips").trim().to_ascii_lowercase().as_str() {
        "" | "keep" if info.mip_levels as usize == full_mip_chain(width, height) => 0,
        "" | "keep" => info.mip_levels.max(1) as usize,
        "full" => 0,
        "none" => 1,
        _ => return Err(ToolError::new("mips must be 'keep', 'full' or 'none'.")),
    };
    Ok(EncodeRequest {
        format,
        header: if info.dx10_header { HeaderStyle::Dx10 } else { HeaderStyle::Legacy },
        four_cc: info.four_cc.clone().filter(|_| format == info.format),
        mip_levels,
        size: c.flag("matchSize").unwrap_or(false).then_some((width, height)),
    })
}

fn dimensions(info: &TextureInfo) -> Value {
    json!({"width":info.width,"height":info.height,"mips":info.mip_levels,"format":info.format_name()})
}

pub(super) fn replace_texture(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    c.require_file_access()?;
    let given = c.text("path");
    let path = Path::new(given.trim());
    if !path.is_file() {
        return Err(ToolError::new(format!("No file at '{given}'.")));
    }
    if !is_image_file(given.trim()) {
        return Err(ToolError::new("The file must be a .dds, .png, .tga, .tif, .bmp, .jpg or .webp image."));
    }
    let open = Open::load(c)?;
    let (history, id, tpf, index, game) = source::change_at(c, open.project, |p| {
        let history = Part.history(p, c)?;
        let container = open.get(p)?;
        let (content, id, _) = require(c, container)?;
        if !is_editable(Some(&content.tpf)) {
            return Err(ToolError::new(format!(
                "{} is a console texture file; only PC texture files can be edited.",
                container.entry.name
            )));
        }
        let index = content.index_of(id).expect("texture in this TPF");
        let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok((history, id, content.tpf.clone(), index, game))
    })?;
    let texture = &tpf.textures[index];
    let before = get_info(&tpf, texture);
    let request = request(c, &before)?;
    let format = if request.format == before.format {
        texture.format
    } else {
        suggest_format_byte(&game.to_string(), Some(&tpf), request.format, Some(index))
    };
    c.require_file_access()?;
    c.progress(&format!("Converting {}", texture.name), None);
    let image = std::fs::read(path).in_file(path)?;
    let ext = format!(".{}", path.extension().and_then(|s| s.to_str()).unwrap_or_default());
    let encoded =
        encode(&image, &ext, &request).map_err(|e| ToolError::new(format!("The image could not be converted: {e}")))?;
    let passed = encoded.passed_through;
    let fields = vec![
        TextureField::Bytes(encoded.dds.into()),
        TextureField::Format(format),
        TextureField::Mipmaps(encoded.mip_levels.max(1) as u8),
    ];
    source::change_at(c, open.project, |p| {
        c.require_file_access()?;
        let container = open.get(p)?;
        let file = container.entry.path.as_str().to_owned();
        let (current, target, _) = require(c, container)?;
        if history != Part.history(p, c)? || id != target || !Arc::ptr_eq(&tpf, &current.tpf) {
            return Err(ToolError::new(format!("{} changed while the image was converted. Try again.", texture.name)));
        }
        if let Some(action) = edit::change_texture(p, history.view, id, format!("Replace {}", texture.name), fields)? {
            p.execute(history, Box::new(action)).map_err(refused)?;
        }
        let now = p.parts.get::<TextureBank>()?.texture(id)?;
        let after = get_info(&now.tpf.tpf, now.texture);
        Ok(json!({
            "file":file,"texture":texture.name,"before":dimensions(&before),"after":dimensions(&after),
            "passedThrough":passed.then_some(true),
            "note":"Undo with undo('textures'); save with save('textures')."
        }))
    })
}
