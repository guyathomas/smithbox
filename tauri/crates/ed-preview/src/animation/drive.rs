//! Move the meshes bound to a single pose. Followers can have a different bind pose from their
//! leader. Weapons are attached as rigid objects instead, with their own offsets.
use crate::composition::{AnimatedPart, Attachment};
use sb_contract::{AppError, Result};
use sb_io::Matrix4x4;
use sb_render::animation::{Follower, ModelAnimator, Skin};
use sb_render::gpu_core::BufferPool;
use sb_render::mesh_proxies::MeshProxy;
use sb_resources::animation_data::ModelRig;
use std::sync::{Arc, Weak};

#[derive(Clone)]
pub struct Binding {
    mesh: Weak<MeshProxy>,
    pub source: usize,
    rest: Matrix4x4,
}

impl Binding {
    pub fn new(mesh: &Arc<MeshProxy>, source: usize) -> Self {
        let rest = mesh.source_look(source).map_or(Matrix4x4::IDENTITY, |look| look.attach);
        Self { mesh: Arc::downgrade(mesh), source, rest }
    }

    fn skin(&self, origin: Option<&Arc<Skin>>) {
        if let Some(mesh) = self.mesh.upgrade() {
            mesh.change_source(self.source, |look| look.pose = origin.map(|skin| skin.clone() as _));
        }
    }

    fn refresh(&self) {
        if let Some(mesh) = self.mesh.upgrade() {
            mesh.refresh();
        }
    }

    fn attach(&self, transform: Matrix4x4) {
        if let Some(mesh) = self.mesh.upgrade() {
            mesh.change_source(self.source, |look| look.attach = transform);
        }
    }
}

pub struct RiggedPart {
    pub mesh: Binding,
    pub rig: Option<Arc<ModelRig>>,
    pub part: AnimatedPart,
}

enum Part {
    Follows { animator: Box<Follower>, skin: Arc<Skin> },
    Held { attachment: (usize, Matrix4x4), default: (usize, Matrix4x4) },
}

struct Bound {
    mesh: Binding,
    name: String,
    rest: Matrix4x4,
    part: Part,
}

/// A reusable GPU instance. The scene owns the mesh proxies and decides when to bind and unbind
/// the instance. This lets a replacement be prepared before disturbing a running animation.
pub struct Drive {
    pub animator: ModelAnimator,
    meshes: Vec<Binding>,
    skin: Option<Arc<Skin>>,
    parts: Vec<Bound>,
    bound: bool,
}

fn allocate(pool: &Arc<BufferPool>, rig: Arc<ModelRig>) -> Result<Arc<Skin>> {
    Skin::new(pool, rig).map_err(|_| AppError::internal("The viewport has no space for this animation"))
}

impl Drive {
    pub fn new(
        pool: &Arc<BufferPool>,
        animator: ModelAnimator,
        meshes: Vec<Binding>,
        parts: &[RiggedPart],
    ) -> Result<Self> {
        let skin = if meshes.is_empty() { None } else { Some(allocate(pool, animator.rig().clone())?) };
        let mut bound = vec![];
        for RiggedPart { mesh, rig, part } in parts {
            if mesh.mesh.strong_count() == 0 {
                continue;
            }
            let kind = if let Some(Attachment { node, offset }) = &part.attachment {
                let Some(index) = animator.rig().find_node(node) else { continue };
                let anchor = (index, *offset);
                Part::Held { attachment: anchor, default: anchor }
            } else if let Some(rig) = rig {
                Part::Follows {
                    animator: Box::new(Follower::new(rig.clone(), &animator)),
                    skin: allocate(pool, rig.clone())?,
                }
            } else {
                continue;
            };
            bound.push(Bound { mesh: mesh.clone(), name: part.name.clone(), rest: mesh.rest, part: kind });
        }
        Ok(Self { animator, skin, meshes, parts: bound, bound: false })
    }

    /// Put this pose on the models after the previous instance has been unbound.
    pub fn bind(&mut self) {
        if self.bound {
            return;
        }
        self.bound = true;
        for mesh in &self.meshes {
            mesh.skin(self.skin.as_ref());
        }
        for binding in &self.parts {
            if let Part::Follows { skin, .. } = &binding.part {
                binding.mesh.skin(Some(skin));
            }
        }
        self.animator.update(0.0);
        self.publish();
    }

    pub fn unbind(&mut self) {
        if !std::mem::take(&mut self.bound) {
            return;
        }
        for mesh in &self.meshes {
            mesh.skin(None);
        }
        for binding in &self.parts {
            match binding.part {
                Part::Follows { .. } => binding.mesh.skin(None),
                Part::Held { .. } => binding.mesh.attach(binding.rest),
            }
        }
    }

    /// Transfer a weapon to another bone. Pass None to restore the character's default grip.
    pub fn attachment(&mut self, name: &str, value: Option<&Attachment>) -> bool {
        self.attach(|binding| binding.name.eq_ignore_ascii_case(name), value)
    }

    /// The source index identifies one hand even when the character
    /// carries the same model twice.
    pub fn attachment_at(&mut self, source: usize, value: Option<&Attachment>) -> bool {
        self.attach(|binding| binding.mesh.source == source, value)
    }

    fn attach(&mut self, select: impl Fn(&Bound) -> bool, value: Option<&Attachment>) -> bool {
        let mut changed = false;
        for binding in &mut self.parts {
            if !select(binding) {
                continue;
            }
            let Part::Held { attachment, default } = &mut binding.part else { continue };
            let next = if let Some(attached) = value {
                let Some(node) = self.animator.rig().find_node(&attached.node) else { return false };
                (node, attached.offset)
            } else {
                *default
            };
            if *attachment == next {
                changed = true;
                continue;
            }
            *attachment = next;
            if self.bound {
                binding.mesh.attach(attachment.1 * self.animator.nodes()[attachment.0]);
            }
            changed = true;
        }
        changed
    }

    /// Upload a new pose and follow any moved bones. Fully skinned geometry needs no rebuild.
    pub fn publish(&mut self) {
        if !self.bound {
            return;
        }
        if let Some(skin) = &self.skin {
            skin.update(&self.animator);
            if skin.has_rigid_meshes() {
                for mesh in &self.meshes {
                    mesh.refresh()
                }
            }
        }
        for binding in &mut self.parts {
            match &mut binding.part {
                Part::Follows { animator, skin } => {
                    if animator.follow(&self.animator) {
                        skin.update_part(animator);
                        if skin.has_rigid_meshes() {
                            binding.mesh.refresh()
                        }
                    }
                }
                Part::Held { attachment: (node, offset), .. } => {
                    binding.mesh.attach(*offset * self.animator.nodes()[*node]);
                }
            }
        }
    }

    pub fn update(&mut self, elapsed: f32) -> bool {
        if !self.animator.update(elapsed) {
            return false;
        }
        self.publish();
        true
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        self.unbind();
    }
}
