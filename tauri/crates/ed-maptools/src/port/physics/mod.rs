//! Rigid object physics for pre-ER games. One intact, immobile model uses a single
//! translated collision. Fragments keep their names, local geometry and individual mass.
pub mod body;
mod convex;
mod legacy;

use super::{
    collision::{self as files, mesh::Mesh},
    config::Surfaces,
    game::Game,
};
use body::{missing, Input, Output};
use sb_collision::shapes;
use sb_containers::{Bnd4, DcxType};
use sb_contract::{AppError, Result};
use sb_havok::{HavokDocument, ObjectGraph, ObjectId};
use sb_hkgeom::{
    builders::{convex as shapes3, hkp},
    collision,
    hull::Hull,
    shapes::CompressedMesh,
};
use sb_io::{Matrix4x4, Vector3};

pub const DYNAMIC: &str = "/asset/aeg/aeg099/aeg099_200_l.geomhkxbnd.dcx";
pub const STATIC: &str = "/asset/aeg/aeg027/aeg027_000_l.geomhkxbnd.dcx";

pub struct Templates {
    pub fixed: HavokDocument,
    pub dynamic: HavokDocument,
    pub archive: Bnd4,
    pub compression: DcxType,
}
impl Templates {
    pub fn read(game: &Game) -> Result<Self> {
        let template = |path: &str, suffix: &str| -> Result<_> {
            let data =
                game.original(path)?.ok_or_else(|| AppError::not_found(format!("No physics template {path}")))?;
            let (binder, compression) = game.decode::<Bnd4>(&data)?;
            let file = binder
                .files
                .iter()
                .find(|f| f.name.as_ref().is_some_and(|s| s.to_ascii_lowercase().ends_with(suffix)))
                .ok_or_else(missing)?;
            let doc = files::read(game, file, None)?;
            Ok((doc, binder, compression))
        };
        let (dynamic, archive, compression) = template(DYNAMIC, "_1_l.hkx")?;
        Ok(Self { dynamic, archive, compression, fixed: template(STATIC, ".hkx")?.0 })
    }
}

pub struct Physics<'a> {
    pub templates: &'a Templates,
    pub surfaces: &'a Surfaces,
    pub notes: Vec<String>,
}

fn checked(target: HavokDocument, names: &[String]) -> Result<Vec<u8>> {
    let bytes = target.write()?;
    let back = HavokDocument::read(&bytes, target.profile, target.compendium.as_ref())?;
    let bodies = collision::bodies(&back.objects)?;
    if bodies.len() != names.len()
        || bodies.iter().zip(names).any(|(b, name)| b.shape.is_none() || b.name.as_deref() != Some(name))
    {
        return Err(AppError::invalid("Physics body names or shapes changed during serialization."));
    }
    Ok(bytes)
}

fn constraints(graph: &ObjectGraph) -> usize {
    graph
        .objects_of("hknpPhysicsSystemData")
        .map(|(_, s)| s.items("constraintCinfos").map_or(0, |v| v.len()))
        .sum::<usize>()
        + graph
            .objects_of("hkpPhysicsSystem")
            .map(|(_, s)| s.items("constraints").map_or(0, |v| v.len()))
            .sum::<usize>()
}

fn hull_mesh(mesh: &mut Mesh, hull: &Hull, transform: &Matrix4x4) {
    for face in hull.triangles() {
        mesh.vertices.extend(face.map(|v| v.transform(transform)));
        mesh.materials.push(0);
    }
}

