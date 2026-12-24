//! The pipelines of the wireframe view, which aren't made until it is shown

use std::collections::HashMap;
use std::sync::Arc;

use super::{ChangeSender, RenderScene, RenderableId};
use crate::gpu_core::{PipelineState, Pipelines, RenderPipelineDesc};

impl RenderScene {
    /// Has the pipelines of the wireframe view made that aren't there yet. Call it in each frame of that view, before
    /// [`RenderScene::list_view`].
    ///
    /// They are made on other threads. Until then a mesh is drawn as always, and then a change that is sent with `changes`,
    /// which must be those of this scene, gives it its pipeline.
    pub fn request_wireframes(&mut self, pipelines: &Pipelines, changes: &ChangeSender) {
        // Most meshes share theirs with others, and each is only asked for once
        #[expect(clippy::mutable_key_type, reason = "a layout is only compared by which one it is")]
        let mut wanted: HashMap<Arc<RenderPipelineDesc>, Vec<RenderableId>> = HashMap::new();
        for (id, desc) in self.take_new_wireframes() {
            wanted.entry(desc).or_default().push(id);
        }
        for (desc, ids) in wanted {
            let ids: Arc<[RenderableId]> = ids.into();
            let (built_desc, built_ids, changes) = (desc.clone(), ids.clone(), changes.clone());
            let when_built = move || {
                changes.send(move |scene, resources| {
                    if let PipelineState::Ready(pipeline) = resources.pipelines.request(&built_desc, || {}) {
                        scene.set_wireframes(&built_ids, &built_desc, &pipeline);
                    }
                });
            };
            if let PipelineState::Ready(pipeline) = pipelines.request(&desc, when_built) {
                self.set_wireframes(&ids, &desc, &pipeline);
            }
        }
    }
}
