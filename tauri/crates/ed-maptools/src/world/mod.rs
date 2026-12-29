//! Elden Ring and Nightreign world map with the ER map-information editor.
mod bank;
mod layout;
mod page;
mod paint;
mod tile;
mod tiles;

use ed_map::session::ToolFiles;
use sb_contract::Registry;
use std::sync::Arc;

pub fn register(r: &mut Registry) {
    r.service::<dyn ToolFiles>(Arc::new(bank::InfoFiles));
    r.query("map/world/game", layout::game);
    r.query("map/world/blocks", layout::blocks);
    r.task("map/world/open", tiles::open);
    r.task("map/world/image", tiles::image);
    r.task("map/world/load", bank::load);
    r.query("map/world/info", page::info);
    r.query("map/world/palette", page::palette);
    r.task("map/world/plane", |cx, args| cx.read(|project| page::plane(project, args)));
    r.query("map/world/at", page::at);
    r.query("map/world/find", page::find);
    r.task("map/world/paint", paint::paint);
    r.edit("map/world/history", bank::history);
    r.task("map/world/save", bank::save);
    r.task("map/world/revert", bank::revert);
    r.task("map/world/reload", bank::reload);
}
