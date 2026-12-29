//! Use the destination shader catalogue as the schema. Keep the source values only
//! where the type agrees, and allocate AET containers once across every model.
use super::super::{
    game::{leaf, Game},
    layout::Layouts,
    manifest::{Groups, Manifest},
    pair::PortPair,
    pieces::{
        material::{self, Generated},
        Product,
    },
    textures::codec,
};
use super::samplers::{container, Layers};
use sb_assets::{
    flver::flver2::{Flver2, Material},
    matbin::{Matbin, ParamValue},
    tpf::Tpf,
};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const BINDERS: [&str; 4] = [
    "/material/allmaterial.matbinbnd.dcx",
    "/material/allmaterial_dlc01.matbinbnd.dcx",
    "/material/allmaterial_dlc02.matbinbnd.dcx",
    "/material/speedtree.matbinbnd.dcx",
];

fn folder<'a>(path: &'a str, start: &str) -> Option<&'a str> {
    let mut parts = path.split(['\\', '/']);
    parts.find(|s| s.eq_ignore_ascii_case(start))?;
    let value = parts.next()?;
    (!value.is_empty() && parts.next().is_some()).then_some(value)
}

fn source_path(base: &str, folder: &str, name: &str) -> String {
    let dir = base.rsplit_once('\\').map_or("", |(d, _)| d);
    if dir.is_empty() {
        return format!("{name}.matxml");
    }
    let mut parts = dir.split('\\').collect::<Vec<_>>();
    if let Some(i) = parts.iter().position(|s| s.eq_ignore_ascii_case("mtd")) {
        if let Some(v) = parts.get_mut(i + 1) {
            *v = folder;
        }
    }
    format!("{}\\{name}.matxml", parts.join("\\"))
}

#[derive(Default)]
pub struct Catalog {
    pub named: BTreeMap<String, Arc<Matbin>>,
    folders: BTreeMap<String, String>,
    shaders: BTreeMap<String, Vec<Arc<Matbin>>>,
}

impl Catalog {
    pub fn read(cx: &TaskContext, game: &Game) -> Result<Self> {
        let mut catalog = Catalog::default();
        for path in BINDERS {
            cx.check()?;
            let Some(bytes) = game.optional(path)? else { continue };
            for (i, file) in game.binder(&bytes)?.into_iter().enumerate() {
                if i % 256 == 0 {
                    cx.check()?;
                }
                let Some(name) = file.name.filter(|n| n.to_ascii_lowercase().ends_with(".matbin")) else { continue };
                let stem = leaf(&name).to_lowercase();
                if catalog.named.contains_key(&stem) {
                    continue;
                }
                let (mat, _) = game.decode::<Matbin>(&file.bytes)?;
                catalog.insert(&name, mat);
            }
        }
        Ok(catalog)
    }

    pub fn insert(&mut self, name: &str, mat: Matbin) {
        let stem = leaf(name).to_lowercase();
        if self.named.contains_key(&stem) {
            return;
        }
        let mat = Arc::new(mat);
        self.shaders.entry(leaf(&mat.shader_path).to_lowercase()).or_default().push(mat.clone());
        let short = || {
            name.split_once(['\\', '/'])
                .filter(|(first, rest)| !first.contains(':') && !rest.contains(['\\', '/']))
                .map(|(p, _)| p)
        };
        if let Some(dir) = folder(name, "matbin").or_else(short) {
            self.folders.insert(stem.clone(), dir.into());
        }
        self.named.insert(stem, mat);
    }

    fn shader(&self, source: &str) -> String {
        let lower = source.to_lowercase();
        if lower.starts_with("speedtree") && !self.shaders.contains_key(&lower) {
            if let Some((_, list)) = self
                .shaders
                .iter()
                .filter(|(k, _)| k.starts_with("speedtree"))
                .min_by_key(|(k, _)| std::cmp::Reverse(super::common_prefix(k, source)))
            {
                return leaf(&list[0].shader_path).into();
            }
        }
        if let Some(name) = super::parents(source).find(|s| self.shaders.contains_key(&s.to_lowercase())) {
            if name == source || name.contains('[') {
                return name.into();
            }
        }
        if source.starts_with('C') && self.shaders.contains_key("c[amsn]") {
            "C[AMSN]".into()
        } else {
            "M[AMSN_V]".into()
        }
    }

