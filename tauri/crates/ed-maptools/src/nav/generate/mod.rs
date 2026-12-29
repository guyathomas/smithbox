//! Shared source selection, voxel settings, blockers and whole-map regeneration.

mod geometry;
mod legacy;
mod modern;
mod ngp;
mod settings;
mod sources;
mod tiles;

use super::{
    data::{stale, Edited, Game},
    display, extra,
    models::Destination,
    Session,
};
use ed_map::{
    entities::{Places, Role},
    scene,
    session::{EntityKind, MapSession},
};
use geometry::Geometry;
use indexmap::IndexSet;
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::Vector3;
use sb_navmesh::nav_model::overlay::OverlayLayer;
use sb_settings::Localization;
use sb_viewport::BoundingBox;
use serde::{Deserialize, Serialize};
pub use settings::GenerateOptions;
pub use sources::list;
pub(super) use sources::{groups, ladder_model, ladder_source};
use sources::{Input, Scope};
use ts_rs::TS;

#[derive(Clone)]
pub struct Generation {
    pub options: GenerateOptions,
    tags: IndexSet<u32>,
}
impl Generation {
    pub fn new(game: Game) -> Self {
        Self { options: GenerateOptions::new(game), tags: IndexSet::new() }
    }
}

#[derive(Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum GenerationEdit {
    Configure { options: Box<GenerateOptions> },
    Tag { id: u32, blocker: bool },
    Clear,
    SelectUnder { n: usize },
    Model { target: Destination, selection: Vec<u32> },
    Regenerate { selection: Vec<u32> },
    Legacy { replace: Option<usize>, selection: Vec<u32>, tolerance: Option<f32> },
}

pub struct Change {
    pub data: Edited,
    pub entry: Option<usize>,
    pub stamp: sources::Stamp,
    pub step: Option<ed_map::actions::MapStep>,
}

fn missing(text: &Localization, names: IndexSet<String>) {
    if !names.is_empty() {
        tracing::warn!(
            "{}",
            text.format("MAP_Navigation_Generate_Missing", &[&names.into_iter().collect::<Vec<_>>().join(", ")])
        );
    }
}

fn under(p: &Project, s: &Session, n: usize, bounds: BoundingBox) -> Result<(u32, Vec<u32>)> {
    let map = p.parts.get::<MapSession>()?.map(s.source.id)?;
    let places = Places::of(p, map);
    let mut ids = Vec::new();
    if n >= s.source.entries.len() {
        return Err(stale());
    }
    for (id, entity) in map.of_kind(EntityKind::Part) {
        if entity.role() != Some(Role::Collision) {
            continue;
        }
        let Some(local) = scene::local_bounds(p, map.view(), id) else { continue };
        if bounds.intersects(local.transform(&places.world_matrix(id)?)) {
            ids.push(id)
        }
    }
    Ok((map.view(), ids))
}

pub fn apply(cx: &TaskContext, view: u32, s: &mut Session, edit: GenerationEdit) -> Result<Option<Change>> {
    let mut legacy = None;
    let (selection, scope, dest) = match edit {
        GenerationEdit::Legacy { replace, selection, tolerance } => {
            legacy = Some((replace, tolerance));
            (selection, Scope::Selected, None)
        }
        GenerationEdit::Configure { options } => {
            options.check()?;
            s.generation.options = *options;
            return Ok(None);
        }
        GenerationEdit::Tag { id, blocker } => {
            if blocker {
                cx.read(|p| sources::tag(p, view, s, id))?;
                s.generation.tags.insert(id);
            } else if !s.generation.tags.shift_remove(&id) {
                return Err(stale());
            }
            return Ok(None);
        }
        GenerationEdit::Clear => {
            s.generation.tags.clear();
            return Ok(None);
        }
        GenerationEdit::SelectUnder { n } => {
            let map = s.source.modern()?;
            let model = map.models().into_iter().find(|m| m.n_entry == n).ok_or_else(stale)?;
            let mesh = map.file_of(&map.navmeshes()[n]).and_then(|f| f.mesh.as_ref()).ok_or_else(stale)?;
            let world = s.source.entries[n].world;
            let mut bounds =
                BoundingBox::from_points(mesh.vertices.iter().map(|p| p.xyz().transform(&world))).ok_or_else(stale)?;
            let margin = Vector3::new(1., 1., 1.);
            bounds.min -= margin;
            bounds.max += margin;
            let count = cx.edit(|p| {
                super::Guard::Action(s.version).check(p, view)?;
                if !s.matches(p) {
                    return Err(stale());
                }
                let (owner, ids) = under(p, s, n, bounds)?;
                ed_map::session::select(p, owner, &ids, sb_contract::list::SelectMode::Replace)?;
                Ok(ids.len())
            })?;
            let key = if count == 0 {
                "MAP_Navigation_Generate_Selected_Under_None"
            } else {
                "MAP_Navigation_Generate_Selected_Under"
            };
            s.message = Some(cx.shared().get::<Localization>().format(key, &[&count, &model.model_id]));
            return Ok(None);
        }
        GenerationEdit::Model { target, selection } => (selection, Scope::Selected, Some(target)),
        GenerationEdit::Regenerate { selection } => (selection, Scope::Regenerate, None),
    };
    super::legacy_parts::ready(cx, s)?;
    s.generation.options.check()?;
    let mut input = cx.read(|p| Input::read(p, view, s, scope, Some(&selection)))?;
    let mut step = None;
    let (data, entry, message) = if let Some((replace, tolerance)) = legacy {
        let change = legacy::model(cx, s, &mut input, replace, tolerance)?;
        s.nvm = Default::default();
        step = change.step;
        (change.data, change.entry, change.message)
    } else if let Some(dest) = dest {
        let change = modern::model(cx, s, &mut input, dest)?;
        (change.data, Some(change.n), change.message)
    } else {
        let (data, message) = match s.source.body.game() {
            Game::Havok => modern::regenerate(cx, s, &mut input)?,
            Game::Ngp => ngp::regenerate(cx, s, &mut input)?,
            _ => return Err(AppError::unsupported("Whole-map regeneration for this game")),
        };
        (data, None, message)
    };
    s.pick = None;
    s.link_start = None;
    s.gates = None;
    s.triangle = None;
    s.stitch = None;
    s.message = Some(message);
    Ok(Some(Change { data, entry, stamp: input.stamp, step }))
}

pub fn draw(cx: &TaskContext, view: u32, s: &mut Session, overlay: &mut scene::Overlay) -> Result<()> {
    if !s.display.shown || !s.generation.options.show_blockers || s.generation.tags.is_empty() {
        return Ok(());
    }
    let mut input = cx.read(|p| Input::read(p, view, s, Scope::Blockers, None))?;
    let mut geometry = Geometry::read(cx, &mut input, Game::Havok, false, false)?;
    let [r, g, b] = display::line_colour(OverlayLayer::Blockers);
    let color = [r, g, b, (u16::from(s.display.opacity) * 255 / 100) as u8];
    for part in &input.parts {
        let bounds = if let Some(bounds) = part.blocker_bounds() {
            Some(bounds)
        } else {
            geometry.get(cx, &input.model, part)?.and_then(|l| BoundingBox::from_points(l.vertices.iter().copied()))
        };
        if let Some(bounds) = bounds {
            let blocker = extra::blocker(bounds, &part.world, 0.03);
            for &triangle in blocker.triangles().as_chunks::<3>().0 {
                overlay.triangles.push((triangle, color))
            }
        }
    }
    if s.cut_stamp.is_none() {
        s.cut_stamp = Some(input.stamp.maps)
    }
    Ok(())
}
