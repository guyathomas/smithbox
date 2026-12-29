//! Exercise the real editor commands and presenter, including the case of a software Vulkan device.
use std::sync::{mpsc, Arc};
use std::time::Duration;

use sb_contract::Host;
use sb_render::gpu_core::{Gpu, GpuOptions};
use sb_render::presenter::protocol::{FrameRequest, PixelFormat};
use sb_render::presenter::{FramePresenter, MovingQuality, ViewportId, Viewports};
use sb_render::scene_core::SceneSizes;
use sb_render::textures::TableSizes;
use sb_render::viewport_host::{Card, Graphics};

pub fn with_card(host: &Host) -> bool {
    let gpu = match Gpu::open(GpuOptions { validation: true, ..Default::default() }) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var("SMITHBOX_REQUIRE_GPU").is_ok_and(|value| !value.is_empty()) => panic!("{error}"),
        Err(error) => {
            eprintln!("left out: {error}");
            return false;
        }
    };
    let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 18, bones: 1 << 16, textures };
    let card = Card::new(&gpu, sizes).unwrap();
    host.shared.get::<Graphics>().set(&host.shared, card);
    true
}

/// Run the editor's real release, then finish both viewport workers before the test exits.
/// The command may hold a project lock that the drawing thread needs, so wait only after it returns.
#[allow(dead_code)] // Some tests share the card setup without opening a viewport.
pub fn release<T>(host: &Host, id: ViewportId, release: impl FnOnce() -> T) -> T {
    let mut held = host.shared.get::<Viewports>().get(id).expect("the viewport is open");
    let result = release();
    let end = std::time::Instant::now() + Duration::from_secs(60);
    // The closer removes the entry before dropping its own Arc. Take the final reference here
    // so Viewport::drop joins the drawing and sending threads on this test thread.
    loop {
        match Arc::try_unwrap(held) {
            Ok(viewport) => {
                drop(viewport);
                return result;
            }
            Err(viewport) => held = viewport,
        }
        assert!(std::time::Instant::now() < end, "the editor did not release viewport {id:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Picture(mpsc::Sender<Vec<u8>>);

impl FramePresenter for Picture {
    fn present(&self, _: &[u8], pixels: &[u8]) -> std::io::Result<()> {
        let _ = self.0.send(pixels.to_vec());
        Ok(())
    }
    fn stop(&self) {}
}

pub fn draw(host: &Host, id: ViewportId) -> Vec<u8> {
    let viewport = host.shared.get::<Viewports>().get(id).unwrap();
    viewport.set_moving_quality(MovingQuality { format: PixelFormat::Rgba, scale: 1.0 });
    let (tx, rx) = mpsc::channel();
    let connection = viewport.connect(Arc::new(Picture(tx)));
    // Loading pictures can contain only the background while the scene queue uploads the geometry.
    let request = |pictures| {
        assert!(connection.request(FrameRequest { size: [320, 240], pictures, ..Default::default() }));
    };
    let mut credits = 2;
    request(credits);
    let end = std::time::Instant::now() + Duration::from_secs(180);
    loop {
        let pixels = rx
            .recv_timeout(end.saturating_duration_since(std::time::Instant::now()))
            .expect("The viewport stayed blank");
        assert_eq!(pixels.len(), 320 * 240 * 4);
        if pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]) {
            connection.close();
            return pixels;
        }
        // The first shader compilation on a busy software adapter can outlast a fixed allowance.
        // Match the browser and return a credit whenever a frame is consumed.
        credits += 1;
        request(credits);
    }
}
