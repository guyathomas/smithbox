//! That nothing is compiled twice. A pipeline can take a second, so the view would stand still in every frame, and nothing
//! else would tell.

use std::sync::{mpsc, Arc};
use std::time::Duration;

use wgpu::TextureFormat;

use super::memory_tests::gpu;
use super::*;

const TIMEOUT: Duration = Duration::from_secs(60);

fn desc(id: u16) -> RenderPipelineDesc {
    let mut desc = RenderPipelineDesc::full_screen(ShaderKey::new("White"), vec![], TextureFormat::Rgba8Unorm);
    desc.constants = Constants::new().with(1000, id);
    desc
}

#[test]
fn nothing_is_compiled_twice() {
    let Some((_alone, gpu)) = gpu() else { return };
    const FILES: ShaderFiles = &[(
        "White.wgsl",
        "#include \"FullScreen.wgsl\"\n@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }",
    )];
    let pipelines = Pipelines::new(&gpu, Shaders::new(&gpu, &[SHADERS, FILES]));
    let (done, built) = mpsc::channel();
    let request = |id| {
        let done = done.clone();
        pipelines.request(&desc(id), move || done.send(()).unwrap())
    };
    assert!(matches!(request(0), PipelineState::Building));
    built.recv_timeout(TIMEOUT).unwrap();
    for _ in 0..3 {
        assert!(matches!(request(0), PipelineState::Ready(_)));
        pipelines.render(&desc(0)).unwrap();
    }
    assert_eq!(pipelines.made(), 1);
    let shader = || pipelines.shaders().get(&ShaderKey::new("White")).unwrap();
    assert!(Arc::ptr_eq(&shader(), &shader()));

    // What this thread makes is no longer made by the others, but for what they have begun
    for id in 1..=60 {
        assert!(matches!(request(id), PipelineState::Building));
    }
    for id in (1..=60).rev() {
        pipelines.render(&desc(id)).unwrap();
    }
    for _ in 1..=60 {
        built.recv_timeout(TIMEOUT).unwrap();
    }
    drop(done);
    assert!((61..=65).contains(&pipelines.made()), "{}", pipelines.made());
}
