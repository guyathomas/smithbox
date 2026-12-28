//! Create from the model's current FLVER. The source vertices are in model
//! space. Each destination can have an independent body transform and motion.
use super::{
    files::{stale, Files, Layer},
    template,
};
use sb_assets::flver::flver2::Flver2;
use sb_collision::{
    flver::{self, ModelMesh},
    shapes::{self, Mesh, Replaceable, ShapeKind},
    simplify,
    weld::WeldedMesh,
};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_havok::{HavokDocument, ObjectGraph};
use sb_hkgeom::{
    builders::materials,
    collision::{bodies, Body},
};
use sb_io::Vector3;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS, Copy, Clone, PartialEq, Eq)]
pub enum Kind {
    CompressedMesh,
    Box,
    ConvexHull,
}
impl From<Kind> for ShapeKind {
    fn from(value: Kind) -> Self {
        match value {
            Kind::CompressedMesh => Self::CompressedMesh,
            Kind::Box => Self::Box,
            Kind::ConvexHull => Self::ConvexHull,
        }
    }
}
impl From<ShapeKind> for Kind {
    fn from(value: ShapeKind) -> Self {
        match value {
            ShapeKind::CompressedMesh => Self::CompressedMesh,
            ShapeKind::Box => Self::Box,
            ShapeKind::ConvexHull => Self::ConvexHull,
        }
    }
}

#[derive(Serialize, TS)]
pub struct BodyOption {
    pub name: Option<String>,
    pub shape: Option<String>,
    pub motion: Option<String>,
    pub template: bool,
    pub current: Kind,
    pub kinds: Vec<Kind>,
    pub dynamic: bool,
}
impl BodyOption {
    pub fn of(graph: &ObjectGraph, body: &Body) -> Result<Self> {
        let how = shapes::can_replace_body(graph, body);
        let kinds = match (how, body.shape) {
            (Some(Replaceable::FromItsOwn), Some(shape)) => {
                shapes::buildable_kinds(graph, shape).iter().copied().map(Kind::from).collect()
            }
            (Some(Replaceable::FromTemplate), _) => vec![Kind::CompressedMesh],
            _ => vec![],
        };
        Ok(Self {
            name: shapes::body_name(graph, body.at).map(str::to_owned),
            shape: body.shape.and_then(|s| graph.get(s)).map(|s| s.ty().to_string()),
            motion: shapes::body_motion(graph, body.at),
            template: how == Some(Replaceable::FromTemplate),
            current: body
                .shape
                .map(|s| shapes::shape_kind(graph, s))
                .transpose()?
                .map_or(Kind::CompressedMesh, Kind::from),
            dynamic: shapes::is_dynamic(graph, body.at),
            kinds,
        })
    }
}

#[derive(Serialize, TS)]
pub struct SourceMesh {
    pub material: String,
    pub parsed: Option<u32>,
    pub triangles: usize,
}
pub struct Source {
    pub flver: Arc<Flver2>,
    meshes: Vec<ModelMesh>,
}

#[derive(Serialize, Deserialize, TS, PartialEq)]
pub struct Reduce {
    pub target: f32,
    pub error: f32,
    pub locked: bool,
}

#[derive(Serialize, Deserialize, TS, PartialEq)]
pub struct MeshOptions {
    pub meshes: Vec<usize>,
    pub material: u32,
    pub simplify: Option<Reduce>,
}
#[derive(Serialize, Deserialize, TS)]
pub struct LayerTarget {
    pub layer: Layer,
    pub body: usize,
    pub shape: Kind,
}

pub struct Geometry {
    pub options: MeshOptions,
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[i32; 3]>,
    pub materials: Vec<u32>,
    pub before: usize,
}

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

impl Source {
    pub fn new(game: ProjectType, flver: Arc<Flver2>) -> Result<Self> {
        let meshes =
            flver::from_flver2(&flver, !matches!(game, ProjectType::NR | ProjectType::DS1 | ProjectType::DS1R))?;
        Ok(Self { flver, meshes })
    }

    pub fn list(&self) -> Vec<SourceMesh> {
        self.meshes
            .iter()
            .map(|m| SourceMesh {
                material: m.material.clone(),
                parsed: materials::parse(&m.material),
                triangles: m.corners.len() / 3,
            })
            .collect()
    }

