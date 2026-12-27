//! A mesh of an object in the scene. All of this happens on the thread of the scene.

use std::sync::Arc;

use sb_io::{Matrix4x4, Vector3};
use sb_viewport::BoundingBox;
use wgpu::RenderPipeline;

use super::copies::CopiedMesh;
use super::pipelines::{describe, Edges, PipelineLook};
use super::proxy::Shared;
use super::{MeshLook, MeshOptions, MeshPart, MeshScene, Outline, PartKind, PosedMesh, SourceLook};
use crate::gpu_core::{BufferSlot, PipelineState, RenderPipelineDesc};
use crate::scene_core::{
    DrawOrder, InstanceData, InstancePool, Instances, MeshDraw, MeshPipelines, RenderScene, Renderable, RenderableId,
};

pub(super) struct PlacedPart {
    pub part: Arc<MeshPart>,
    pub instances: Option<PlacedInstances>,
    pipelines: Option<(PipelineLook, Ready)>,
    pub mesh: Option<RenderableId>,
    pub prepass: Option<RenderableId>,
    pub outline: Option<RenderableId>,
    /// The upload of the geometry will call
    waits_for_geometry: bool,
}

pub(super) struct PlacedInstances {
    pool: InstancePool,
    count: usize,
    pub slot: BufferSlot,
}

struct Ready {
    mesh: MeshPipelines,
    prepass: Option<RenderPipeline>,
    outline: Option<RenderPipeline>,
}

impl PlacedPart {
    pub fn new(part: Arc<MeshPart>) -> Self {
        Self {
            part,
            instances: None,
            pipelines: None,
            mesh: None,
            prepass: None,
            outline: None,
            waits_for_geometry: false,
        }
    }

    pub fn is_there(&self) -> bool {
        self.mesh.is_some()
    }

    pub fn remove(&mut self, scene: &mut RenderScene) {
        for id in [&mut self.mesh, &mut self.prepass, &mut self.outline] {
            if let Some(id) = id.take() {
                scene.remove(id);
            }
        }
        // Only now, as others get its room
        self.instances = None;
    }

