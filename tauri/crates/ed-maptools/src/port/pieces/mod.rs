//! MTD-based games share the same donor skeleton and texture library. Keep assignments
//! across pieces, intact assets and fragments so references converge on the same IDs.
pub mod material;
pub mod sdt;
pub mod vertex;

use super::{
    config::{Config, Rule},
    game::{leaf, Game},
    geometry, layout,
    manifest::{Groups, Manifest},
    textures::{Jobs, Sources},
};
use sb_assets::{
    flver::{flver2::*, BufferLayout, Node},
    mtd::Mtd,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::SoulsFile;
use std::collections::{BTreeMap, BTreeSet};

pub struct Pieces {
    pub config: Config,
    pub sdt: bool,
    pub mtds: BTreeMap<String, Mtd>,
    pub templates: BTreeMap<String, Vec<u8>>,
    pub groups: Groups,
    pub textures: Sources,
    pub product: Product,
    metallic: BTreeMap<String, bool>,
}

#[derive(Default)]
pub struct Product {
    pub target: String,
    pub matbins: BTreeMap<String, material::Generated>,
    pub jobs: Jobs,
    pub warnings: Vec<String>,
    pub notes: BTreeMap<String, usize>,
    pub counts: BTreeMap<String, usize>,
}

impl Product {
    pub fn rule(&mut self, rule: Option<&Rule>) {
        *self.counts.entry(rule.map_or("(default)", |r| &r.id).into()).or_default() += 1;
        if let Some(r) = rule.filter(|r| matches!(r.status.as_str(), "open" | "handcheck")) {
            self.note(format!("{}: {} ({})", r.status, r.id, r.note));
        }
    }
    pub fn note(&mut self, text: String) {
        *self.notes.entry(text).or_default() += 1;
    }
}

pub struct Converted {
    pub shader: String,
    pub name: String,
    pub blend: bool,
    weights: Option<sdt::Weights>,
}

pub struct Object<'a> {
    pub broken: bool,
    pub rename: &'a dyn Fn(&str) -> String,
}

impl Pieces {
    pub fn new(config: Config, target: &str, manifest: &mut Manifest, output_paths: &BTreeSet<String>) -> Result<Self> {
        let groups = Groups::new(config.aet_group_from, "/asset/aet/aet", output_paths);
        manifest.start_aet(&groups)?;
        let target = target.get(..6).ok_or_else(|| AppError::invalid("Invalid target map"))?.to_owned();
        Ok(Self {
            config,
            sdt: false,
            mtds: BTreeMap::new(),
            templates: BTreeMap::new(),
            groups,
            textures: Sources::default(),
            product: Product { target, ..Default::default() },
            metallic: BTreeMap::new(),
        })
    }

