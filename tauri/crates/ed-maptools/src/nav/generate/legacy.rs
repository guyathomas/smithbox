//! Run Recast on upward-facing low collision in world space. The receiving format
//! decides which local transform, group mask and adjacency structures to build.
use super::{
    super::{legacy_parts, ngp, nvm, operation},
    Game, Geometry, Input, Session,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Matrix4x4;
use sb_navmesh::nav_generate;
use sb_settings::Localization;

pub fn model(
    cx: &TaskContext,
    s: &Session,
    input: &mut Input,
    replace: Option<usize>,
    tolerance: Option<f32>,
) -> Result<legacy_parts::Change> {
    let game = s.source.body.game();
    let mut geometry = Geometry::read(cx, input, game, false, false)?;
    let mut points = Vec::new();
    let mut groups = Vec::new();
    let mut missing = 0;
    for part in input.parts.iter().filter(|p| p.selected && !p.info.asset) {
        cx.check()?;
        groups.push(part.groups);
        if let Some(local) = geometry.get(cx, &input.model, part)? {
            points.extend(local.legacy(part, &Matrix4x4::IDENTITY));
        } else {
            missing += 1
        }
    }
    if points.len() < 3 {
        return Err(AppError::invalid(
            cx.shared().get::<Localization>().format("MAP_Navigation_Nvm_Generate_No_Collision", &[&missing]),
        ));
    }
    let mut params = s.generation.options.n.get()?;
    params.links = false;
    let generated = operation(cx, nav_generate::generate_polygons(&points, &params, &[]))?;
    cx.check()?;
    match game {
        Game::Nvm => nvm::models::generate(cx, s, replace, generated.polygons, groups[0], tolerance),
        Game::Ngp => ngp::models::generate(cx, s, replace, generated.polygons, &groups),
        _ => Err(AppError::unsupported("Not a legacy navigation mesh")),
    }
}
