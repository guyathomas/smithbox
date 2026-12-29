//! Effects that use the opaque depth and surface data. Half-size intermediates retain enough
//! precision for the large depth ranges in outdoor maps.
use parking_lot::Mutex;
use sb_io::{Matrix4x4, Vector4};
use std::sync::Arc;
use wgpu::{BindingType, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDimension};

use super::super::target::texture;
use crate::scene_core::SceneResources;

pub mod ambient;
pub mod reflection;
pub mod shaft;
pub mod temporal;

const DEPTH: BindingType = BindingType::Texture {
    sample_type: TextureSampleType::Depth,
    view_dimension: TextureViewDimension::D2,
    multisampled: false,
};

/// Attachments made by earlier passes are inspectable at the end of this frame.
#[derive(Default, Clone)]
pub struct Inspection {
    pub visibility: Arc<Mutex<Option<TextureView>>>,
    pub trace: Arc<Mutex<Option<TextureView>>>,
}

fn vector(v: Vector4) -> [f32; 4] {
    [v.x, v.y, v.z, v.w]
}

fn matrix(m: Matrix4x4) -> [[f32; 4]; 4] {
    m.rows().map(vector)
}

fn half(size: [u32; 2]) -> [u32; 2] {
    size.map(|n| (n / 2).max(1))
}

#[derive(Default)]
struct Targets {
    size: [u32; 2],
    views: Vec<TextureView>,
}

impl Targets {
    fn ensure(&mut self, resources: &SceneResources, name: &str, size: [u32; 2], formats: &[TextureFormat]) -> bool {
        if self.size != size || self.views.len() != formats.len() {
            self.views.clear();
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            for &format in formats {
                let Some(view) = texture(&resources.gpu, name, size, format, usage) else {
                    self.views.clear();
                    return false;
                };
                self.views.push(view);
            }
            self.size = size;
        }
        true
    }
}
