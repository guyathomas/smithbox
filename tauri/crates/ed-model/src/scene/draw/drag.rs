//! A drag changes only the displayed transforms until release. Work on the rig alone
//! so that a mouse move needn't copy the model's vertex buffers or modify the undo stream.
use super::{Drawn, Flver2, Matrix4x4, ObjectKind, Placed, Proxy, Quaternion, Snapshot};
use crate::model_core::{
    pose::{DummyChange, NodeChange, Pose},
    ModelDoc,
};
use std::sync::Arc;

impl Drawn {
    pub(in crate::scene) fn preview_drag(
        &mut self,
        model: &ModelDoc,
        objects: &[u32],
        from: &Pose,
        to: &Pose,
        scale: bool,
        display: Quaternion,
    ) {
        if self.doc != Some(model.id) {
            return;
        }
        let flver = model.flver();
        let mut preview = None;
        for &object in objects {
            let placed = match model.place(object) {
                Some((ObjectKind::Node, index)) => Placed::Node(index),
                Some((ObjectKind::Dummy, index)) => Placed::Dummy(index),
                _ => continue,
            };
            let Some(pose) = placed.dragged(flver, display, from, to) else { continue };
            let rig = preview.get_or_insert_with(|| Flver2 {
                nodes: flver.nodes.clone(),
                dummies: flver.dummies.clone(),
                ..Default::default()
            });
            match placed {
                Placed::Node(index) => {
                    let node = &mut rig.nodes[index];
                    let Some(new) = NodeChange::new(node, &pose, scale) else { continue };
                    node.translation = new.translation;
                    node.rotation = new.rotation.unwrap_or(node.rotation);
                    node.scale = new.scale.unwrap_or(node.scale);
                }
                Placed::Dummy(index) => {
                    let dummy = &mut rig.dummies[index];
                    let Some(new) = DummyChange::new(dummy, &pose) else { continue };
                    dummy.position = new.position;
                    (dummy.forward, dummy.upward) = new.directions.unwrap_or((dummy.forward, dummy.upward));
                }
            }
        }
        if let Some(rig) = preview {
            self.update_rig(&rig);
        }
        self.move_meshes(objects, crate::model_core::pose::mesh_movement(display, from, to), false);
    }

    pub(in crate::scene) fn finish_drag(&mut self, snapshot: &Snapshot, objects: &[u32], movement: Option<Matrix4x4>) {
        if self.doc != Some(snapshot.doc) {
            return;
        }
        self.update_rig(&snapshot.flver);
        self.places.clone_from(&snapshot.places);
        let moved = self.move_meshes(objects, movement, true);
        if moved || self.moved.is_some() {
            self.moved = Some(Arc::downgrade(&snapshot.flver));
        }
    }

    fn move_meshes(&mut self, objects: &[u32], movement: Option<Matrix4x4>, commit: bool) -> bool {
        let display = Matrix4x4::from_quaternion(self.display.unwrap_or(Quaternion::IDENTITY));
        let mut changed = false;
        for id in objects {
            let Some(object) = self.objects.get_mut(id).filter(|object| object.kind == ObjectKind::Mesh) else {
                continue;
            };
            let Proxy::Mesh(proxy) = &object.proxy else { continue };
            let local = movement.map_or(object.local, |delta| object.local * delta);
            proxy.change(|look| look.world = local * display);
            if commit && movement.is_some() {
                object.local = local;
                changed = true;
            }
        }
        changed
    }

    pub(super) fn update_rig(&mut self, rig: &Flver2) {
        let display = Matrix4x4::from_quaternion(self.display.unwrap_or(Quaternion::IDENTITY));
        // Recompute the full hierarchy. A selected child whose parent is moving
        // follows that parent once, even if its own fields have stayed the same.
        for (index, &id) in self.node_ids.iter().enumerate().chain(self.dummy_ids.iter().enumerate()) {
            let Some(object) = self.objects.get_mut(&id) else { continue };
            let Proxy::Marker(proxy) = &object.proxy else { continue };
            let placed = match object.kind {
                ObjectKind::Node => {
                    if let Some(node) = rig.nodes.get(index) {
                        object.label.clone_from(&node.name);
                    }
                    Placed::Node(index)
                }
                _ => {
                    if let Some(dummy) = rig.dummies.get(index) {
                        object.label = dummy.reference_id.to_string();
                    }
                    Placed::Dummy(index)
                }
            };
            let Some(local) = placed.world_matrix(rig, Quaternion::IDENTITY) else { continue };
            object.local = local;
            let world = self.deltas.get(&id).map_or(local, |delta| local * *delta) * display;
            proxy.change(|look| look.world = world);
        }
    }
}
