//! Which pipelines a mesh is drawn with. This only describes them, so it needs no graphics card.

use std::sync::Arc;

use wgpu::{
    BindGroupLayout, ColorTargetState, DepthBiasState, DepthStencilState, Face, PrimitiveState, PrimitiveTopology,
};

use super::part::ALPHA_BLEND;
use super::{MeshPart, MeshScene, Outline, PartKind};
use crate::basic_shaders::{FOCUS, SELECTED, WIREFRAME, WIREFRAME_CORNERS};
use crate::flver_materials::FlverShader;
use crate::gpu_core::{RenderPipelineDesc, ShaderKey, VertexLayout};
use crate::scene_core::RenderSet;
use crate::scene_pipeline::{
    depth_state, overlay_targets, picking_targets, scene_targets, LINEAR_OUTPUT, SCENE_FORMATS,
};

/// What of a look needs other pipelines
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PipelineLook {
    pub selected: bool,
    pub out_of_focus: bool,
    /// Its opacity is below 1, or it is collision that is seen through
    pub fades: bool,
    /// [`MeshOptions::selection_outline`](super::MeshOptions::selection_outline)
    pub outlines: bool,
}

/// How the wireframe view finds the edges of a triangle
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Edges {
    /// The card says it
    OfCard,
    /// From a copy of the mesh whose triangles share no vertices
    OfCopy,
}

/// Everything a mesh is drawn with. What it doesn't need is `None`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Descs {
    pub main: RenderPipelineDesc,
    pub picking: Option<RenderPipelineDesc>,
    /// Also there if the mesh casts none, for other views of the depth
    pub depth: Option<RenderPipelineDesc>,
    pub prepass: Option<RenderPipelineDesc>,
    pub outline: Option<RenderPipelineDesc>,
    pub wireframe: Option<Arc<RenderPipelineDesc>>,
}

// The depth is reversed, so a positive bias brings a decal nearer. As the depth is a float, the constant is a part of the distance:
// about a millimetre at ten metres. The slope helps where it is seen from the side.
const DECAL_BIAS: DepthBiasState = DepthBiasState { constant: 1024, slope_scale: 2.0, clamp: 0.0 };

impl MeshScene {
    pub(super) fn edges(&self) -> Edges {
        if self.has_triangle_edges {
            Edges::OfCard
        } else {
            Edges::OfCopy
        }
    }
}

impl PipelineLook {
    /// `fades` only counts for models and collision
    pub fn is_transparent(&self, part: &MeshPart) -> bool {
        part.is_transparent || self.fades
    }
}

