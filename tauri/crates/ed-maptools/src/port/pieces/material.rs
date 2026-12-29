//! Map MTD sampler roles to an ER donor. MATBIN names are reused across pieces sharing
//! shader, parameter values, texture assignments and scales.
use super::super::{
    config::{self, Shader},
    game::leaf,
    manifest::Manifest,
    textures::{Job, Kind, Specular},
};
use super::{Converted, Pieces, Product};
use ed_material::material::key_of;
use sb_assets::{
    flver::flver2::Material,
    matbin::{Matbin, ParamValue, Sampler},
    mtd::{Mtd, ParamValue as Value},
};
use sb_contract::{AppError, Result};
use sb_io::{SoulsFile, Vector2};
use sb_params::format_f32;
use std::collections::BTreeSet;

pub struct Generated {
    pub name: String,
    pub binder: String,
    pub material: Matbin,
    pub shader: String,
}

pub fn numbers(value: &Value) -> Vec<f32> {
    match value {
        Value::None => vec![],
        Value::Bool(v) => vec![u8::from(*v) as f32],
        Value::Int(v) => vec![*v as f32],
        Value::Int2(v) => v.iter().map(|&x| x as f32).collect(),
        Value::Float(v) => vec![*v],
        Value::Float2(v) => v.to_vec(),
        Value::Float3(v) => v.to_vec(),
        Value::Float4(v) => v.to_vec(),
    }
}

fn copy_into(value: &mut ParamValue, src: &Value) {
    let numbers = numbers(src);
    let Some(&first) = numbers.first() else { return };
    let copy = |to: &mut [f32]| {
        for (dst, src) in to.iter_mut().zip(&numbers) {
            *dst = *src;
        }
    };
    match value {
        ParamValue::Bool(v) => *v = first != 0.,
        ParamValue::Int(v) => *v = first as i32,
        ParamValue::Float(v) => *v = first,
        ParamValue::Int2(a) => {
            for (dst, src) in a.iter_mut().zip(&numbers) {
                *dst = *src as i32;
            }
        }
        ParamValue::Float2(a) => copy(a),
        ParamValue::Float3(a) => copy(a),
        ParamValue::Float4(a) => copy(a),
        ParamValue::Float5(a) => copy(a),
    }
}

pub fn param<'a>(mtd: Option<&'a Mtd>, key: &str) -> Option<&'a Value> {
    mtd?.params.iter().find(|p| p.name == key).map(|p| &p.value)
}

pub fn template(tpl: &Shader, copy: &[String], mtd: Option<&Mtd>) -> Result<Matbin> {
    let mut mb = Matbin { shader_path: tpl.shader_path.clone(), ..Default::default() };
    mb.params = tpl.params.iter().map(|p| p.param()).collect::<Result<_>>()?;
    for name in copy {
        if let (Some(dst), Some(src)) = (mb.params.iter_mut().find(|p| p.name == *name), param(mtd, name)) {
            copy_into(&mut dst.value, src);
        }
    }
    Ok(mb)
}

pub fn keys(material: &mut Matbin) {
    material.key = key_of(&material.source_path);
    for param in &mut material.params {
        param.key = key_of(&param.name);
    }
    for sampler in &mut material.samplers {
        sampler.key = key_of(&sampler.r#type);
    }
}

pub fn is_texture(leaf: &str) -> bool {
    !leaf.is_empty() && !leaf.to_ascii_lowercase().starts_with("systex_dummy")
}
pub fn base<'a>(name: &'a str, suffixes: &[String]) -> &'a str {
    let Some((base, suffix)) = name.rsplit_once('_') else { return name };
    if if suffixes.is_empty() {
        (1..=3).contains(&suffix.len()) && suffix.bytes().all(|b| b.is_ascii_alphabetic())
    } else {
        suffixes.iter().any(|s| s.eq_ignore_ascii_case(suffix))
    } {
        base
    } else {
        name
    }
}

pub fn texture_path(aet: &str) -> String {
    format!("N:\\GR\\data\\Asset\\Environment\\texture\\{}\\{aet}.tif", &aet[..6])
}

