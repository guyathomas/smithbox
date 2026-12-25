//! For the tests that draw. Without a graphics card a software one does: lavapipe on Linux (`mesa-vulkan-drivers`), WARP on
//! Windows.

#![allow(dead_code)] // Each test file uses its own part of this

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sb_render::gpu_core::{Gpu, GpuError, GpuOptions, Image};

/// A card for one test, which fails if anything was done wrong with it. Only one is there at a time: the Vulkan validation
/// layers sometimes crash when a card is opened while another is used. So a test that opens a second one before it has
/// dropped the first waits for ever.
pub struct TestGpu {
    gpu: Arc<Gpu>,
    expects_errors: AtomicBool,
    // The first of several has it
    _alone: Option<MutexGuard<'static, ()>>,
}

/// Metal has its own anisotropic filter and its own say on which pixels an edge covers. The pictures of the C# come from a
/// software card.
pub fn is_metal(gpu: &TestGpu) -> bool {
    gpu.info.backend == wgpu::Backend::Metal
}

/// `None`, and the test is to be left out, where there is no card at all. With `SMITHBOX_REQUIRE_GPU`, as in CI, it fails.
pub fn gpu() -> Option<TestGpu> {
    open(true)
}

pub fn open(validation: bool) -> Option<TestGpu> {
    open_all(1, validation).map(|mut all| all.remove(0))
}

/// One for each thread of a test that draws much, without the validation layers
pub fn several(count: usize) -> Option<Vec<TestGpu>> {
    open_all(count, false)
}

fn open_all(count: usize, validation: bool) -> Option<Vec<TestGpu>> {
    // Fails when it is set already, by another test
    let _ = log::set_logger(&DriverErrors);
    log::set_max_level(log::LevelFilter::Error);
    static ALONE: Mutex<()> = Mutex::new(());
    // It is poisoned after a test that failed, which says nothing about this one
    let mut alone = Some(ALONE.lock().unwrap_or_else(PoisonError::into_inner));
    let open = |_| -> Result<TestGpu, GpuError> {
        let gpu = Gpu::open(GpuOptions { validation, ..Default::default() })?;
        Ok(TestGpu { gpu, expects_errors: false.into(), _alone: alone.take() })
    };
    match (0..count).map(open).collect::<Result<_, _>>() {
        Ok(all) => Some(all),
        Err(error) if std::env::var("SMITHBOX_REQUIRE_GPU").is_ok_and(|value| !value.is_empty()) => panic!("{error}"),
        Err(error) => {
            eprintln!("left out: {error}");
            None
        }
    }
}

/// What the driver's own checks find (`vulkan-validationlayers` on Linux). wgpu only logs it, without saying of which
/// device, so it fails every test that runs then.
struct DriverErrors;

static DRIVER_ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for DriverErrors {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() == log::Level::Error && metadata.target().starts_with("wgpu_hal")
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            DRIVER_ERRORS.lock().unwrap().push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

impl TestGpu {
    /// The errors so far, for tests that make some. They no longer fail the test then.
    pub fn take_errors(&self) -> Vec<String> {
        self.expects_errors.store(true, SeqCst);
        self.errors()
    }

    pub fn encoder(&self) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(&Default::default())
    }

    pub fn submit(&self, encoder: wgpu::CommandEncoder) {
        self.queue.submit([encoder.finish()]);
    }

    /// A texture to draw to and read back
    pub fn target(&self, width: u32, height: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }
}

impl Deref for TestGpu {
    type Target = Arc<Gpu>;

    fn deref(&self) -> &Arc<Gpu> {
        &self.gpu
    }
}

impl Drop for TestGpu {
    fn drop(&mut self) {
        if !std::thread::panicking() && !self.expects_errors.load(SeqCst) {
            assert_eq!(self.errors(), Vec::<String>::new());
            assert_eq!(self.lost(), None);
            assert_eq!(*DRIVER_ERRORS.lock().unwrap(), Vec::<String>::new());
        }
    }
}

/// Compares an RGBA8 image with `tests/fixtures/<name>.png`. Cards differ a little, so a channel may be off by
/// `tolerance`, and one pixel in 500 by more, for edges. With `UPDATE_IMAGES` set the file is written instead: look at it
/// before committing it.
#[track_caller]
pub fn assert_image(name: &str, image: &Image, tolerance: u8) {
    let expected_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name).with_extension("png");
    if std::env::var_os("UPDATE_IMAGES").is_some() {
        return write_png(&expected_path, image);
    }
    let (width, height, expected) = read_png(&expected_path);
    let differs = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > tolerance);
    let count = image.bytes.chunks(4).zip(expected.chunks(4)).filter(differs).count();
    let allowed = (width * height / 500) as usize;
    if (image.width, image.height) != (width, height) || count > allowed {
        let actual = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name).with_extension("png");
        write_png(&actual, image);
        panic!("{count} pixels of {name} differ, {allowed} may. It was drawn as {}", actual.display());
    }
}

fn write_png(path: &Path, image: &Image) {
    assert_eq!(image.format.remove_srgb_suffix(), wgpu::TextureFormat::Rgba8Unorm);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&image.bytes).unwrap();
}

fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = std::fs::File::open(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!((info.color_type, info.bit_depth), (png::ColorType::Rgba, png::BitDepth::Eight));
    (info.width, info.height, bytes)
}