    pub fn build(&self, options: MeshOptions) -> Result<Geometry> {
        let mut selected = vec![false; self.meshes.len()];
        for &i in &options.meshes {
            let flag = selected.get_mut(i).ok_or_else(stale)?;
            if *flag {
                return Err(AppError::invalid("Repeated FLVER mesh index"));
            }
            *flag = true;
        }
        let mut result = WeldedMesh::default();
        for (mesh, active) in self.meshes.iter().zip(selected) {
            if active {
                result.add(&mesh.corners, None, materials::parse(&mesh.material).unwrap_or(options.material))
            }
        }
        let before = result.triangles.len();
        if before == 0 || result.vertices.iter().any(|&v| !finite(v)) {
            return Err(AppError::invalid("No valid triangles in the selected meshes"));
        }
        let (vertices, triangles, materials) = if let Some(reduce) = &options.simplify {
            if !(1.0..=100.0).contains(&reduce.target) || !reduce.error.is_finite() || reduce.error < 0.001 {
                return Err(AppError::invalid("Invalid simplification target or error"));
            }
            let settings = simplify::Settings {
                target_ratio: reduce.target / 100.0,
                max_error: reduce.error,
                lock_borders: reduce.locked,
            };
            let simple = simplify::simplify(&result.vertices, &result.triangles, &result.materials, &settings)?;
            if simple.triangles.is_empty() {
                return Err(AppError::invalid("Simplification removed every triangle"));
            }
            (simple.vertices, simple.triangles, simple.materials)
        } else {
            (result.vertices, result.triangles, result.materials)
        };
        Ok(Geometry { options, vertices, triangles, materials, before })
    }
}

impl Geometry {
    fn build(
        &self,
        cx: &TaskContext,
        files: &Files,
        target: &LayerTarget,
        allow_dynamic: bool,
        template_name: &mut Option<String>,
    ) -> Result<HavokDocument> {
        let slot = files.slot(target.layer)?;
        let (source, body) = if let Some(source) = slot.document() {
            let body = bodies(&source.objects)?.into_iter().nth(target.body).ok_or_else(stale)?;
            (source, body)
        } else {
            if slot.path.is_none() || slot.error.is_some() || target.body != 0 {
                return Err(stale());
            }
            let missing = || AppError::refused(format!("No layer to use as a template for {}", slot.name));
            let source = files.slot(target.layer.other())?.original().ok_or_else(missing)?;
            let body = shapes::replaceable_body(&source.objects)?.ok_or_else(missing)?;
            (source, body)
        };
        let info = BodyOption::of(&source.objects, &body)?;
        if !info.kinds.contains(&target.shape) {
            return Err(AppError::refused(format!("Unsupported body for {}", slot.name)));
        }
        if !allow_dynamic && info.dynamic && info.kinds.len() > 1 && target.shape == Kind::CompressedMesh {
            return Err(AppError::refused(
                "A compressed mesh cannot replace this dynamic body with the current settings",
            ));
        }
        let inverse =
            body.transform().invert().ok_or_else(|| AppError::invalid("Singular collision body transform"))?;
        let vertices = self.vertices.iter().map(|v| v.transform(&inverse)).collect::<Vec<_>>();
        if vertices.iter().any(|&v| !finite(v)) {
            return Err(AppError::invalid("Invalid body-local geometry"));
        }
        let mesh = Mesh { vertices: &vertices, triangles: &self.triangles, materials: &self.materials };
        let mut doc = source.as_ref().clone();
        let graph = &mut doc.objects;
        let failed = || AppError::refused(format!("Could not build the requested shape in {}", slot.name));
        let built = if info.template {
            let donor = template::find(cx)?;
            *template_name = Some(donor.name);
            shapes::build_shape_from_template(graph, &donor.graph.objects, donor.shape, mesh)?
        } else {
            let mass = shapes::body_mass(graph, &body);
            shapes::build_shape(graph, body.shape.ok_or_else(stale)?, target.shape.into(), mesh, mass)?
        }
        .ok_or_else(failed)?;
        if !shapes::set_shape(graph, body.at, built.shape)? {
            return Err(failed());
        }
        Ok(doc)
    }

    pub fn apply(
        &self,
        cx: &TaskContext,
        files: &Files,
        targets: &[LayerTarget],
        allow_dynamic: bool,
    ) -> Result<(Files, Option<String>)> {
        if targets.is_empty() || targets.len() > 2 || targets.len() == 2 && targets[0].layer == targets[1].layer {
            return Err(AppError::invalid("Choose one or both collision layers"));
        }
        let mut after = files.clone();
        let mut template = None;
        for target in targets {
            cx.check()?;
            after.set(target.layer, self.build(cx, files, target, allow_dynamic, &mut template)?)?;
        }
        Ok((after, template))
    }
}
