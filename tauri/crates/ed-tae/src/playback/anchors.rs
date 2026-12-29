//! A dummy poly ID can identify more than one point on the body. On
//! equipment the point is expressed relative to the current weapon grip.
use super::resolve::{Shape, Visual};
use ed_preview::animation::{Actor, Drive};
use sb_contract::{Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_project::{
    locators::models,
    project_model::{containers_game, read_options, ProjectModel},
};
use sb_resources::animation_data::ModelRig;
use sb_settings::Settings;
use std::collections::HashMap;

#[derive(Default)]
pub struct Anchors {
    held: HashMap<usize, HashMap<i32, Vec<Vector3>>>,
    center: Option<usize>,
    fallback: Vector3,
}

fn read(model: &ProjectModel, name: &str, settings: &Settings) -> Result<Option<ModelRig>> {
    let Some(path) = models::part(model, name).container(model) else { return Ok(None) };
    let Some(bytes) = model.files.fs().try_read(&path)? else { return Ok(None) };
    let game = model.descriptor.project_type;
    let options = read_options(containers_game(game)?, settings);
    Ok(ModelRig::read(game, bytes.to_vec(), name, &options)?)
}

impl Anchors {
    pub fn load(cx: &TaskContext, model: &ProjectModel, actor: &Actor) -> Result<Self> {
        let settings = cx.shared().get::<Settings>();
        let mut result = Self {
            center: ["Spine1", "Spine", "Pelvis", "Master"]
                .iter()
                .find_map(|name| actor.rig.nodes().iter().position(|node| node.name == *name)),
            fallback: actor.bounds().map_or(Vector3::ZERO, |bounds| bounds.center()),
            ..Self::default()
        };
        for (source, part) in actor.appearance.parts.iter().enumerate() {
            if part.hand.is_none() {
                continue;
            }
            cx.check()?;
            let rig = match read(model, &part.name, &settings) {
                Ok(Some(rig)) => rig,
                Ok(None) => continue,
                Err(err) => {
                    tracing::warn!("Couldn't read dummy polys of {}: {err}", part.name);
                    continue;
                }
            };
            let points = result.held.entry(source).or_default();
            for dummy in &rig.dummies {
                let world = dummy
                    .node
                    .and_then(|i| rig.nodes().get(i))
                    .map_or(dummy.offset, |n| dummy.offset * n.reference_world);
                points.entry(dummy.reference_id).or_default().push(world.translation());
            }
        }
        Ok(result)
    }
}

pub struct Posed<'a> {
    pub points: &'a Anchors,
    pub actor: &'a Actor,
    pub drive: Option<&'a Drive>,
}

impl Posed<'_> {
    pub fn root(&self) -> Matrix4x4 {
        self.drive.map_or(Matrix4x4::IDENTITY, |d| d.animator.root_motion())
    }

    pub fn node(&self, index: usize) -> Option<Matrix4x4> {
        let rig = &self.actor.rig;
        let animated = self.drive.and_then(|d| d.animator.nodes().get(index)).copied();
        animated.or_else(|| rig.nodes().get(index).map(|n| n.reference_world))
    }

    fn center(&self) -> Vector3 {
        self.points.center.and_then(|index| self.node(index)).map_or(self.points.fallback, |m| m.translation())
    }

    pub fn at(&self, id: i32, weapon: Option<usize>) -> Vec<Matrix4x4> {
        if id < 0 {
            return vec![Matrix4x4::from_translation(self.center())];
        }
        if let Some((attach, positions)) =
            weapon.and_then(|part| Some((self.actor.part_world(part)?, self.points.held.get(&part)?.get(&id)?)))
        {
            return positions.iter().map(|&p| Matrix4x4::from_translation(p) * attach).collect();
        }
        self.actor
            .rig
            .dummies
            .iter()
            .filter(|d| d.reference_id == id)
            .map(|d| d.node.and_then(|i| self.node(i)).map_or(d.offset, |world| d.offset * world))
            .collect()
    }

    pub fn anchor(&self, visual: &Visual, ignore_angle: bool) -> Option<Matrix4x4> {
        let Shape { dummy, weapon, .. } = *visual.shapes.first()?;
        let first = *self.at(dummy, weapon).first()?;
        Some(if ignore_angle { Matrix4x4::from_translation(first.translation()) } else { first })
    }
}
