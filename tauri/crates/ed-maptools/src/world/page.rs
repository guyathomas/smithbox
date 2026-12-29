//! Only a visible tile's requested byte plane crosses the bridge. The web
//! canvas applies palette changes without reloading the packed images.
use super::{
    bank::{Bank, Revision, HISTORY},
    tile::{Key, Layer},
};
use ed_param::bank::ParamBanks;
use sb_contract::{AppError, Bytes, DocId, Project, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_params::paramdef::DefType;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Serialize, TS)]
pub(super) struct Info {
    pub revision: Option<Revision>,
    pub undo: bool,
    pub redo: bool,
    pub tiles: Vec<TileInfo>,
    pub errors: Vec<String>,
}
#[derive(Serialize, TS)]
pub(super) struct TileInfo {
    doc: DocId,
    version: u32,
    name: String,
    area: u8,
    x: i32,
    y: i32,
    errors: [Option<String>; 2],
    dirty: bool,
}
pub(super) fn info(project: &Project, _: ()) -> Result<Option<Info>> {
    let Ok(bank) = project.parts.get::<Bank>() else { return Ok(None) };
    let steps = project.steps(HISTORY);
    let mut tiles = vec![];
    for (key, e) in &bank.tiles {
        let doc = e.doc;
        let version = project.documents().version(doc).ok_or_else(|| AppError::not_found("Tile closed"))?;
        tiles.push(TileInfo {
            doc,
            version,
            name: e.name.clone(),
            area: key.area,
            x: key.x,
            y: key.y,
            errors: e.template.errors.map(|s| s.map(String::from)),
            dirty: project.documents().is_unsaved(doc),
        });
    }
    Ok(Some(Info {
        revision: bank.revision(),
        undo: !steps.undo.is_empty(),
        redo: !steps.redo.is_empty(),
        tiles,
        errors: bank.errors.clone(),
    }))
}

#[derive(Deserialize, TS)]
pub(super) struct Plane {
    doc: DocId,
    version: u32,
    layer: Layer,
}
pub(super) fn plane(project: &Project, args: Plane) -> Result<Bytes> {
    project.check_version(args.doc, args.version)?;
    let entry = project.parts.get::<Bank>()?.entry(args.doc)?;
    let image =
        entry.images[args.layer.slot()].as_ref().ok_or_else(|| AppError::not_found("Missing map information layer"))?;
    let mut data = Vec::<u8>::with_capacity(256 * 256);
    for y in 0..256 {
        let start = args.layer.index(0, y);
        data.extend(image[start..].iter().step_by(3).take(256));
    }
    Ok(Bytes(data))
}

#[derive(Deserialize, TS)]
pub(super) struct PaletteRequest {
    area: u8,
    layer: Layer,
}

#[derive(Serialize, TS)]
pub(super) struct Palette {
    param: String,
    entries: Vec<Swatch>,
}

#[derive(Serialize, TS)]
struct Swatch {
    id: u8,
    name: String,
    color: [u8; 3],
    fields: Vec<String>,
}

pub(super) fn palette(project: &Project, args: PaletteRequest) -> Result<Palette> {
    let param = args.layer.param(args.area);
    let mut entries = vec![];
    if let Some(doc) = project.parts.get::<ParamBanks>().ok().and_then(|b| b.primary.get(&param)) {
        let data = doc.param();
        for (i, row) in data.rows().iter().enumerate() {
            let Ok(id) = u8::try_from(row.id) else { continue };
            let channel = |key: &str| {
                data.column(key).and_then(|c| data.value(i, c).ok()).and_then(|v| v.to_u8().ok()).unwrap_or(0)
            };
            let color = ["srcR", "srcG", "srcB"].map(channel);
            let mut fields = vec![];
            if let Some(def) = data.applied_paramdef() {
                for column in data.columns() {
                    let Some(field) = column.field(def) else { continue };
                    let key = &field.internal_name;
                    let low = key.to_ascii_lowercase();
                    if column.display_type() == DefType::Dummy8
                        || ["disableparam", "src", "pad"].iter().any(|prefix| low.starts_with(prefix))
                    {
                        continue;
                    }
                    fields.push(format!("{key} = {}", data.value(i, column)?));
                }
            }
            entries.push(Swatch { id, name: row.name.clone().unwrap_or_default(), color, fields });
        }
        entries.sort_by_key(|v| v.id);
    }
    Ok(Palette { param, entries })
}

#[derive(Deserialize, TS)]
pub(super) struct Spot {
    area: u8,
    x: i32,
    y: i32,
}

#[derive(Serialize, TS)]
pub(super) struct SpotLayer {
    layer: Layer,
    value: u8,
    name: Option<String>,
}

/// Read the four layers under the pointer without fetching four whole planes.
pub(super) fn at(project: &Project, args: Spot) -> Result<Vec<SpotLayer>> {
    let bank = project.parts.get::<Bank>()?;
    let (key, x, y) = Key::split(args.area, args.x, args.y);
    let Some(tile) = bank.tiles.get(&key) else { return Ok(Vec::new()) };
    let params = project.parts.get::<ParamBanks>().ok();
    let layer_at = |layer: Layer| {
        let value = tile.images[layer.slot()].as_ref()?[layer.index(x, y)];
        let name = params.and_then(|banks| {
            if value == 255 {
                return None;
            }
            let param = banks.primary.get(&layer.param(args.area))?.param();
            let row = &param.rows()[param.index_of_id(i32::from(value))?];
            Some(row.name.as_deref().unwrap_or_default().to_owned())
        });
        Some(SpotLayer { layer, value, name })
    };
    Ok(Layer::ALL.into_iter().filter_map(layer_at).collect())
}

#[derive(Deserialize, TS)]
pub(super) struct SearchPalette {
    area: u8,
    layer: Layer,
    search: String,
    exact: bool,
}

/// Apply the standard editor search syntax to the ID, name, and field values.
pub(super) fn find(project: &Project, args: SearchPalette) -> Result<Vec<u8>> {
    let filter = Filter::parse(&args.search, args.exact);
    let entries = palette(project, PaletteRequest { area: args.area, layer: args.layer })?.entries;
    Ok(entries
        .into_iter()
        .filter(|row| {
            filter.matches(
                &Candidate::new(&format!("{} {}", row.id, row.name)).alias(&row.name).secondary(&row.fields.join(" ")),
            )
        })
        .map(|row| row.id)
        .collect())
}
