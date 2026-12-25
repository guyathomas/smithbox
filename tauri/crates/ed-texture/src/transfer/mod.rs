//! Images from files into the game's textures, and textures into files.

mod cells;
mod export;
mod import;

use sb_contract::Registry;

pub(crate) use cells::cut;
pub use cells::{import_cells, CellRect, CellSource, SheetCells, SheetImage};
pub(crate) use export::{cannot_write, safe_name, unique};
pub use export::{export, ExportReport, ExportRequest, ExportWhat};
pub use import::{add_textures, replace_from_folder, replace_texture, ImportReport};
pub(crate) use import::{file_name, images_in};

pub fn register(r: &mut Registry) {
    import::register(r);
    r.task("texture/export", |cx, request| export(&cx, request));
}
