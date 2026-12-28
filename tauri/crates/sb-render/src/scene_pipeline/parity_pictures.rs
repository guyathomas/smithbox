//! For the tests that draw what the C# has drawn, from the same pictures: these on the graphics card, and what is in the files of a test

use std::sync::Arc;

use half::f16;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use serde_json::Value;
use wgpu::{ShaderStages, TextureFormat, TextureUsages, TextureView};

use super::{
    post::gpu,
    target::{depth_attachment, texture as create_texture},
    DEPTH_FORMAT,
};
use crate::gpu_core::{RenderPipelineDesc, ShaderFiles, ShaderKey};
use crate::scene_core::SceneResources;
use crate::textures::{TextureKind, TextureSlot};

/// Puts a colour into a depth texture, which nothing can be copied to
pub const TEST_FILES: ShaderFiles = &[(
    "TestDepth.wgsl",
    "#include \"FullScreen.wgsl\"
    @group(0) @binding(0) var colors: texture_2d<f32>;
    @fragment fn fs_main(in: FullScreenVertex) -> @builtin(frag_depth) f32 {
        return textureLoad(colors, vec2<i32>(in.position.xy), 0).r;
    }",
)];

/// Puts pictures on the graphics card
pub struct Pictures {
    resources: Arc<SceneResources>,
    depth: (wgpu::RenderPipeline, wgpu::BindGroupLayout),
}

impl Pictures {
    /// The resources need [`TEST_FILES`]
    pub fn new(resources: &Arc<SceneResources>) -> Self {
        let colors = gpu::layout(resources, "test", &[gpu::FETCH], ShaderStages::FRAGMENT);
        let mut desc = RenderPipelineDesc::full_screen(ShaderKey::new("TestDepth"), vec![colors.clone()], DEPTH_FORMAT);
        desc.targets = Vec::new();
        desc.depth = Some(super::depth_state(true));
        Self { depth: (resources.pipelines.render(&desc).unwrap(), colors), resources: resources.clone() }
    }

    pub fn upload(&self, format: TextureFormat, size: [u32; 2], bytes: &[u8]) -> TextureView {
        let usage = TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_DST
            | TextureUsages::COPY_SRC
            | TextureUsages::RENDER_ATTACHMENT;
        let view = create_texture(&self.resources.gpu, "test", size, format, usage).unwrap();
        let texture = view.texture();
        let bytes_per_row = Some(bytes.len() as u32 / size[1]);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row, rows_per_image: None };
        self.resources.gpu.queue.write_texture(texture.as_image_copy(), bytes, layout, texture.size());
        view
    }

    pub fn depth(&self, size: [u32; 2], bytes: &[u8]) -> TextureView {
        let colors = self.upload(TextureFormat::R32Float, size, bytes);
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
        let depth = create_texture(&self.resources.gpu, "test", size, DEPTH_FORMAT, usage).unwrap();
        let group =
            gpu::bindings(&self.resources, "test", &self.depth.1, &[wgpu::BindingResource::TextureView(&colors)]);
        let mut encoder = self.resources.gpu.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(depth_attachment(&depth, true)),
            ..Default::default()
        });
        pass.set_pipeline(&self.depth.0);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.resources.gpu.queue.submit([encoder.finish()]);
        depth
    }

    pub fn texture(&self, size: [u32; 2], bytes: &[u8]) -> TextureSlot {
        let slot = self.resources.textures.reserve(TextureKind::D2).unwrap();
        slot.fill(self.upload(TextureFormat::Rgba8Unorm, size, bytes).texture().clone()).unwrap();
        slot
    }
}

pub fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value}")) as f32
}

pub fn whole(value: &Value) -> i32 {
    value.as_i64().unwrap() as i32
}

pub fn is(value: &Value) -> bool {
    value.as_bool().unwrap()
}

pub fn vector2(value: &Value) -> Vector2 {
    Vector2::new(number(&value["X"]), number(&value["Y"]))
}

pub fn vector3(value: &Value) -> Vector3 {
    Vector3::new(number(&value["X"]), number(&value["Y"]), number(&value["Z"]))
}

pub fn vector4(value: &Value) -> Vector4 {
    vector3(value).extend(number(&value["W"]))
}

pub fn matrix(value: &Value) -> Matrix4x4 {
    let row = |at: usize| {
        Vector4::new(number(&value[at]), number(&value[at + 1]), number(&value[at + 2]), number(&value[at + 3]))
    };
    Matrix4x4::from([row(0), row(4), row(8), row(12)])
}

pub fn halves(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<2>().0.iter().map(|&bytes| f16::from_le_bytes(bytes).to_f32()).collect()
}

/// How far apart two pictures are at the worst place, as a part of the light that is there or was there before
pub fn differs(ours: &[u8], theirs: &[u8], before: &[u8]) -> f32 {
    assert_eq!(ours.len(), theirs.len());
    assert_eq!(ours.len(), before.len());
    assert_eq!(ours.len() % 2, 0);
    let numbers = halves(ours).into_iter().zip(halves(theirs)).zip(halves(before));
    let apart = numbers.map(|((ours, theirs), before)| {
        assert!(ours.is_finite() && theirs.is_finite(), "{ours} {theirs}");
        (ours - theirs).abs() / theirs.abs().max(before.abs()).max(0.05)
    });
    apart.fold(0.0, f32::max)
}
