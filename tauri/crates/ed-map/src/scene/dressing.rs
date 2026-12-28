//! Additional meshes share their parent's selection and draw groups. A motion changes the
//! placement once, without rebuilding a grass patch or rereading a prefab map.
use std::collections::BTreeMap;
use std::sync::Arc;

use sb_io::Matrix4x4;
use sb_render::mesh_proxies::MeshProxy;
use sb_settings::RenderFilter;
use sb_viewport::DrawGroups;

pub(super) type Layers = BTreeMap<u32, Arc<Layer>>;

#[derive(Default)]
pub(super) struct Layer {
    pub proxies: Vec<(Matrix4x4, MeshProxy)>,
}

impl Layer {
    pub fn matches(&self, filters: RenderFilter) -> bool {
        self.proxies.iter().any(|(_, mesh)| {
            let look = mesh.look();
            look.filter.0 & filters.0 != 0 && mesh.has_triangles()
        })
    }

    pub fn apply(
        &self,
        parent: Matrix4x4,
        visible: bool,
        groups: &Arc<DrawGroups>,
        selected: bool,
        ghost: bool,
        shadows: (bool, bool),
    ) {
        let groups = groups.groups.is_some().then(|| groups.clone());
        for (local, proxy) in &self.proxies {
            let world = *local * parent;
            let current = proxy.look();
            if current.world != world
                || current.visible != visible
                || current.groups != groups
                || current.selected != selected
                || current.out_of_focus != ghost
                || (current.casts_shadow, current.receives_shadow) != shadows
            {
                proxy.change(|look| {
                    look.world = world;
                    look.visible = visible;
                    look.groups = groups.clone();
                    look.selected = selected;
                    look.out_of_focus = ghost;
                    (look.casts_shadow, look.receives_shadow) = shadows;
                })
            }
        }
    }
}