pub(super) fn describe(
    part: &MeshPart,
    look: PipelineLook,
    set: RenderSet,
    edges: Edges,
    layouts: &[BindGroupLayout],
) -> Descs {
    let is_scene = set == RenderSet::Scene;
    let is_model = part.is_model();
    let is_opaque_model = is_model && !look.is_transparent(part);
    let targets = |blend, writes_surface| match set {
        RenderSet::Scene => scene_targets(blend, writes_surface),
        RenderSet::Overlay => overlay_targets(blend),
    };
    let depth = |writes| DepthStencilState {
        bias: if part.is_decal { DECAL_BIAS } else { Default::default() },
        ..depth_state(writes)
    };
    let is_strip = part.topology == PrimitiveTopology::TriangleStrip;
    let primitive = |cull_mode| PrimitiveState {
        topology: part.topology,
        strip_index_format: is_strip.then_some(part.index_format),
        cull_mode,
        ..Default::default()
    };

    let shader = if look.selected && part.has_selected_look {
        part.shader.clone().with(SELECTED)
    } else if look.out_of_focus && !look.selected {
        part.shader.clone().with(FOCUS)
    } else {
        part.shader.clone()
    };
    let main = RenderPipelineDesc {
        shader: shader.clone(),
        vertex: "vs_main",
        fragment: Some("fs_main"),
        constants: part.constants.clone().with(LINEAR_OUTPUT, is_scene),
        layouts: layouts.to_vec(),
        vertices: Some(part.vertices.clone()),
        primitive: primitive(part.cull),
        depth: Some(depth(part.depth_write && !look.fades)),
        targets: targets(
            if look.fades && !part.is_transparent { Some(ALPHA_BLEND) } else { part.blend },
            is_opaque_model,
        ),
    };
    let picking = part.can_be_clicked.then(|| RenderPipelineDesc {
        fragment: Some("fs_pick"),
        targets: picking_targets(),
        ..main.clone()
    });

    // Depth alone, without the look. Both faces, as pieces of a map are often open on their far side, which would let the sun in.
    let depth_only = |fragment| RenderPipelineDesc {
        shader: part.shader.clone(),
        fragment,
        primitive: primitive(None),
        depth: Some(depth_state(true)),
        targets: Vec::new(),
        ..main.clone()
    };
    let (mut depth, mut prepass) = (None, None);
    match part.kind {
        PartKind::Model { has_opacity_limit } if is_scene && !part.is_transparent => {
            depth = Some(depth_only(has_opacity_limit.then_some("fs_depth")));
            // Only for what gives the same depth when it is drawn: with a look it has gaps, and a decal is over what is behind it
            if part.depth_write && !part.is_decal && !look.fades && !look.selected && !look.out_of_focus {
                let nothing =
                    |format| Some(ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::empty() });
                prepass = Some(RenderPipelineDesc {
                    primitive: primitive(part.cull),
                    targets: SCENE_FORMATS.map(nothing).to_vec(),
                    ..depth_only(Some("fs_depth"))
                });
            }
        }
        // Things can be put on it also while it is drawn as transparent
        PartKind::Collision if is_scene => depth = Some(depth_only(None)),
        _ => {}
    }

    let has_outline = look.selected && look.outlines && part.outline != Outline::None;
    let outline = has_outline.then(|| {
        let is_deformed = is_model && part.shader.has("DEFORM");
        let cull = match (part.outline, part.cull) {
            (Outline::Replaces, cull) => cull,
            (_, Some(Face::Front)) => Some(Face::Back),
            _ => Some(Face::Front),
        };
        RenderPipelineDesc {
            // Only the shader of the models can move the outline as it moves the vertices
            shader: if is_deformed { FlverShader::Deform.key() } else { ShaderKey::new("SimpleFlver") },
            vertex: "vs_outline",
            fragment: Some("fs_outline"),
            vertices: Some(if is_deformed { part.vertices.clone() } else { position_and_normal(part) }),
            primitive: primitive(cull),
            depth: Some(DepthStencilState {
                bias: if part.is_decal { DECAL_BIAS } else { Default::default() },
                ..depth_state(true)
            }),
            targets: targets(None, false),
            ..main.clone()
        }
    });

    let has_wireframe = matches!(part.kind, PartKind::Model { .. } | PartKind::PlainModel);
    let wireframe = has_wireframe.then(|| {
        let shader = shader.with(WIREFRAME);
        Arc::new(match edges {
            Edges::OfCard => RenderPipelineDesc { shader, ..main.clone() },
            Edges::OfCopy => RenderPipelineDesc {
                shader: shader.with(WIREFRAME_CORNERS),
                primitive: PrimitiveState { cull_mode: part.cull, ..Default::default() },
                ..main.clone()
            },
        })
    });
    Descs { main, picking, depth, prepass, outline, wireframe }
}

/// `SimpleFlver` only reads these two. In models the UVs are between them.
fn position_and_normal(part: &MeshPart) -> VertexLayout {
    let is_normal = |attribute: &&wgpu::VertexAttribute| attribute.format == wgpu::VertexFormat::Sint8x4;
    let normal = part.vertices.attributes.iter().find(is_normal);
    let attributes = part.vertices.attributes.iter().take(1).chain(normal);
    let numbered = (0..)
        .zip(attributes)
        .map(|(shader_location, attribute)| wgpu::VertexAttribute { shader_location, ..*attribute });
    VertexLayout { attributes: numbered.collect(), ..part.vertices.clone() }
}