impl Physics<'_> {
    fn mapped(&self, mesh: &mut Mesh) {
        for m in &mut mesh.materials {
            *m = self.surfaces.map(*m).0;
        }
    }

    fn fixed(&mut self, graph: &ObjectGraph, inputs: &[Input], name: &str, render: &[Vector3]) -> Result<Vec<u8>> {
        let mut mesh = Mesh::default();
        for input in inputs {
            let Some(id) = input.body.shape else { continue };
            let t = input.body.transform();
            if input.legacy && !hkp::is_supported(graph, id) {
                if let Some((hull, _)) = legacy::hull(graph, id, false, &mut self.notes)? {
                    hull_mesh(&mut mesh, &hull, &t);
                } else {
                    self.notes.push(format!("No hull for {}.", input.name));
                }
                continue;
            }
            mesh.append(graph, id, t, true)?;
        }
        if mesh.materials.is_empty() && !render.is_empty() {
            let mut popular = 0;
            if let [input] = inputs {
                if let Some(id) = input.body.shape.filter(|&id| shapes::is_compressed_mesh(graph, id)) {
                    let compressed = CompressedMesh::read(graph, id)?;
                    let materials = shapes::materials_by_key(graph, id, compressed.bits_per_key)?;
                    let mut counts = std::collections::BTreeMap::<u32, usize>::new();
                    for id in materials.values() {
                        *counts.entry(*id).or_default() += 1;
                    }
                    if let Some((&id, _)) = counts.iter().max_by_key(|(_, n)| **n) {
                        popular = id;
                    }
                }
            }
            if !render.len().is_multiple_of(3) {
                return Err(AppError::invalid("The render mesh ended mid-triangle."));
            }
            mesh.vertices = render.to_vec();
            mesh.materials = vec![popular; render.len() / 3];
            self.notes.push("Rebuilt missing collision triangles from the intact render mesh.".into());
        }
        mesh.bounds()?;
        self.mapped(&mut mesh);
        let mut doc = self.templates.fixed.clone();
        mesh.build(&mut doc, "000")?;
        let body = shapes::template_body(&doc.objects)?.ok_or_else(missing)?;
        body.at.record_mut(&mut doc.objects).ok_or_else(missing)?.set("name", name.to_owned())?;
        self.notes.push(format!("Built a single fixed body from {} triangles.", mesh.materials.len()));
        checked(doc, &[name.to_owned()])
    }

    fn shape(&mut self, source: &ObjectGraph, input: &Input, to: &mut ObjectGraph) -> Result<Option<ObjectId>> {
        let Some(id) = input.body.shape else { return Ok(None) };
        let mass = if input.mass > 0. { input.mass } else { 1. };
        let hull = if input.legacy { legacy::hull(source, id, true, &mut self.notes)? } else { None };
        if input.kind != 2 {
            let mut mesh = Mesh::default();
            if input.legacy && !hkp::is_supported(source, id) {
                if let Some((hull, _)) = &hull {
                    hull_mesh(&mut mesh, hull, &Matrix4x4::IDENTITY);
                }
            } else {
                mesh.append(source, id, Matrix4x4::IDENTITY, true)?;
            }
            if !mesh.materials.is_empty() {
                self.mapped(&mut mesh);
                let mut fixed = self.templates.fixed.clone();
                if mesh.build(&mut fixed, "000").is_ok() {
                    let shape = shapes::template_body(&fixed.objects)?.and_then(|b| b.shape).ok_or_else(missing)?;
                    return Ok(Some(hkp::copy_object(&fixed.objects, shape, to)?));
                }
            }
        }
        if !input.legacy {
            return convex::shape(source.get(id).ok_or_else(missing)?, to, mass);
        }
        let Some((hull, simplified)) = hull else { return Ok(None) };
        if hull.vertices.len() > 252 || hull.faces.len() > 255 {
            return Ok(None);
        }
        if let Some(bounds) = (!simplified).then(|| hull.as_box()).flatten() {
            return Ok(Some(shapes3::build_box(to, &bounds, mass)?));
        }
        let flags = self
            .templates
            .dynamic
            .objects
            .objects_of("hknpConvexPolytopeShape")
            .next()
            .and_then(|(_, shape)| shape.int("flags").ok());
        Ok(Some(shapes3::build_convex(to, &hull, mass, flags)?))
    }

    pub fn convert(
        &mut self,
        source: &HavokDocument,
        rename: &dyn Fn(&str) -> String,
        single: Option<&str>,
        render: &[Vector3],
    ) -> Result<Vec<u8>> {
        let graph = &source.objects;
        let mut inputs =
            collision::bodies(graph)?.into_iter().map(|b| Input::read(graph, b, rename)).collect::<Result<Vec<_>>>()?;
        if inputs.is_empty() {
            return Err(AppError::invalid("No physics bodies."));
        }
        if let [input] = inputs.as_mut_slice() {
            if let Some(name) = single {
                input.name = name.to_owned();
            }
            if input.kind == 0
                && input
                    .body
                    .shape
                    .is_some_and(|id| shapes::is_decodable_mesh(graph, id) || hkp::is_supported(graph, id))
            {
                return self.fixed(graph, &inputs, &inputs[0].name, render);
            }
        }
        if let Some(name) = single.filter(|_| inputs.iter().all(|i| i.kind != 2)) {
            return self.fixed(graph, &inputs, name, render);
        }
        let mut target = self.templates.dynamic.clone();
        let mut output = Output::reset(&mut target.objects)?;
        for input in &inputs {
            let Some(id) = self.shape(graph, input, &mut target.objects)? else {
                self.notes.push(format!("No supported shape for body {}. Skipped it.", input.name));
                continue;
            };
            output.add(&mut target.objects, input, id)?;
        }
        let constraints = constraints(graph);
        if constraints != 0 {
            self.notes.push(format!("Left out {constraints} constraints."));
        }
        if output.names.is_empty() {
            return Err(AppError::invalid("No physics bodies could be converted."));
        }
        checked(target, &output.names)
    }
}
