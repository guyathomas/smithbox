//! DS2 keeps the MSB part list intact for whole-map regeneration. Each triangle retains
//! the NvmGroup of the collision it came from. Edited and selected pieces can seed islands.

use super::{
    super::{
        data::{Edited, Game},
        operation, Session,
    },
    geometry::Geometry,
    sources::Input,
};
use indexmap::IndexSet;
use sb_contract::{AppError, Result, TaskContext};
use sb_navmesh::nav_generate::ngp;
use sb_settings::Localization;

pub fn regenerate(cx: &TaskContext, s: &Session, source: &mut Input) -> Result<(Edited, String)> {
    let options = &s.generation.options;
    let text = cx.shared().get::<Localization>();
    let original = s.source.ngp()?;
    let mut geometry = Geometry::read(cx, source, Game::Ngp, options.high, true)?;
    let mut input = ngp::Input {
        parameters: options.n.get()?,
        seed_from_current: options.seed_from_current,
        keep_meshes: options.keep_models,
        keep_flags: options.keep_face_data,
        mark_steep: options.mark_steep,
        steep_slope: options.steep_slope,
        seeds: std::mem::take(&mut source.seeds),
        mesh_groups: std::mem::take(&mut source.mesh_groups),
        ..Default::default()
    };
    input.parameters.links = false;
    let mut missing = IndexSet::new();
    let mut seeds = Vec::new();
    for part in &source.parts {
        let Some(local) = geometry.get(cx, &source.model, part)? else {
            missing.insert(part.info.model.clone());
            continue;
        };
        let seed = options.seed_new && (part.selected || local.changed);
        if seed {
            seeds.push(part.info.name.clone());
        }
        input.add(&local.legacy(part, &source.to_local), part.group_bit(), seed);
    }
    if !seeds.is_empty() {
        tracing::info!("{}", text.format("MAP_Navigation_Ngp_Regen_Seed_Parts", &[&seeds.join(", ")]))
    }
    super::missing(&text, missing);
    if input.triangles.is_empty() {
        return Err(AppError::invalid(text.get("MAP_Navigation_Ngp_Regen_Error_Input")));
    }
    cx.progress(1, 3)?;
    let (mut ngp, r) = operation(cx, ngp::run(&original.ngp, &input))?;
    cx.progress(2, 3)?;
    let count = source.ladders.len();
    let mut extra = String::new();
    if count > 0 {
        let (with_ladders, l) = ngp::with_ladders(ngp, std::mem::take(&mut source.ladders));
        ngp = with_ladders;
        extra = text.format("MAP_Navigation_Ngp_Regen_Ladders_Done", &[&count, &l.both, &l.one, &l.failed]);
    }
    let mut message = text.format(
        "MAP_Navigation_Ngp_Regen_Done",
        &[
            &r.generated,
            &r.kept,
            &r.seeds_placed,
            &r.seeds,
            &r.mesh_faces.iter().flatten().count(),
            &r.kept_as_before(),
            &r.by_current,
            &r.by_collision,
            &r.by_spread,
            &r.dropped,
            &r.flags_kept,
            &r.steep,
            &original.ngp.gates.len(),
            &ngp.gates.len(),
            &seeds.len(),
            &r.seeded_by_collision,
            &r.by_nearest,
        ],
    );
    if !extra.is_empty() {
        message.push(' ');
        message += &extra
    }
    let mut next = original.clone();
    next.ngp = ngp;
    cx.progress(3, 3)?;
    Ok((Edited::Ngp(Box::new(next)), message))
}