    fn donor(&self, stem: &str, shader: &str, source: &Matbin) -> Option<Arc<Matbin>> {
        if let Some(mat) = self.named.get(stem).filter(|m| leaf(&m.shader_path).eq_ignore_ascii_case(shader)) {
            return Some(mat.clone());
        }
        let types = source.samplers.iter().map(|s| &s.r#type).collect::<BTreeSet<_>>();
        self.shaders
            .get(&shader.to_lowercase())?
            .iter()
            .min_by_key(|m| {
                let overlap = m.samplers.iter().filter(|s| types.contains(&s.r#type)).count();
                (std::cmp::Reverse(overlap), m.samplers.len().abs_diff(source.samplers.len()))
            })
            .cloned()
    }
}

pub struct Materials {
    pub source: Catalog,
    target: Catalog,
    pair: PortPair,
    groups: Groups,
    pub product: Product,
    pub jobs: BTreeMap<String, String>,
    pub layouts: Layouts,
}

impl Materials {
    pub fn new(
        pair: PortPair,
        source: Catalog,
        target: Catalog,
        paths: &BTreeSet<String>,
        manifest: &mut Manifest,
    ) -> Result<Self> {
        let groups = Groups::new(900, "/asset/aet/aet", paths);
        manifest.start_aet(&groups)?;
        Ok(Self {
            source,
            target,
            pair,
            groups,
            product: Product::default(),
            jobs: BTreeMap::new(),
            layouts: pair.config("Layouts.json")?,
        })
    }

    pub fn texture_path(&mut self, manifest: &mut Manifest, path: &str) -> Result<String> {
        let stem = leaf(path);
        if stem.is_empty() {
            return Ok(path.into());
        }
        let Some(source) = container(stem).map(str::to_lowercase) else {
            if !stem.to_ascii_lowercase().starts_with("systex") {
                let pattern = stem.replace(|c: char| c.is_ascii_digit(), "#");
                self.product.note(format!("Kept non-AET texture {pattern}, which may not be in the destination game."));
            }
            return Ok(format!("{stem}.tif"));
        };
        let key = format!("{}{}|{source}", self.pair.source, self.pair.target);
        let group = manifest.aet_group;
        let id = manifest.container(&self.groups, &key)?;
        if group != manifest.aet_group {
            self.product.note("Filled an AET group and continued in the next free group.".into());
        }
        let target = self.jobs.entry(source).or_insert_with(|| format!("aet{:03}_{:03}", id / 1000, id % 1000));
        let name = format!("{}{}", target.to_uppercase(), &stem[10..]);
        Ok(if self.pair.target == ProjectType::ER { material::texture_path(&name) } else { format!("{name}.tif") })
    }

    pub fn port(&mut self, manifest: &mut Manifest, path: &str) -> Result<Option<String>> {
        let stem = leaf(path);
        let lower = stem.to_lowercase();
        let name = format!("{stem}_{}", self.pair.source.to_string().to_lowercase());
        let key = name.to_lowercase();
        if let Some(done) = self.product.matbins.get(&key) {
            return Ok(Some(done.material.source_path.clone()));
        }
        let Some(source) = self.source.named.get(&lower).cloned() else {
            self.product.note(format!("{stem} has no source MATBIN. Kept the original path."));
            return Ok(None);
        };
        let src_shader = leaf(&source.shader_path);
        let shader = self.target.shader(src_shader);
        let Some(mut mb) = self.target.donor(&lower, &shader, &source).map(|m| (*m).clone()) else {
            self.product.note(format!("{stem} has no donor MATBIN. Kept the original path."));
            return Ok(None);
        };
        if !shader.eq_ignore_ascii_case(src_shader) {
            self.product.note(format!("Mapped shader {src_shader} to {shader}."));
        } else if !self.target.named.contains_key(&lower) {
            self.product.note(format!("Built missing material using {shader}."));
        }
        let folder = self
            .source
            .folders
            .get(&lower)
            .map(String::as_str)
            .or_else(|| folder(&source.source_path, "mtd"))
            .unwrap_or("Map_Port")
            .to_string();
        mb.source_path = source_path(&mb.source_path, &folder, &name);
        let mut values = BTreeMap::<&str, &ParamValue>::new();
        for param in &source.params {
            if values.insert(&param.name, &param.value).is_some() {
                return Err(AppError::invalid(format!("Duplicate parameter {} on {stem}", param.name)));
            }
        }
        for param in &mut mb.params {
            if let Some(&src) = values.get(param.name.as_str()) {
                if std::mem::discriminant(src) == std::mem::discriminant(&param.value) {
                    param.value = src.clone();
                }
            }
        }
        let mut used = BTreeSet::new();
        let layers = Layers::new(&source.samplers);
        for sampler in &mut mb.samplers {
            if let Some(index) = layers.choose(&source.samplers, &used, &sampler.r#type) {
                used.insert(index);
                let from = &source.samplers[index];
                sampler.path = self.texture_path(manifest, &from.path)?;
                sampler.unk14 = from.unk14;
            } else if !sampler.path.is_empty() {
                self.product.note(format!("Kept donor sampler {} ({})", sampler.r#type, leaf(&sampler.path)));
            }
        }
        for (i, s) in source.samplers.iter().enumerate() {
            if !used.contains(&i) && !s.path.is_empty() {
                self.product.note(format!("Dropped unmatched sampler {}.", s.r#type));
            }
        }
        material::keys(&mut mb);
        let path = mb.source_path.clone();
        let binder = format!(r"{}\material\matbin\{folder}\matxml\{name}.matbin", super::root(self.pair.target));
        self.product.matbins.insert(key, Generated { name, binder, material: mb, shader });
        Ok(Some(path))
    }

    fn convert_material(&mut self, manifest: &mut Manifest, material: &mut Material) -> Result<()> {
        let source = self.source.named.get(&leaf(&material.mtd).to_lowercase()).cloned();
        if let Some(converted) = self.port(manifest, &material.mtd)? {
            material.mtd = converted;
        }
        let mut different = false;
        for t in &mut material.textures {
            let sampler = source
                .as_ref()
                .and_then(|m| m.samplers.iter().find(|s| s.r#type == t.param_name && !s.path.is_empty()));
            if let Some(s) = sampler {
                different |= !t.path.is_empty() && !leaf(&s.path).eq_ignore_ascii_case(leaf(&t.path));
                t.path = self.texture_path(manifest, &s.path)?;
            } else if !t.path.is_empty() {
                t.path = self.texture_path(manifest, &t.path)?;
            }
        }
        if different {
            self.product.note("A texture path differed between FLVER and MATBIN. Used the MATBIN path.".into());
        }
        Ok(())
    }

    pub fn model(&mut self, manifest: &mut Manifest, model: &mut Flver2, asset: bool) -> Result<()> {
        for m in &mut model.materials {
            self.convert_material(manifest, m)?;
        }
        self.layouts.convert(
            model,
            self.pair.target == ProjectType::NR,
            asset,
            |m| self.product.matbins.get(&leaf(m).to_lowercase()).map(|m| m.shader.clone()),
            &mut self.product.notes,
        )
    }

    pub fn textures(
        &mut self,
        cx: &TaskContext,
        input: &Game,
        mut write: impl FnMut(&str, Tpf) -> Result<()>,
    ) -> Result<usize> {
        let mut written = 0;
        for (source, target) in &self.jobs {
            cx.check()?;
            for twin in ["", "_l"] {
                let path = format!("/asset/aet/{}/{source}{twin}.tpf.dcx", &source[..6]);
                let Some(data) = input.optional(&path)? else {
                    if twin.is_empty() {
                        self.product.note(format!("Missing source AET container {source}."));
                    }
                    continue;
                };
                let (tpf, _) = input.decode::<Tpf>(&data)?;
                let mut tpf = codec::to_pc(tpf, |message| self.product.note(message))?;
                for texture in &mut tpf.textures {
                    if texture.name.get(..10).is_some_and(|name| name.eq_ignore_ascii_case(source)) {
                        texture.name.replace_range(..10, &target.to_uppercase());
                    }
                }
                let path = format!("/asset/aet/{}/{target}{twin}.tpf.dcx", &target[..6]);
                write(&path, tpf)?;
                written += 1;
            }
        }
        Ok(written)
    }
}