fn binder(template: &str, target: &str, name: &str) -> String {
    let mut folders = template.split('\\').collect::<Vec<_>>();
    folders.pop();
    let mut output = String::new();
    for part in folders {
        let bytes = part.as_bytes();
        if part.starts_with("Map_m")
            && part.len() == 10
            && bytes[7] == b'_'
            && bytes[5..7].iter().chain(&bytes[8..]).all(u8::is_ascii_digit)
        {
            output.push_str("Map_");
            output.push_str(target);
        } else if part.len() == 12
            && part.to_ascii_lowercase().starts_with("matbin_dlc")
            && bytes[10..].iter().all(u8::is_ascii_digit)
        {
            output.push_str("matbin");
        } else {
            output.push_str(part);
        }
        output.push('\\');
    }
    format!("{output}{name}.matbin")
}

impl Product {
    pub fn store(&mut self, manifest: &mut Manifest, mut mb: Matbin, tpl: &Shader, shader: &str, sdt: bool) -> String {
        let target = &self.target;
        let params = mb.params.iter().map(|p| config::formatted(&p.value)).collect::<Vec<_>>().join("|");
        let samplers = mb
            .samplers
            .iter()
            .map(|s| format!("{}@{},{}", s.path, format_f32(s.unk14.x), format_f32(s.unk14.y)))
            .collect::<Vec<_>>()
            .join("|");
        let identity = format!("{target}|{}|{params}|{samplers}", mb.shader_path);
        let name = if let Some(name) = manifest.matbins.get(&identity) {
            name.clone()
        } else {
            let taken: BTreeSet<_> = manifest.matbins.values().map(|s| s.to_ascii_lowercase()).collect();
            let prefix = if sdt { "sdt" } else { "port" };
            let mut next = 1;
            let name = loop {
                let candidate = format!("{target}_{prefix}_{next:03}");
                if !taken.contains(&candidate) {
                    break candidate;
                }
                next += 1;
            };
            manifest.matbins.insert(identity, name.clone());
            name
        };
        self.matbins.entry(name.clone()).or_insert_with(|| {
            mb.source_path = format!("N:\\GR\\data\\Material\\mtd\\Map_{target}\\matxml\\{name}.matxml");
            keys(&mut mb);
            Generated {
                binder: binder(&tpl.binder_name, target, &name),
                material: mb,
                name: name.clone(),
                shader: shader.into(),
            }
        });
        name
    }
    pub fn job(&mut self, aet: String, job: Job) {
        if let Some(previous) = self.jobs.get(&aet) {
            if previous.kind != job.kind || !previous.source.eq_ignore_ascii_case(&job.source) {
                self.warnings.push(format!(
                    "{aet} was already requested from {}, cannot also use {}.",
                    previous.source, job.source
                ));
            }
        } else {
            self.jobs.insert(aet, job);
        }
    }
}

impl Pieces {
    fn metal(&mut self, source: Option<&str>) -> Result<bool> {
        let Some(source) = source else { return Ok(false) };
        let key = source.to_lowercase();
        if let Some(&v) = self.metallic.get(&key) {
            return Ok(v);
        }
        let value = Specular::load(&self.textures, source)?
            .is_some_and(|s| s.is_metal(self.config.metallic_threshold, self.config.metallic_coverage));
        self.metallic.insert(key, value);
        Ok(value)
    }

