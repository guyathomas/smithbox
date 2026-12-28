//! Additional viewport layers. A runtime cut is based on an asset's rendered bounds,
//! whereas the outer flight envelope comes from an hkaiNavVolume in a separate binder.

use super::{data::Source, display, Session};
use ed_map::{
    entities::{Places, Role},
    scene,
    session::{EntityKind, FileKind, MapSession},
};
use ed_param::bank::ParamBanks;
use sb_containers::{dcx, read_file_with, Bnd4};
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_fields::Value;
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::{Matrix4x4, Vector3};
use sb_maps::read::read_options;
use sb_navmesh::{
    nav_model::overlay::OverlayLayer,
    nav_rules::{
        volume::{Volume, MAX_TILES},
        NavBlocker,
    },
};
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use sb_settings::Settings;
use sb_viewport::BoundingBox;
use std::sync::Arc;

const PARAM: &str = "AssetEnvironmentGeometryParam";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    pub flag: i32,
    pub sets: u8,
}

pub fn asset_id(model: &str) -> Option<i32> {
    if model.len() != 10 || !model.get(..3)?.eq_ignore_ascii_case("AEG") || model.as_bytes()[6] != b'_' {
        return None;
    }
    let group = model.get(3..6)?.parse::<i32>().ok()?;
    let number = model.get(7..10)?.parse::<i32>().ok()?;
    Some(group * 1000 + number)
}

pub fn cut(project: &Project, model: &str) -> Option<Cut> {
    let id = asset_id(model)?;
    let doc = project.parts.get::<ParamBanks>().ok()?.primary.get(PARAM)?;
    let index = doc.rows_with_id(id).next()?;
    let param = doc.param();
    let value = |name| param.value(index, param.column(name)?).ok()?.to_i32().ok();
    let flag = value("navimeshFlag")?;
    let sets = if flag == 0 {
        0
    } else {
        match value("navimeshFlagApply").unwrap_or_default() {
            0 => 1,
            1 => 2,
            2 => 3,
            _ => 0,
        }
    };
    Some(Cut { flag, sets })
}

#[derive(Clone, PartialEq, Eq)]
pub struct Stamp {
    maps: Vec<(DocId, u64)>,
    param: Option<(DocId, Option<u32>)>,
}

impl Stamp {
    pub fn current(project: &Project) -> Result<Self> {
        let maps = project.parts.get::<MapSession>()?.maps().iter().map(|m| (m.id(), m.changes())).collect();
        let param = project
            .parts
            .get::<ParamBanks>()
            .ok()
            .and_then(|banks| banks.primary.get(PARAM))
            .map(|doc| (doc.id, project.documents().version(doc.id)));
        Ok(Self { maps, param })
    }

    pub fn matches(&self, project: &Project) -> bool {
        Self::current(project).is_ok_and(|stamp| &stamp == self)
    }
}

/// The bit order for the axes is X, Y, Z. Grow from the centre only after transforming.
pub fn blocker(bounds: BoundingBox, world: &Matrix4x4, margin: f32) -> NavBlocker {
    let (lo, hi) = (bounds.min, bounds.max);
    let mut corners: [Vector3; 8] = std::array::from_fn(|i| {
        Vector3::new(
            if i & 1 != 0 { hi.x } else { lo.x },
            if i & 2 != 0 { hi.y } else { lo.y },
            if i & 4 != 0 { hi.z } else { lo.z },
        )
        .transform(world)
    });
    if margin > 0. {
        let centre = corners.iter().fold(Vector3::ZERO, |sum, &c| sum + c) / 8.;
        for corner in &mut corners {
            let direction = *corner - centre;
            if direction.length_squared() > 1e-12 {
                *corner += direction.normalize() * margin;
            }
        }
    }
    NavBlocker::from_corners(&corners)
}