    pub fn refresh(
        &mut self,
        shared: &Shared,
        scene: &mut RenderScene,
        options: MeshOptions,
        look: &MeshLook,
        source: &SourceLook,
    ) {
        if self.part.indices.is_empty() {
            return;
        }
        if self.part.geometry.buffers().is_none() {
            // It never was there then
            if !self.waits_for_geometry && !self.part.geometry.failed() {
                self.waits_for_geometry = self.part.geometry.when_uploaded(shared.when_ready());
            }
            // It may just have come
            if self.part.geometry.buffers().is_none() {
                return;
            }
        }
        let pipeline_look = PipelineLook {
            selected: look.selected,
            out_of_focus: look.out_of_focus,
            fades: match self.part.is_collision_like {
                true => options.see_through_collision,
                false => look.opacity < 1.0 && self.part.is_model(),
            },
            outlines: options.selection_outline,
        };
        // Until the new pipelines are made it looks as it did, or isn't there yet
        if self.pipelines.as_ref().is_none_or(|(look, _)| *look != pipeline_look) {
            if let Some(ready) = request(shared, &self.part, pipeline_look) {
                self.pipelines = Some((pipeline_look, ready));
            }
        }
        let instances = self.place(&shared.scene, look);
        let Some((instances, (drawn_look, pipelines))) = instances.zip(self.pipelines.as_ref()) else {
            return self.remove(scene);
        };

        let part = &*self.part;
        let draw =
            |geometry: &_, format, indices| MeshDraw::new(geometry, part.vertices.stride, format, indices, instances);
        let Some(mesh) = draw(&part.geometry, part.index_format, part.indices.clone()) else { return };
        let pose = source.pose.as_ref().and_then(|pose| pose.mesh(part.number, part.first_vertex()));
        let wireframe_mesh = match shared.scene.edges() {
            // Its weights go by the number of the vertex, which is another one in the copy
            Edges::OfCopy if options.wireframe && pose.is_none_or(|pose| pose.skin & InstanceData::SKIN_KIND == 0) => {
                let copy = shared.scene.copier.get(&shared.scene.resources, &self.part, shared.when_ready());
                copy.and_then(|copy| draw(&copy.geometry, CopiedMesh::INDEX_FORMAT, 0..copy.index_count))
            }
            _ => None,
        };
        let has_wireframe = shared.scene.edges() == Edges::OfCard || wireframe_mesh.is_some();
        let bounds = world_bounds(part, look, source);
        let new = |mesh: &MeshDraw, pipelines: MeshPipelines| Renderable {
            filter: look.filter,
            groups: look.groups.clone(),
            ..Renderable::new(bounds, mesh.clone(), pipelines)
        };

        let visible = look.visible && source.visible;
        let can_glow = part.material.as_ref().is_some_and(|material| material.material().may_glow());
        let is_covered = pipelines.outline.is_some() && part.outline == Outline::Replaces;
        let casts_shadow = look.casts_shadow && !pipeline_look.fades && part.is_model();
        let main = Renderable {
            order: if drawn_look.is_transparent(part) { DrawOrder::Transparent } else { DrawOrder::Opaque },
            visible: visible && !is_covered,
            can_glow,
            selects: look.selects,
            wireframe_mesh,
            ..new(
                &mesh,
                MeshPipelines {
                    shadow: pipelines.mesh.depth.clone().filter(|_| casts_shadow),
                    wireframe: pipelines.mesh.wireframe.clone().filter(|_| has_wireframe),
                    ..pipelines.mesh.clone()
                },
            )
        };
        let prepass = pipelines.prepass.as_ref().map(|pipeline| Renderable {
            order: DrawOrder::DepthPrepass,
            // While the pipelines of another look are being made, it would hide what is behind the gaps
            visible: visible && *drawn_look == pipeline_look,
            hidden_in_wireframe: true,
            ..new(&mesh, pipeline.clone().into())
        });
        let outline = pipelines.outline.as_ref().map(|pipeline| Renderable {
            visible,
            // The wireframe view shows what is selected by the colour of its lines
            hidden_in_wireframe: true,
            // A click finds it as the mesh, unless that is covered
            ..new(&mesh, pipeline.clone().into())
        });

        put(scene, shared.scene.set, &mut self.mesh, Some(main));
        put(scene, shared.scene.set, &mut self.prepass, prepass);
        put(scene, shared.scene.set, &mut self.outline, outline);
        if let (Some(instances), Some(id)) = (&self.instances, self.mesh) {
            let data = instance_data(part, look, source, pose, id.entity());
            instances.slot.write(&data);
        }
    }

    /// Room for the instances. `None` if there is none.
    fn place(&mut self, scene: &MeshScene, look: &MeshLook) -> Option<Instances> {
        let (pool, count) = match &look.instances {
            Some(instances) => (InstancePool::Grass, instances.len()),
            None => (InstancePool::Meshes, 1),
        };
        if self.instances.as_ref().is_none_or(|placed| (placed.pool, placed.count) != (pool, count)) {
            self.instances = None;
            let size = count as u64 * InstanceData::SIZE;
            let slot = match pool {
                _ if count == 0 => None,
                InstancePool::Grass => scene.resources.grass()?.try_allocate(size, InstanceData::SIZE),
                InstancePool::Meshes => {
                    let slot = scene.resources.instances.allocate(size, InstanceData::SIZE);
                    slot.map_err(|error| scene.resources.gpu.report(error.to_string())).ok()
                }
            }?;
            self.instances = Some(PlacedInstances { pool, count, slot });
        }
        self.instances.as_ref().map(|placed| Instances::all_in(placed.pool, &placed.slot))
    }
}

/// Adds, changes or removes a renderable
fn put(
    scene: &mut RenderScene,
    set: crate::scene_core::RenderSet,
    id: &mut Option<RenderableId>,
    new: Option<Renderable>,
) {
    match (*id, new) {
        (Some(there), Some(new)) => {
            scene.update(there, |renderable| *renderable = new);
        }
        (None, Some(new)) => *id = Some(scene.add(set, new)),
        (Some(there), None) => {
            scene.remove(there);
            *id = None;
        }
        (None, None) => {}
    }
}

