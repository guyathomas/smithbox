//! SDT's material graph stores texture slot IDs, blend selectors and tint parameters
//! in the MTD. The blend weights carried by vertices have their own channel layout.
use super::super::{
    config::{self, Config, Rule},
    game::leaf,
    manifest::Manifest,
    textures::{Job, Kind},
};
use super::{
    material::{base, param, template, texture_path},
    vertex, Converted, Pieces,
};
use sb_assets::{
    flver::{
        flver2::{Flver2, Material},
        LayoutMember, LayoutSemantic as S, LayoutType as T, Vertex, VertexColor,
    },
    matbin::Sampler,
    mtd::{Mtd, ParamValue},
};
use sb_contract::{AppError, Result};
use sb_io::{Vector2, Vector3, Vector4};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Weights {
    tint: Option<Vector3>,
    strength: Option<f32>,
    up: Option<Vector3>,
    hard: bool,
}

struct Slot<'a> {
    ty: &'a str,
    number: Option<usize>,
    role: &'static str,
    layer: usize,
    texture: &'a str,
    scale: Vector2,
}

fn parse(ty: &str) -> Option<(usize, &'static str, usize)> {
    let (_, suffix) = ty.rsplit_once("_Texture2D_")?;
    let (number, name) = suffix.split_once('_')?;
    let (kind, layer) = match name.split_once('_') {
        Some((v, n)) => (v, n.parse().ok()?),
        None => (name, 0),
    };
    if kind.is_empty() || !kind.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let role = match kind.trim_end_matches(|c: char| c.is_ascii_digit()).to_ascii_lowercase().as_str() {
        "albedomap" => "A",
        "normalmap" => "N",
        "metallicmap" => "M",
        "emissive" | "emissivemap" => "E",
        "blendmask" => "B",
        _ => "X",
    };
    Some((number.parse().ok()?, role, layer))
}

impl<'a> Slot<'a> {
    fn from(ty: &'a str, path: &'a str, scale: Vector2) -> Self {
        let texture = leaf(path);
        let texture = if texture.eq_ignore_ascii_case("3dsMax") { "" } else { texture };
        let (number, role, layer) = if let Some((number, role, layer)) = parse(ty) {
            (Some(number), role, layer)
        } else {
            let (role, layer) = config::layer(ty);
            (None, if matches!(role, "A" | "N" | "M" | "E") { role } else { "X" }, layer)
        };
        Self { ty, number, role, layer, texture, scale }
    }
    fn set(&self, sampler: &mut Sampler, aet: &str) {
        sampler.path = texture_path(aet);
        if self.scale != Vector2::ZERO && self.scale != Vector2::ONE {
            sampler.unk14 = self.scale;
        }
    }
}

struct Graph<'a> {
    mtd: Option<&'a Mtd>,
    shader: &'a str,
    prefix: &'a str,
    slots: Vec<Slot<'a>>,
    rule: Option<&'a Rule>,
}