fn runtime(project: &Project, set: u8) -> Result<(Stamp, Vec<(BoundingBox, Matrix4x4)>)> {
    let stamp = Stamp::current(project)?;
    let mut boxes = Vec::new();
    if stamp.param.is_some() {
        for map in project.parts.get::<MapSession>()?.maps() {
            let places = Places::of(project, map);
            for (id, entity) in map.of_kind(EntityKind::Part) {
                if !matches!(entity.role(), Some(Role::Asset | Role::PrefabAsset)) {
                    continue;
                }
                let Ok(Value::String(model)) = map.value(id, "ModelName") else { continue };
                if cut(project, &model).is_none_or(|c| c.sets & set == 0) {
                    continue;
                }
                let Some(bounds) = scene::local_bounds(project, map.view(), id) else { continue };
                if bounds.max.x > bounds.min.x && bounds.max.z > bounds.min.z {
                    boxes.push((bounds, places.world_matrix(id)?));
                }
            }
        }
    }
    Ok((stamp, boxes))
}

fn envelope(cx: &TaskContext, source: &Source) -> Result<Vec<[Vector3; 2]>> {
    let id = &source.name;
    let model = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone()))?;
    let area = id.get(..3).ok_or_else(|| AppError::invalid("Invalid AC6 map name"))?;
    let path = VfsPath::new(&format!("/map/{area}/{id}/{id}.nvvhktbnd.dcx"))?;
    let Some(bytes) = model.files.fs().try_read(&path)? else { return Ok(Vec::new()) };
    cx.check()?;
    let options = read_options(model.descriptor.project_type, &cx.shared().get::<Settings>());
    let (binder, _) = read_file_with::<Bnd4>(&bytes, &options)?;
    let Some(file) =
        binder.files.iter().find(|f| f.name.as_ref().is_some_and(|n| n.to_ascii_lowercase().ends_with(".hkx")))
    else {
        return Ok(Vec::new());
    };
    let (data, _) = dcx::unwrap_dcx(&file.bytes, &options)?;
    let profile = HavokProfile::from_game("AC6").ok_or_else(|| AppError::unsupported("AC6 flight volume"))?;
    let document = HavokDocument::read(&data, profile, None)?;
    let Some((_, volume)) = document.objects.objects_of("hkaiNavVolume").next() else { return Ok(Vec::new()) };
    cx.check()?;
    Ok(Volume::read(volume)?.envelope(MAX_TILES)?)
}

fn volume_world(project: &Project, source: &Source) -> Result<Matrix4x4> {
    let map = project.parts.get::<MapSession>()?.map(source.id)?;
    let Some(root) = map.files().iter().find(|file| file.kind == FileKind::NVVA).and_then(|f| f.node) else {
        return Ok(Matrix4x4::IDENTITY);
    };
    let entry = map.entity(root)?.children().first().copied().unwrap_or(root);
    Places::of(project, map).world_matrix(entry)
}

pub fn draw(cx: &TaskContext, next: &mut Session, overlay: &mut scene::Overlay) -> Result<()> {
    next.cut_stamp = None;
    if !next.display.shown {
        return Ok(());
    }
    if next.display.layers.iter().any(|s| s == "RuntimeCuts") {
        let set = if next.display.o_set { 2 } else { 1 };
        let (stamp, boxes) = cx.read(|p| runtime(p, set))?;
        next.cut_stamp = Some(stamp);
        let [r, g, b] = display::line_colour(OverlayLayer::RuntimeCuts);
        let rgba = [r, g, b, (u16::from(next.display.opacity.max(40)) * 255 / 100) as u8];
        for (bounds, world) in boxes {
            for &tri in blocker(bounds, &world, 0.06).triangles().as_chunks::<3>().0 {
                overlay.triangles.push((tri, rgba));
            }
        }
    }
    if next.display.layers.iter().any(|s| s == "FlyingVolume") {
        if next.envelope.is_none() {
            next.envelope = Some(Arc::new(envelope(cx, &next.source)?));
        }
        let world = cx.read(|p| volume_world(p, &next.source))?;
        let [r, g, b] = display::line_colour(OverlayLayer::FlyingVolume);
        if let Some(lines) = &next.envelope {
            overlay.lines.extend(lines.iter().map(|[a, z]| (a.transform(&world), z.transform(&world), [r, g, b, 255])));
        }
    }
    Ok(())
}