/// `None` while some are being made, and for ever if the main one can't be
fn request(shared: &Shared, part: &MeshPart, look: PipelineLook) -> Option<Ready> {
    let scene = &shared.scene;
    let descs = describe(part, look, scene.set, scene.edges(), &scene.layouts);
    let mut is_building = false;
    // All are asked for at once, so that they are made side by side
    let mut request = |desc: &RenderPipelineDesc| match scene.resources.pipelines.request(desc, shared.when_ready()) {
        PipelineState::Ready(pipeline) => Some(pipeline),
        PipelineState::Building => {
            is_building = true;
            None
        }
        PipelineState::Failed => None,
    };
    let main = request(&descs.main);
    let [picking, depth, prepass, outline] =
        [&descs.picking, &descs.depth, &descs.prepass, &descs.outline].map(|desc| desc.as_ref().and_then(&mut request));
    if is_building {
        return None;
    }
    // Whether it casts a shadow is decided with the rest of its look
    let mesh = MeshPipelines { main: main?, picking, shadow: None, depth, wireframe: descs.wireframe };
    Some(Ready { mesh, prepass, outline })
}

fn world_bounds(part: &MeshPart, look: &MeshLook, source: &SourceLook) -> BoundingBox {
    let placed = source.attach * look.world;
    if let Some([first, rest @ ..]) = look.instances.as_deref() {
        // They are at most twice as large, and can be turned any way
        let room = Vector3::splat(part.bounds.size().length() * 2.0);
        let first = first.translation();
        let (min, max) =
            rest.iter().map(Matrix4x4::translation).fold((first, first), |(min, max), at| (min.min(at), max.max(at)));
        return BoundingBox::new(min - room, max + room).transform(&placed);
    }
    let bounds = part.bounds.transform(&(part.local_transform * placed));
    if source.pose.is_none() {
        return bounds;
    }
    // Limbs can swing far out of where they are at rest
    let room = bounds.size() * 1.5 + Vector3::splat(1.0);
    BoundingBox::new(bounds.min - room, bounds.max + room)
}

fn instance_data(
    part: &MeshPart,
    look: &MeshLook,
    source: &SourceLook,
    pose: Option<PosedMesh>,
    entity: u32,
) -> Vec<u8> {
    let placed = source.attach * look.world;
    let local = pose.and_then(|pose| pose.transform).unwrap_or(part.local_transform);
    let is_model = part.is_model();
    let tint = match part.kind {
        PartKind::Model { .. } => look.tint,
        PartKind::Collision => look.collision_color,
        _ => None,
    };
    let mut data = InstanceData {
        material: part.material.as_ref().map_or(0, |material| material.index()),
        first_bone: part.bones.as_ref().map_or(0, |bones| bones.index(crate::flver_model::NODE_SIZE)),
        entity,
        tint: tint.map_or([0; 2], InstanceData::pack_tint),
        ..InstanceData::new(local * placed)
    };
    if is_model {
        data.lighting_set = look.lighting_set.into();
        data.fade = 1.0 - look.opacity.clamp(0.0, 1.0);
        if !look.receives_shadow {
            data.material |= InstanceData::NO_SHADOW_MATERIAL;
        }
    }
    if let Some(pose) = pose {
        data.first_bone = pose.first_bone;
        data.skin = pose.skin;
    }
    // A mesh that isn't skinned has its lightmap where others have their weights
    if let Some(material) = part.material.as_ref().map(|material| material.material()).filter(|_| data.skin == 0) {
        if material.uses_lightmap() {
            let entry = look.lightmaps.as_ref().and_then(|lightmaps| lightmaps.entry(&material.name));
            data.skin = InstanceData::LIGHTMAP | entry.map_or(InstanceData::MISSING_LIGHTMAP, |entry| entry.index());
        }
    }
    match &look.instances {
        None => data.to_bytes().to_vec(),
        Some(instances) => {
            let instance = |instance: &Matrix4x4| InstanceData { world: local * *instance * placed, ..data }.to_bytes();
            instances.iter().flat_map(instance).collect()
        }
    }
}