    pub(super) fn material(&mut self, manifest: &mut Manifest, mat: &Material) -> Result<Converted> {
        let mtd_name = leaf(&mat.mtd);
        let ranked = config::rank(mat.textures.iter().map(|s| s.param_name.as_str()));
        let primary = |role: &str| {
            mat.textures
                .iter()
                .zip(&ranked)
                .filter(|(_, k)| **k == (role, 0))
                .map(|(t, _)| leaf(&t.path))
                .find(|s| is_texture(s))
        };
        let albedo = primary("A");
        let spec = primary("M");
        let metal = self.metal(spec)?;
        let mtd = self.mtds.get(&mtd_name.to_lowercase());
        let config = &self.config;
        let rule = config.rule(mtd_name, metal);
        let (shader, tpl) = config.shader(rule.and_then(|r| r.shader.as_deref()).unwrap_or(&config.default_shader))?;
        self.product.rule(rule);
        let copy = if rule.is_some_and(|r| r.keep_template_params) { &[][..] } else { &config.copied_params };
        let mut mb = template(tpl, copy, mtd)?;
        let donor = if rule.is_some_and(|r| r.use_template_textures) {
            self.templates.get(&tpl.binder_name.to_lowercase()).map(|b| Matbin::from_bytes(b)).transpose()?
        } else {
            None
        };
        let has_spec = spec.is_some() && tpl.samplers.iter().any(|s| s.role == "M");
        let mut used = BTreeSet::new();
        let mut notes = BTreeSet::new();
        for slot in &tpl.samplers {
            let mut sampler = Sampler {
                r#type: slot.ty.clone(),
                unk14: Vector2::new(slot.unk14[0], slot.unk14[1]),
                ..Default::default()
            };
            if let Some(from) = donor.as_ref().and_then(|m| m.samplers.iter().find(|s| s.r#type == slot.ty)) {
                sampler.path.clone_from(&from.path);
                sampler.unk14 = from.unk14;
                mb.samplers.push(sampler);
                continue;
            }
            let hit = mat.textures.iter().enumerate().find(|(index, t)| {
                !used.contains(index) && ranked[*index] == (slot.role.as_str(), slot.rank) && is_texture(leaf(&t.path))
            });
            if let Some((index, t)) = hit {
                used.insert(index);
                let name = leaf(&t.path);
                let own = has_spec && matches!(slot.role.as_str(), "M" | "A") && slot.rank == 0;
                let key = if own {
                    format!("{}|{}", base(albedo.unwrap_or(""), &config.texture_suffixes), spec.unwrap_or(""))
                } else {
                    base(name, &config.texture_suffixes).to_owned()
                };
                let suffix = config
                    .suffixes
                    .get(&slot.role)
                    .ok_or_else(|| AppError::invalid(format!("No texture suffix for {}", slot.role)))?;
                let aet = manifest.texture(&self.groups, &key, suffix)?;
                let kind = if !own {
                    Kind::Copy
                } else if slot.role == "M" {
                    Kind::Metallic { spec: spec.unwrap_or("").into() }
                } else {
                    Kind::MetalAlbedo { spec: spec.unwrap_or("").into() }
                };
                let source = if matches!(kind, Kind::Metallic { .. }) { albedo.unwrap_or("") } else { name };
                self.product.job(aet.clone(), Job { source: source.to_owned(), kind });
                sampler.path = texture_path(&aet);
                let mut scale = t.tiling_scale;
                if slot.role == "O" {
                    if let Some(Value::Float2([x, y]) | Value::Float3([x, y, _]) | Value::Float4([x, y, _, _])) =
                        param(mtd, "g_DetailBumpCoordScale")
                    {
                        scale *= Vector2::new(*x, *y);
                    }
                }
                if scale != Vector2::ONE {
                    sampler.unk14 = scale;
                }
            } else {
                sampler.path.clone_from(&slot.fallback_path);
                notes.insert(format!("ER sampler with no source texture ({shader}): {}{}", slot.role, slot.rank));
            }
            mb.samplers.push(sampler);
        }
        for (index, t) in mat.textures.iter().enumerate() {
            if !used.contains(&index) && is_texture(leaf(&t.path)) {
                notes.insert(format!(
                    "Source texture with no ER sampler dropped: {}{}",
                    ranked[index].0, ranked[index].1
                ));
            }
        }
        for text in notes {
            self.product.note(text);
        }
        let name = self.product.store(manifest, mb, tpl, shader, false);
        let blend = mtd_name.split('_').skip(1).any(|t| matches!(t.to_ascii_lowercase().as_str(), "2m" | "3m" | "4m"));
        Ok(Converted { shader: shader.into(), name, blend, weights: None })
    }
}