impl<'a> Graph<'a> {
    fn new(mat: &'a Material, mtd: Option<&'a Mtd>, config: &'a Config) -> Self {
        let name = leaf(&mat.mtd);
        let shader = mtd.map_or("", |m| leaf(&m.shader_path));
        let extra = mtd.map_or(&[][..], |m| m.textures.as_slice());
        let mut seen = BTreeSet::new();
        let mut slots = vec![];
        for t in &mat.textures {
            let path = if t.path.is_empty() {
                extra.iter().find(|x| x.r#type == t.param_name).map_or("", |v| v.path.as_str())
            } else {
                &t.path
            };
            slots.push(Slot::from(&t.param_name, path, t.tiling_scale));
            seen.insert(t.param_name.to_lowercase());
        }
        for t in extra.iter().filter(|t| !seen.contains(&t.r#type.to_lowercase())) {
            let scale = match t.unk_floats.as_slice() {
                [x, y, ..] => Vector2::new(*x, *y),
                _ => Vector2::ONE,
            };
            slots.push(Slot::from(&t.r#type, &t.path, scale));
        }
        let metal = slots.iter().any(|s| s.role == "M" && !s.texture.is_empty());
        let tail = name.rsplit(']').next().unwrap_or_default();
        let mut tokens = tail.split('_').filter(|s| !s.is_empty()).map(str::to_lowercase).collect::<BTreeSet<_>>();
        if matches!(param(mtd,"g_AlphaRef"),Some(ParamValue::Int2([v,_])) if *v > 0) {
            tokens.insert("alpharef".into());
        }
        if metal {
            tokens.insert("metallicmap".into());
        }
        if let Some(ParamValue::Int(value)) = param(mtd, "GXFT_SATStaticSwitch") {
            tokens.insert(format!("sw{value}"));
        }
        for number in slots.iter().filter(|s| !s.texture.is_empty()).filter_map(|s| s.number) {
            tokens.insert(format!("t{number}"));
        }
        let prefix = slots.iter().find_map(|s| s.ty.split_once("snp_Texture2D").map(|v| v.0)).unwrap_or("");
        let rule = config.graph_rule(name, shader, tokens, metal);
        Self { mtd, shader, prefix, slots, rule }
    }
    fn float(&self, key: &str) -> f32 {
        match param(self.mtd, &format!("{}snp_0_{key}", self.prefix)) {
            Some(ParamValue::Float(f)) => *f,
            _ => 1.,
        }
    }
    fn vector(&self, key: &str) -> Option<Vector3> {
        match param(self.mtd, &format!("{}snp_0_{key}", self.prefix)) {
            Some(ParamValue::Float3([x, y, z]) | ParamValue::Float4([x, y, z, _])) => Some(Vector3::new(*x, *y, *z)),
            _ => None,
        }
    }
    fn slot(&self, number: usize) -> Option<(usize, &Slot<'a>)> {
        self.slots.iter().enumerate().find(|(_, s)| s.number == Some(number) && !s.texture.is_empty())
    }
    fn weights(&self, notes: &mut super::Product) -> Weights {
        let Some(r) = self.rule else { return Weights::default() };
        let mut w = Weights { hard: r.hard_blend, ..Default::default() };
        if let Some(up) = &r.up_vector {
            w.up = self.vector(up);
            if w.up.is_none() {
                notes.note(format!("Up-facing layer missing {up}, preserved its weights."));
            }
        }
        if r.tint {
            if let Some(strength) = &r.tint_strength {
                w.tint = Some(Vector3::ONE);
                w.strength = Some(self.float(strength));
            } else {
                w.tint = self.vector("color_6").map(|color| color * self.float("color_6-Intensity"));
            }
        }
        w
    }
}

fn formatted(x: f32) -> String {
    let value = format!("{x:.3}");
    let value = value.trim_end_matches('0').trim_end_matches('.');
    if value == "-0" {
        "0".into()
    } else {
        value.into()
    }
}

impl Pieces {
    pub(super) fn sdt_drop(&self, mat: &Material) -> bool {
        let mtd = self.mtds.get(&leaf(&mat.mtd).to_lowercase());
        Graph::new(mat, mtd, &self.config).rule.is_some_and(|r| r.drop)
    }
    pub(super) fn sdt(&mut self, manifest: &mut Manifest, mat: &Material) -> Result<Converted> {
        let name = leaf(&mat.mtd);
        let mtd = self.mtds.get(&name.to_lowercase());
        if mtd.is_none() {
            self.product.note(format!("MTD absent from SDT allmaterial: {name}"));
        }
        let graph = Graph::new(mat, mtd, &self.config);
        let rule = graph.rule;
        self.product.rule(rule);
        let config = &self.config;
        let (shader, tpl) = config.shader(rule.and_then(|r| r.shader.as_deref()).unwrap_or(&config.default_shader))?;
        let mut converted = Converted { shader: shader.into(), name: String::new(), blend: false, weights: None };
        if rule.is_some_and(|r| r.drop) {
            return Ok(converted);
        }
        converted.weights = Some(graph.weights(&mut self.product));
        let copy = if rule.is_some_and(|r| r.keep_template_params) { &[][..] } else { &config.copied_params };
        let mut mb = template(tpl, copy, mtd)?;
        let mut used = BTreeSet::new();
        for slot in &tpl.samplers {
            let mut sampler = Sampler {
                r#type: slot.ty.clone(),
                unk14: Vector2::new(slot.unk14[0], slot.unk14[1]),
                path: slot.fallback_path.clone(),
                ..Default::default()
            };
            if let Some((r, number)) =
                rule.and_then(|r| r.mask_slot.map(|n| (r, n))).filter(|_| slot.role == "B" && slot.rank == 0)
            {
                if let (Some((index, mask)), Some(w), Some(suffix)) =
                    (graph.slot(number), graph.vector(&r.mask_weights), config.suffixes.get("B"))
                {
                    used.insert(index);
                    let weights = [w.x, w.y, w.z];
                    let curve = if r.hard_blend && !r.mask_sharpness.is_empty() {
                        let sharp = r.mask_sharpness.iter().map(|p| graph.float(p)).product::<f32>();
                        if sharp > 0. {
                            sharp
                        } else {
                            1e-3
                        }
                    } else {
                        0.
                    };
                    let mut key = format!("{}|{}", base(mask.texture, &[]), weights.map(formatted).join(","));
                    if curve > 0. {
                        key.push_str(&format!("|k{}", formatted(curve)));
                    }
                    let aet = manifest.texture(&self.groups, &key, suffix)?;
                    mask.set(&mut sampler, &aet);
                    self.product.job(aet, Job { source: mask.texture.into(), kind: Kind::Channel { weights, curve } });
                    if w == Vector3::ZERO {
                        self.product.note("Blend mask selector is zero, so the mask is black.".into());
                    }
                } else {
                    self.product.note(format!(
                        "Missing blend mask slot {number} or {}, used the {shader} default mask.",
                        r.mask_weights
                    ));
                }
            } else {
                let key = format!("{}{}", slot.role, slot.rank);
                let hit = rule.and_then(|r| r.slots.get(&key)).and_then(|n| graph.slot(*n)).or_else(|| {
                    let mut candidates = graph
                        .slots
                        .iter()
                        .enumerate()
                        .filter(|(idx, s)| s.role == slot.role && !s.texture.is_empty() && !used.contains(idx))
                        .collect::<Vec<_>>();
                    candidates.sort_by_key(|(_, s)| s.layer);
                    candidates.get(if slot.role == "B" { slot.rank } else { 0 }).copied()
                });
                if let (Some((index, hit)), Some(suffix)) = (hit, config.suffixes.get(&slot.role)) {
                    used.insert(index);
                    let aet = manifest.texture(&self.groups, base(hit.texture, &[]), suffix)?;
                    hit.set(&mut sampler, &aet);
                    self.product.job(aet, Job { source: hit.texture.into(), kind: Kind::Copy });
                } else {
                    self.product.note(format!("ER sampler with no SDT texture ({shader}): {key}"));
                }
            }
            mb.samplers.push(sampler);
        }
        for (index, s) in graph.slots.iter().enumerate() {
            if !s.texture.is_empty() && !used.contains(&index) {
                let role = if s.role == "X" {
                    s.ty.rsplit_once("_Texture2D_").and_then(|(_, x)| x.split_once('_')).map_or(s.ty, |(_, role)| role)
                } else {
                    s.role
                };
                self.product.note(format!("SDT texture with no ER sampler dropped ({}): {role}", graph.shader));
            }
        }
        converted.name = self.product.store(manifest, mb, tpl, shader, true);
        Ok(converted)
    }
}

fn hard(x: f32) -> f32 {
    0.3214 + 0.5 * x.clamp(0., 1.)
}

impl Weights {
    fn tint_color(&self, by_index: &BTreeMap<(i32, usize), Vector3>) -> Option<VertexColor> {
        let tint = self.tint?;
        let first = by_index.get(&(3, 0))?;
        let second = by_index.get(&(3, 1))?;
        let color = Vector3::new(first.x, first.y, second.x);
        let value = if let Some(strength) = self.strength {
            Vector3::ONE + (color - Vector3::ONE) * strength
        } else {
            let weight = (Vector3::ONE - color).dot(Vector3::new(0.29891, 0.58661, 0.11448)).clamp(0., 1.);
            Vector3::ONE + (color * tint - Vector3::ONE) * weight
        }
        .clamp(Vector3::ZERO, Vector3::ONE);
        Some(VertexColor { a: 1., r: value.x, g: value.y, b: value.z })
    }

    pub(super) fn remap(&self, v: &mut Vertex, src: &[LayoutMember], dst: &[LayoutMember]) -> Result<()> {
        let mut channels = [Vec::new(), Vec::new()];
        let mut by_index = BTreeMap::new();
        let mut colors = BTreeMap::new();
        let mut uv = v.uvs.iter();
        let mut color = v.colors.iter();
        for m in src {
            match m.semantic {
                S::UV => {
                    for half in 0..vertex::entries(m.r#type) {
                        let u = *uv.next().ok_or_else(|| AppError::invalid("SDT mesh is missing a source UV."))?;
                        by_index.insert((m.index, half), u);
                        channels[usize::from(m.r#type == T::UByte4Norm)].push(u);
                    }
                }
                S::VertexColor => {
                    colors.insert(
                        m.index,
                        *color.next().ok_or_else(|| AppError::invalid("SDT mesh is missing a source vertex color."))?,
                    );
                }
                _ => {}
            }
        }
        let mut channels = channels.map(Vec::into_iter);
        v.uvs.clear();
        v.colors.clear();
        let mut tangent = v.tangents.iter();
        let mut mapped = vec![];
        for m in dst {
            match m.semantic {
                S::UV => {
                    for half in 0..vertex::entries(m.r#type) {
                        let byte = m.r#type == T::UByte4Norm;
                        let mut u = channels[usize::from(byte)].next().unwrap_or(Vector3::ZERO);
                        if byte && m.index == 1 && half == 0 {
                            let up = self
                                .up
                                .zip(by_index.get(&(5, 0)))
                                .map(|(axis, f)| axis.dot(v.normal).clamp(0., 1.) * f.y);
                            if self.hard {
                                u.x = hard(by_index.get(&(1, 0)).map_or(0., |v| v.x));
                                u.y = up.map_or(0., hard);
                            } else if let Some(weight) = up {
                                u.x = weight;
                            }
                        }
                        v.uvs.push(u);
                    }
                }
                S::VertexColor => {
                    let c = colors
                        .get(&m.index)
                        .copied()
                        .or_else(|| (m.index == 0).then(|| self.tint_color(&by_index)).flatten());
                    let gb = if m.index == 1 { 0. } else { 1. };
                    v.colors.push(c.unwrap_or(VertexColor { a: 1., r: 1., g: gb, b: gb }));
                }
                S::Tangent => mapped.push(
                    tangent.next().or_else(|| v.tangents.first()).copied().unwrap_or(Vector4::new(1., 0., 0., 1.)),
                ),
                _ => {}
            }
        }
        v.tangents = mapped;
        Ok(())
    }
}

pub fn check(source: &Flver2, output: &Flver2) -> Result<()> {
    if output.header.version != 0x2001A
        || output.skeletons.is_none()
        || source.materials.len() != output.materials.len()
        || source.meshes.len() != output.meshes.len()
    {
        return Err(AppError::invalid("SDT conversion changed the model layout."));
    }
    for (a, b) in source.meshes.iter().zip(&output.meshes) {
        let different = |before: &Vertex, after: &Vertex| {
            before.position != after.position
                || before
                    .uvs
                    .first()
                    .zip(after.uvs.first())
                    .is_some_and(|(x, y)| Vector2::new(x.x - y.x, x.y - y.y).length() > 1. / 2048.)
        };
        if a.vertices.len() != b.vertices.len()
            || a.face_sets.len() != b.face_sets.len()
            || a.face_sets.iter().zip(&b.face_sets).any(|(x, y)| x.indices != y.indices)
            || a.vertices.iter().zip(&b.vertices).any(|(x, y)| different(x, y))
        {
            return Err(AppError::invalid("SDT conversion changed geometry or primary UVs."));
        }
    }
    Ok(())
}
