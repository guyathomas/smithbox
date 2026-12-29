//! Split and interleaved FLVER layouts. Rigid assets carry their bone in normal W
//! on ER and in the split bone-index buffer on Nightreign.
use super::super::{
    geometry,
    layout::{self, Layouts, ShaderLayout},
    pieces::{add_layout, vertex::entries},
};
use sb_assets::flver::{
    flver2::{Flver2, SkeletonBone, SkeletonSet, VertexBuffer},
    BufferLayout, LayoutMember as Member, LayoutSemantic as S, LayoutType as T, Vertex, VertexColor,
};
use sb_contract::{AppError, Result};
use sb_io::{Vector3, Vector4};
use std::collections::BTreeMap;

fn uv_count<'a>(members: impl IntoIterator<Item = &'a Member>) -> usize {
    members.into_iter().filter(|m| m.semantic == S::UV).map(|m| entries(m.r#type)).sum()
}

fn stream(m: &Member, index: i32) -> Member {
    Member { stream: index, ..Member::new(m.r#type, m.semantic, m.index) }
}

/// One stream for each attribute. Nightreign reserves streams between bones and color.
pub fn split(src: &[Member]) -> Vec<BufferLayout> {
    let find = |s, i| src.iter().find(|m| m.semantic == s && m.index == i);
    let mut buffers = vec![];
    let mut add = |m: &Member, n| buffers.push(BufferLayout(vec![stream(m, n)]));
    for (i, (semantic, ty)) in
        [(S::Position, T::Float3), (S::Normal, T::UByte4), (S::Tangent, T::UByte4)].into_iter().enumerate()
    {
        add(find(semantic, 0).unwrap_or(&Member::new(ty, semantic, 0)), i as i32);
    }
    let third = find(S::Tangent, 2).or_else(|| find(S::Bitangent, 0));
    if let Some(member) = third {
        add(member, 3);
    }
    let bones = if third.is_some_and(|m| m.semantic == S::Tangent) { 5 } else { 4 };
    add(&Member::new(T::UShort2, S::BoneIndices, 0), bones);
    let mut n = bones + 3;
    if let Some(m) = find(S::VertexColor, 0) {
        add(m, n);
        n += 1;
    }
    let mut uvs = src.iter().filter(|m| m.semantic == S::UV);
    if let Some(m) = uvs.next() {
        add(m, n);
        n += 1;
    }
    let rest: Vec<_> = uvs.map(|m| stream(m, n)).collect();
    if !rest.is_empty() {
        buffers.push(BufferLayout(rest));
    }
    buffers
}

/// An ER piece has one buffer. Beam, rigid and skinning indices are not vertex streams.
pub fn interleaved(src: &[Member]) -> Vec<BufferLayout> {
    let mut members = src
        .iter()
        .filter(|m| !matches!(m.semantic, S::BoneIndices | S::BoneWeights))
        .map(|m| stream(m, 0))
        .collect::<Vec<_>>();
    members.sort_by_key(|m| {
        let order = match m.semantic {
            S::Position => 0,
            S::Normal => 1,
            S::Tangent => 2,
            S::Bitangent => 3,
            S::VertexColor => 4,
            S::UV => 5,
            _ => 6,
        };
        (order, m.index)
    });
    if !members.iter().any(|m| m.semantic == S::Position) {
        members.insert(0, Member::new(T::Float3, S::Position, 0));
    }
    vec![BufferLayout(members)]
}

fn remap(v: &mut Vertex, src: &[Member], dst: &[Member], asset: bool, split: bool, piece_w: Option<i32>) {
    let mut channels = [vec![], vec![]];
    let mut colors = BTreeMap::new();
    let mut tangents = BTreeMap::new();
    let mut uv = v.uvs.iter();
    let mut color = v.colors.iter();
    let mut tangent = v.tangents.iter();
    let mut bones = false;
    let mut weights = false;
    let byte = |m: &Member| usize::from(matches!(m.r#type, T::UByte4Norm | T::UByte4 | T::Byte4));
    let mut first = None;
    for m in src {
        match m.semantic {
            S::UV => channels[byte(m)].extend(uv.by_ref().take(entries(m.r#type)).copied()),
            S::VertexColor => {
                if let Some(c) = color.next() {
                    colors.insert(m.index, *c);
                }
            }
            S::Tangent => {
                if let Some(t) = tangent.next() {
                    first.get_or_insert(m.index);
                    tangents.insert(m.index, *t);
                }
            }
            S::BoneIndices => bones = true,
            S::BoneWeights => weights = true,
            _ => {}
        }
    }
    v.uvs.clear();
    v.tangents.clear();
    v.colors.clear();
    let mut channels = channels.map(Vec::into_iter);
    for m in dst {
        match m.semantic {
            S::UV => {
                for _ in 0..entries(m.r#type) {
                    v.uvs.push(channels[byte(m)].next().unwrap_or(Vector3::ZERO));
                }
            }
            S::VertexColor => {
                let gb = if m.index == 1 { 0. } else { 1. };
                v.colors.push(colors.get(&m.index).copied().unwrap_or(VertexColor { r: 1., a: 1., g: gb, b: gb }));
            }
            S::Tangent => v.tangents.push(
                tangents
                    .get(&m.index)
                    .or_else(|| first.and_then(|i| tangents.get(&i)))
                    .copied()
                    .unwrap_or(Vector4::new(1., 0., 0., 1.)),
            ),
            _ => {}
        }
    }
    let bone = if !asset {
        0
    } else if bones {
        v.bone_indices[0]
    } else {
        v.normal_w
    };
    let has_bones = dst.iter().any(|m| m.semantic == S::BoneIndices);
    if has_bones && !bones {
        v.bone_indices = [bone, bone, 0, 0];
    }
    if asset {
        if has_bones {
            v.normal_w = 0;
        } else if !split {
            v.normal_w = bone;
        }
    } else if let Some(w) = piece_w {
        v.normal_w = w;
    }
    if !weights && dst.iter().any(|m| m.semantic == S::BoneWeights) {
        v.bone_weights = [1., 0., 0., 0.];
    }
}

impl Layouts {
    fn donor(&self, name: &str) -> Option<(&str, &ShaderLayout)> {
        let lookup =
            |key: &str| self.shaders.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(k, v)| (k.as_str(), v));
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("speedtree") && lookup(name).is_none() {
            let tree = self
                .shaders
                .iter()
                .filter(|(k, _)| {
                    let k = k.to_ascii_lowercase();
                    k.starts_with("speedtree") && k.contains("billboard") == lower.contains("billboard")
                })
                .min_by_key(|(k, _)| (std::cmp::Reverse(super::common_prefix(k, name)), k.to_ascii_lowercase()));
            if let Some((k, v)) = tree {
                return Some((k, v));
            }
        }
        super::parents(name).find_map(lookup)
    }

    pub fn convert(
        &self,
        model: &mut Flver2,
        to_nr: bool,
        asset: bool,
        mut shader_of: impl FnMut(&str) -> Option<String>,
        notes: &mut BTreeMap<String, usize>,
    ) -> Result<()> {
        let mut note = |text: String| *notes.entry(text).or_default() += 1;
        if !matches!(model.header.version, 0x2001a | 0x20021) {
            note(format!("Unexpected FLVER version 0x{:x}", model.header.version));
        }
        if model.skeletons.is_none() {
            let bones = model
                .nodes
                .iter()
                .enumerate()
                .map(|(i, n)| SkeletonBone {
                    parent_index: n.parent_index,
                    first_child_index: n.first_child_index,
                    next_sibling_index: n.next_sibling_index,
                    previous_sibling_index: n.previous_sibling_index,
                    node_index: i as i32,
                })
                .collect::<Vec<_>>();
            model.skeletons = Some(SkeletonSet { base_skeleton: bones.clone(), all_skeletons: bones });
            note("Built a missing skeleton set from nodes.".into());
        }
        layout::apply_header(&mut model.header, &self.header)?;
        model.gx_lists.clear();
        let mut donors = vec![];
        for material in &mut model.materials {
            let shader = shader_of(&material.mtd).unwrap_or_default();
            let donor = self.donor(&shader);
            let borrowed = donor.is_some_and(|(k, _)| !k.eq_ignore_ascii_case(&shader));
            match donor {
                Some((name, _)) if borrowed => note(format!("Shader {shader} uses the layout of {name}")),
                None => note(format!("Shader {shader} uses generic layouts and default GX list")),
                _ => {}
            }
            let gx = donor.and_then(|(_, d)| d.gx.as_ref()).unwrap_or(&self.default_gx).list()?;
            let i = model.gx_lists.iter().position(|v| v == &gx).unwrap_or_else(|| {
                model.gx_lists.push(gx);
                model.gx_lists.len() - 1
            });
            material.gx_index = i as i32;
            donors.push((donor.map(|(_, v)| v), borrowed));
        }
        let mut layouts = vec![];
        for mesh in &mut model.meshes {
            let src = geometry::members(mesh, &model.buffer_layouts).cloned().collect::<Vec<_>>();
            let (donor, borrowed) = *donors
                .get(mesh.material_index as usize)
                .ok_or_else(|| AppError::invalid("Mesh material index out of range."))?;
            let generic = || if to_nr { split(&src) } else { interleaved(&src) };
            let mut buffers =
                donor.map_or_else(generic, |d| d.buffers.iter().map(|m| layout::buffer_layout(m)).collect());
            if borrowed && uv_count(buffers.iter().flat_map(|v| &v.0)) < uv_count(&src) {
                buffers = generic();
                note("Borrowed layout holds too few UVs, used generic layout.".into());
            }
            let dst = buffers.iter().flat_map(|b| b.0.iter().cloned()).collect::<Vec<_>>();
            mesh.vertex_buffers =
                buffers.into_iter().map(|b| VertexBuffer::new(add_layout(&mut layouts, b) as i32)).collect();
            for m in &src {
                if !matches!(m.semantic, S::BoneIndices | S::BoneWeights)
                    && !dst.iter().any(|d| d.semantic == m.semantic && (d.index == m.index || m.semantic == S::UV))
                {
                    note(format!("Dropped {:?}{} (absent from destination layout)", m.semantic, m.index));
                }
            }
            if uv_count(&dst) < uv_count(&src) {
                note("Dropped excess UV entries.".into());
            }
            for v in &mut mesh.vertices {
                remap(v, &src, &dst, asset, to_nr, self.piece_normal_w);
            }
            for face in &mut mesh.face_sets {
                face.unk06 = self.face_set_unk06.unwrap_or_default();
            }
        }
        model.buffer_layouts = layouts;
        Ok(())
    }
}
