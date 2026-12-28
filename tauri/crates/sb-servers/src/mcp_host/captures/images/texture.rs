use super::super::super::data::{
    params,
    textures::{textures, Open},
};
use super::*;
use ed_texture::{icons::find, transfer::CellRect};
use sb_assets::{tpf::Texture, Tpf};
use sb_texture::{decode_dds, get_dds_bytes, get_info, Image};

fn decode(tpf: &Tpf, texture: &Texture) -> ToolResult<Image> {
    let error = |message: String| ToolError::new(format!("{} could not be decoded: {message}.", texture.name));
    let bytes = get_dds_bytes(Some(tpf), texture).map_err(|e| error(e.to_string()))?;
    decode_dds(&bytes).map_err(|e| error(e.to_string()))
}

fn pixels(image: Image) -> Arc<SnapshotPixels> {
    Arc::new(SnapshotPixels { width: image.width() as u32, height: image.height() as u32, rgba: image.into_pixels() })
}

pub(super) fn render_texture(c: &ToolCall) -> ToolResult<Reply> {
    check_save(c)?;
    let open = Open::load(c)?;
    let Some(wanted) = c.trimmed("texture") else {
        let (file, entries) = c.read_at(open.project, |p| {
            let container = open.get(p)?;
            let list =
                textures(container).map(|(_, content, _, t)| (content.tpf.clone(), t.clone())).collect::<Vec<_>>();
            Ok((container.entry.path.as_str().to_owned(), list))
        })?;
        let rows = entries
            .into_iter()
            .map(|(tpf, texture)| {
                let info = get_info(&tpf, &texture);
                json!({"name":texture.name,"size":format!("{}x{}",info.width,info.height)})
            })
            .collect::<Vec<_>>();
        return Ok(json!({"file":file,"textures":rows}).into());
    };
    let (file, tpf, texture) = c.read_at(open.project, |p| {
        let container = open.get(p)?;
        let (_, content, _, texture) =
            textures(container).find(|(_, _, _, t)| t.name.eq_ignore_ascii_case(wanted)).ok_or_else(|| {
                ToolError::new(format!(
                    "{} has no texture '{wanted}'. Leave 'texture' out to list them.",
                    container.entry.name
                ))
            })?;
        Ok((container.entry.path.as_str().to_owned(), content.tpf.clone(), texture.clone()))
    })?;
    let image = decode(&tpf, &texture)?;
    let info = json!({"file":file,"texture":texture.name,"format":texture.format});
    picture(c, open.project, pixels(image), info)
}

fn crop(sheet: &Image, rect: CellRect) -> ToolResult<Image> {
    let CellRect { x, y, width: w, height: h } = rect;
    let width = sheet.width() as i32;
    let height = sheet.height() as i32;
    let x1 = if w <= 0 { width } else { x.saturating_add(w).min(width) };
    let y1 = if h <= 0 { height } else { y.saturating_add(h).min(height) };
    if x1 <= x.max(0) || y1 <= y.max(0) {
        return Err(ToolError::new(format!(
            "The icon's cell ({x}, {y}, {w}x{h}) is outside its sheet ({width}x{height})."
        )));
    }
    sheet
        .crop(x.max(0) as usize..x1 as usize, y.max(0) as usize..y1 as usize)
        .map_err(|e| ToolError::new(format!("The icon could not be cropped: {e}.")))
}

pub(super) fn render_icon(c: &ToolCall) -> ToolResult<Reply> {
    check_save(c)?;
    let (project, (of, mut info)) = c.read(|p| Ok((p.id, params::icon(p, c)?)))?;
    let none = || {
        ToolError::new("No icon was found for this row's value (the param editor shows none either), or its sheet is still loading.")
    };
    let of = of.ok_or_else(none)?;
    c.progress("Finding the icon", None);
    let cx = TaskContext::detached(c.host(), Some(project));
    let icon = find::find(&cx, &of)?.ok_or_else(none)?;
    let texture = &icon.tpf.textures[icon.index];
    let sheet = decode(&icon.tpf, texture)?;
    let image = crop(&sheet, icon.rect)?;
    info["sheet"] = json!(texture.name);
    info["file"] = json!(icon.path);
    info["layout"] = json!(icon.layout);
    picture(c, project, pixels(image), info)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icon_intersection_uses_the_remainder_for_missing_size() {
        let sheet = Image::rgba8(4, 4, (0..64).collect()).unwrap();
        let result = crop(&sheet, CellRect { x: -1, y: 2, width: 2, height: 0 }).unwrap();
        assert_eq!((result.width(), result.height()), (1, 2));
        assert_eq!(result.pixels(), [32, 33, 34, 35, 48, 49, 50, 51]);
        assert!(crop(&sheet, CellRect { x: i32::MAX, y: 2, width: 8, height: 1 }).is_err());
    }
}