    pub fn open(&mut self, cx: &TaskContext, input: &Game, output: &Game, id: &str) -> Result<()> {
        self.sdt = input.kind == sb_contract::ProjectType::SDT;
        let mtd = match input.optional("/mtd/allmaterialbnd.mtdbnd.dcx")? {
            Some(v) => v,
            None => input.read("/mtd/mtd.mtdbnd.dcx")?,
        };
        for file in input.binder(&mtd)? {
            let Some(name) = file.name.filter(|n| n.to_ascii_lowercase().ends_with(".mtd")) else { continue };
            if let std::collections::btree_map::Entry::Vacant(entry) = self.mtds.entry(leaf(&name).to_lowercase()) {
                entry.insert(Mtd::from_bytes(&file.bytes)?);
            }
        }
        self.textures = Sources::for_area(cx, input, id)?;
        if self.config.rules.iter().any(|r| r.use_template_textures) {
            let templates: BTreeSet<_> = self.config.shaders.values().map(|s| s.binder_name.to_lowercase()).collect();
            if let Some(bytes) = output.original("/material/allmaterial.matbinbnd.dcx")? {
                for file in output.binder(&bytes)? {
                    if let Some(name) = file.name.map(|n| n.to_lowercase()).filter(|n| templates.contains(n)) {
                        self.templates.entry(name).or_insert(file.bytes);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn read_source(&mut self, bytes: &[u8], object: bool) -> Result<Flver2> {
        let mut model = Flver2::from_bytes(bytes)?;
        if (0x20000..0x20010).contains(&model.header.version) {
            geometry::prepare_ds1(&mut model, object);
        }
        let dropped: Vec<_> = model
            .materials
            .iter()
            .map(|m| {
                if self.sdt {
                    self.sdt_drop(m)
                } else {
                    self.config.rule(leaf(&m.mtd), false).is_some_and(|r| r.drop)
                }
            })
            .collect();
        let before = model.meshes.len();
        model.meshes.retain(|m| dropped.get(m.material_index as usize) != Some(&true));
        let skipped = before - model.meshes.len();
        if skipped > 0 {
            *self.product.notes.entry("Mesh skipped by drop rule (fog, cloud or light shaft)".into()).or_default() +=
                skipped;
        }
        Ok(model)
    }

    pub fn convert(
        &mut self,
        manifest: &mut Manifest,
        model: &mut Flver2,
        from: &str,
        to: &str,
        object: Option<Object<'_>>,
    ) -> Result<Vec<vertex::Fix>> {
        let converted = model
            .materials
            .iter()
            .map(|m| if self.sdt { self.sdt(manifest, m) } else { self.material(manifest, m) })
            .collect::<Result<Vec<_>>>()?;
        self.config.model.apply(model)?;
        model.gx_lists.clear();
        if let Some(obj) = &object {
            skeleton(model, obj);
        } else if let Some(node) = model.nodes.first_mut() {
            if self.sdt && !from.is_empty() {
                let lower = node.name.to_ascii_lowercase();
                for (start, _) in lower.match_indices(&from.to_ascii_lowercase()).collect::<Vec<_>>().into_iter().rev()
                {
                    node.name.replace_range(start..start + from.len(), to);
                }
            } else {
                node.name = node.name.replace(from, to);
            }
        }
        let mut indices = BTreeMap::new();
        for (i, (mat, value)) in model.materials.iter_mut().zip(&converted).enumerate() {
            let donor = self.config.donor(&value.shader)?;
            let gx = match indices.entry(&value.shader) {
                std::collections::btree_map::Entry::Occupied(e) => *e.get(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let index = model.gx_lists.len() as i32;
                    model.gx_lists.push(donor.gx.list()?);
                    *e.insert(index)
                }
            };
            if !value.name.is_empty() {
                mat.mtd = self.product.matbins[&value.name].material.source_path.clone();
            }
            mat.gx_index = gx;
            mat.index = i as i32;
            mat.textures = donor.textures.iter().map(|t| t.texture()).collect::<Result<_>>()?;
        }
        let mut layouts = vec![];
        let mut fixes = Vec::with_capacity(model.meshes.len());
        for (index, mesh) in model.meshes.iter_mut().enumerate() {
            let value = converted
                .get(mesh.material_index as usize)
                .ok_or_else(|| AppError::invalid(format!("{from} mesh {index} has no matching material")))?;
            let donor = self.config.donor(&value.shader)?;
            let li = add_layout(&mut layouts, layout::buffer_layout(&donor.layout));
            let src = geometry::members(mesh, &model.buffer_layouts).cloned().collect::<Vec<_>>();
            let dst = &layouts[li].0;
            if let Some(weights) = &value.weights {
                for v in &mut mesh.vertices {
                    weights.remap(v, &src, dst)?;
                }
                mesh.vertex_buffers = vec![VertexBuffer::new(li as i32)];
                continue;
            }
            let normal_w = if object.is_some() { -1 } else { donor.normal_w };
            for vertex in &mut mesh.vertices {
                vertex::remap(vertex, &src, dst, normal_w, value.blend)?;
            }
            let fix = vertex::fit(mesh, &src, dst);
            if fix.translated > 0 || fix.clamped > 0 {
                self.product.warnings.push(format!(
                    "{from} ({to}) mesh {index}: shifted {} and clamped {} UVs.",
                    fix.translated, fix.clamped
                ));
            }
            fixes.push(fix);
            mesh.vertex_buffers = vec![VertexBuffer::new(li as i32)];
            mesh.bounding_box = Some(vertex::bounds(mesh));
        }
        model.buffer_layouts = layouts;
        Ok(fixes)
    }
}

pub fn add_layout(layouts: &mut Vec<BufferLayout>, layout: BufferLayout) -> usize {
    layouts.iter().position(|v| *v == layout).unwrap_or_else(|| {
        layouts.push(layout);
        layouts.len() - 1
    })
}

fn skeleton(model: &mut Flver2, object: &Object<'_>) {
    let mut bones = Vec::with_capacity(model.nodes.len());
    for (i, node) in model.nodes.iter_mut().enumerate() {
        node.name = (object.rename)(&node.name);
        bones.push(SkeletonBone {
            node_index: i as i32,
            parent_index: node.parent_index,
            first_child_index: node.first_child_index,
            next_sibling_index: node.next_sibling_index,
            previous_sibling_index: node.previous_sibling_index,
        });
    }
    model.skeletons = Some(SkeletonSet { base_skeleton: bones.clone(), all_skeletons: bones });
    if object.broken || model.nodes.len() > 1 {
        let bound = model
            .meshes
            .iter()
            .flat_map(|m| m.vertices.iter().map(|v| v.normal_w).chain([m.node_index]))
            .collect::<BTreeSet<_>>();
        let dummies = model
            .dummies
            .iter()
            .flat_map(|d| [i32::from(d.parent_bone_index), i32::from(d.attach_bone_index)])
            .collect::<BTreeSet<_>>();
        for (i, node) in model.nodes.iter_mut().enumerate() {
            node.flags &= Node::DISABLED;
            if bound.contains(&(i as i32)) {
                node.flags |= Node::MESH | Node::BONE;
            }
            if dummies.contains(&(i as i32)) {
                node.flags |= Node::DUMMY_OWNER;
            }
        }
    }
}
