//! MQB types 189 and 190 animate materials whose positions and normals
//! are stored in textures. These are the actor's own material records,
//! so a second instance of the same FLVER can play a different frame.
use crate::{
    core::{resource_types::MODEL, Content, Event, Timeline},
    ui::scene::Scene,
};
use sb_render::{
    flver_materials::{LoadedMaterial, MaterialTexture},
    resources::{Kind, Kinds, LoadOptions, Pool, Use},
    textures::TextureResource,
};
use sb_resources::material_definitions::Deformer;
use sb_scripts::mqb::{ParameterValue, PointValue};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const TEXTURE: i32 = 189;
const PLAY: i32 = 190;
const POSITION: &str = "[CS]VertexAnimationTransfer";
const NORMAL: &str = "[CS]VertexAnimationNormal";

fn text<'a>(e: &'a Event, key: &str) -> Option<&'a str> {
    let p = e.data.parameters.iter().find(|p| p.name == key)?;
    if let ParameterValue::String(s) = &p.value {
        Some(s)
    } else {
        None
    }
}
fn slot(e: &Event) -> Option<MaterialTexture> {
    match text(e, "paramName")? {
        name if name.eq_ignore_ascii_case(POSITION) => Some(MaterialTexture::VatPosition),
        name if name.eq_ignore_ascii_case(NORMAL) => Some(MaterialTexture::VatNormal),
        _ => None,
    }
}
fn texture(e: &Event) -> Option<&str> {
    text(e, "dstTexName").filter(|s| !s.is_empty())
}
fn covers(e: &Event, name: &str, frame: f32) -> bool {
    let start = e.data.start_frame as f32;
    frame >= start
        && frame < start + e.data.duration.max(1) as f32
        && text(e, "materialName").is_none_or(|n| n.is_empty() || n.eq_ignore_ascii_case(name))
}
pub(super) fn value(e: &Event, frame: f32) -> f32 {
    let Some(parameter) = e.data.parameters.iter().find(|p| p.name == "playFrameValue") else {
        return 0.;
    };
    let Some(sequence) = parameter.sequences.iter().find(|s| !s.points.is_empty()) else {
        return match &parameter.value {
            ParameterValue::Bool(v) => f32::from(u8::from(*v)),
            ParameterValue::Byte(v) => f32::from(*v),
            ParameterValue::SByte(v) => f32::from(*v),
            ParameterValue::Short(v) => f32::from(*v),
            ParameterValue::Int(v) => *v as f32,
            ParameterValue::UInt(v) => *v as f32,
            ParameterValue::Float(v) => *v,
            ParameterValue::String(v) => v.parse().unwrap_or_default(),
            _ => 0.,
        };
    };
    let points = &sequence.points;
    let number = |v| match v {
        PointValue::Byte(v) => f32::from(v),
        PointValue::UInt(v) => v as f32,
        PointValue::Float(v) => v,
    };
    let at = frame - e.data.start_frame as f32;
    if at <= points[0].unk08 as f32 {
        return number(points[0].value);
    }
    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if at > b.unk08 as f32 {
            continue;
        }
        let span = b.unk08 as f32 - a.unk08 as f32;
        let t = if span > 0. { (at - a.unk08 as f32) / span } else { 1. };
        return number(a.value) + (number(b.value) - number(a.value)) * t;
    }
    number(points[points.len() - 1].value)
}

#[derive(Default, Clone)]
pub(super) struct Animation {
    textures: Vec<Arc<Event>>,
    plays: Vec<Arc<Event>>,
}

fn owner<'a>(scene: &'a Scene<'_>, mut t: &'a Timeline) -> Option<u32> {
    for _ in 0..16 {
        t = scene.cut.parent_of(t)?;
        if let Some(event) = t.events.iter().find(|e| scene.content.is_kind(e, MODEL)) {
            return event.resource.id();
        }
    }
    None
}

impl Animation {
    pub fn read(scene: &Scene<'_>) -> HashMap<u32, Self> {
        let mut by_actor = HashMap::<u32, Self>::new();
        for t in &scene.cut.timelines {
            let actor = std::cell::OnceCell::new();
            for event in &t.events {
                let Some(kind @ (TEXTURE | PLAY)) = scene.content.resource_of(event).map(|r| r.kind()) else {
                    continue;
                };
                let Some(id) = *actor.get_or_init(|| owner(scene, t)) else {
                    break;
                };
                let animation = by_actor.entry(id).or_default();
                if kind == TEXTURE {
                    animation.textures.push(event.clone())
                } else {
                    animation.plays.push(event.clone())
                }
            }
        }
        by_actor
    }

    fn resolve(&self, name: &str, frame: f32) -> [Option<&str>; 2] {
        let mut textures = [None; 2];
        for e in self.textures.iter().filter(|e| covers(e, name, frame)) {
            match slot(e) {
                Some(MaterialTexture::VatPosition) => textures[0] = texture(e),
                Some(MaterialTexture::VatNormal) => textures[1] = texture(e),
                _ => {}
            }
        }
        textures
    }

    pub fn apply(animation: Option<&Self>, frame: f32, materials: &[Arc<LoadedMaterial>], pool: &Pool) {
        for material in materials {
            let source = material.material();
            if !source.definition.as_ref().is_some_and(|d| d.deformer == Deformer::VatFrame) {
                continue;
            }
            let name = source.own_name.as_deref().unwrap_or_default();
            let playing =
                animation.and_then(|a| a.plays.iter().rev().find(|e| covers(e, name, frame)).map(|event| (a, event)));
            let (textures, at) = playing.map_or(([None, None], 0.), |(a, e)| (a.resolve(name, frame), value(e, frame)));
            for (slot, name) in [MaterialTexture::VatPosition, MaterialTexture::VatNormal].into_iter().zip(textures) {
                material.set_texture(slot, name.map(|s| pool.find::<TextureResource>(s)));
            }
            material.set_animation_time(if at.is_finite() { at.clamp(0., 1.) } else { 0. });
        }
    }
}

pub(super) fn textures(content: &Content) -> HashSet<String> {
    content
        .cuts
        .iter()
        .flat_map(|cut| cut.events())
        .filter(|e| content.is_kind(e, TEXTURE) && slot(e).is_some())
        .filter_map(|e| texture(e).map(str::to_ascii_lowercase))
        .collect()
}
pub(super) fn load(pool: &Pool, cutscene: &str, names: &HashSet<String>) -> Vec<Use> {
    if names.is_empty() {
        return vec![];
    }
    let prefix = format!("/cutscene/{}_", cutscene.to_ascii_lowercase());
    let mut seen = HashSet::new();
    let files = pool
        .project()
        .locator
        .files()
        .iter()
        .filter_map(|file| {
            let path = file.path.as_str().to_ascii_lowercase();
            (path.starts_with(&prefix) && path.contains(".tpfbnd") && seen.insert(path)).then(|| file.path.clone())
        })
        .collect::<Vec<_>>();
    if files.is_empty() {
        tracing::info!("No vertex animation texture binders for {cutscene}");
        return vec![];
    }
    let options = LoadOptions {
        kinds: Kinds::of(Kind::Texture),
        only: Some(names.iter().collect()),
        job: Some(cutscene.to_owned()),
        ..Default::default()
    };
    let held = names.iter().map(|n| pool.find::<TextureResource>(n).acquire()).collect();
    pool.load_containers(files, &options);
    held
}
