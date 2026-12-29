//! Translate one 2014 or hkp body to the ER dynamic template. The destination stores
//! material, motion properties and private drag properties per body, even when values match.
use sb_collision::shapes;
use sb_contract::{AppError, Result};
use sb_havok::{ObjectGraph, ObjectId, Record};
use sb_hkgeom::collision::{Body, BodyRef};
use sb_io::Quaternion;
use std::collections::BTreeSet;

pub fn missing() -> AppError {
    AppError::invalid("The physics template is missing a body, material or motion properties.")
}

pub struct Input<'a> {
    pub body: Body,
    pub record: &'a Record,
    pub legacy: bool,
    pub kind: u8,
    pub mass: f32,
    pub name: String,
    pub material: Option<&'a Record>,
    pub properties: Option<&'a Record>,
}

impl<'a> Input<'a> {
    pub fn read(graph: &'a ObjectGraph, body: Body, rename: &dyn Fn(&str) -> String) -> Result<Self> {
        let record = body.at.record(graph).ok_or_else(missing)?;
        let name = rename(shapes::body_name(graph, body.at).unwrap_or_default());
        let legacy = matches!(body.at, BodyRef::RigidBody(_));
        let (kind, inverse, material, properties) = match body.at {
            BodyRef::RigidBody(_) => {
                let motion = record.record("motion")?;
                let kind = match motion.int::<u8>("type")? {
                    0 | 5 => 0,
                    4 => 1,
                    _ => 2,
                };
                (kind, motion.vector4("inertiaAndMassInv")?.w, Some(record.record("material")?), Some(motion))
            }
            BodyRef::System { system, .. } => {
                let system = graph.get(system).ok_or_else(missing)?;
                let material = system.list::<Record>("materials")?.get(record.int::<u16>("materialId")? as usize);
                let motion = system.list::<Record>("motionCinfos")?.get(record.int::<u32>("motionId")? as usize);
                let inverse = motion.map(|m| m.f32("inverseMass")).transpose()?.unwrap_or(0.);
                let kind = if motion.is_none() {
                    0
                } else if inverse > 0. {
                    2
                } else {
                    1
                };
                let props = if let Some(m) = motion {
                    system.list::<Record>("motionProperties")?.get(m.int::<u16>("motionPropertiesId")? as usize)
                } else {
                    None
                };
                (kind, inverse, material, props)
            }
        };
        let mass = if kind == 2 && inverse > 0. { 1. / inverse } else { 0. };
        Ok(Self { body, record, legacy, kind, mass, name, material, properties })
    }

    fn transfer(&self, material: &mut Record, properties: &mut Record) -> Result<()> {
        if let Some(m) = self.material {
            for key in ["dynamicFriction", "staticFriction", "restitution"] {
                let source = if self.legacy && key != "restitution" { "friction" } else { key };
                material.set(key, m.f32(source)?)?;
            }
        }
        if let Some(p) = self.properties {
            if self.legacy {
                if self.kind == 2 {
                    let factor = p.f32("gravityFactor")?;
                    if factor > 0. {
                        properties.set("gravityFactor", factor)?;
                    }
                    let state = p.record("motionState")?;
                    for field in ["linearDamping", "angularDamping"] {
                        properties.set(field, state.f32(field)?)?;
                    }
                }
            } else {
                for field in [
                    "gravityFactor",
                    "timeFactor",
                    "maxLinearSpeed",
                    "maxAngularSpeed",
                    "linearDamping",
                    "angularDamping",
                ] {
                    properties.set(field, p.f32(field)?)?;
                }
            }
        }
        Ok(())
    }
}

pub struct Output {
    system: ObjectId,
    body: Record,
    material: Record,
    properties: Record,
    pub names: Vec<String>,
}

impl Output {
    pub fn reset(graph: &mut ObjectGraph) -> Result<Self> {
        let system = graph.objects_of("hknpPhysicsSystemData").next().ok_or_else(missing)?.0;
        let data = graph.get_mut(system).ok_or_else(missing)?;
        let mut take = |key: &str| -> Result<Record> {
            let list = data.list_mut::<Record>(key)?;
            let first = list.first().ok_or_else(missing)?.clone();
            list.clear();
            Ok(first)
        };
        let body = take("bodyCinfos")?;
        let material = take("materials")?;
        let properties = take("motionProperties")?;
        data.list_mut::<Record>("constraintCinfos")?.clear();
        Ok(Self { system, body, material, properties, names: vec![] })
    }

    pub fn add(&mut self, graph: &mut ObjectGraph, source: &Input, shape: ObjectId) -> Result<()> {
        let mut body = self.body.clone();
        let mut material = self.material.clone();
        let mut properties = self.properties.clone();
        let index = u16::try_from(self.names.len()).map_err(|_| AppError::invalid("Too many physics bodies."))?;
        copy_drag(graph, &mut body)?;
        body.set("shape", shape)?;
        body.set("name", source.name.clone())?;
        body.set("motionType", source.kind)?;
        body.set("mass", source.mass)?;
        if source.legacy {
            body.set("position", source.body.position.extend(1.))?;
            let q = source.body.orientation;
            let squared = q.length_squared();
            if !squared.is_finite() {
                return Err(AppError::invalid("The body has an invalid orientation."));
            }
            body.set("orientation", if squared < 1e-6 { Quaternion::IDENTITY } else { q.normalize() })?;
        } else {
            body.set("position", source.record.vector4("position")?)?;
            body.set("orientation", source.record.quaternion("orientation")?)?;
        }
        body.set("materialId", index)?;
        body.set("motionPropertiesId", index)?;
        source.transfer(&mut material, &mut properties)?;
        let system = graph.get_mut(self.system).ok_or_else(missing)?;
        system.list_mut::<Record>("bodyCinfos")?.push(body);
        system.list_mut::<Record>("materials")?.push(material);
        system.list_mut::<Record>("motionProperties")?.push(properties);
        self.names.push(source.name.clone());
        Ok(())
    }
}

fn copy_drag(graph: &mut ObjectGraph, body: &mut Record) -> Result<()> {
    if let Some(id) = body.pointer("dragProperties")? {
        let properties = graph.get(id).ok_or_else(missing)?.clone();
        body.set("dragProperties", graph.add(properties))?;
    }
    Ok(())
}

pub fn unshare(graph: &mut ObjectGraph) -> Result<usize> {
    let mut seen = BTreeSet::new();
    let mut changed = 0;
    for body in sb_hkgeom::collision::bodies(graph)? {
        let mut record = body.at.record(graph).ok_or_else(missing)?.clone();
        if let Some(id) = record.pointer("dragProperties")? {
            if !seen.insert(id) {
                copy_drag(graph, &mut record)?;
                *body.at.record_mut(graph).ok_or_else(missing)? = record;
                changed += 1;
            }
        }
    }
    Ok(changed)
}
