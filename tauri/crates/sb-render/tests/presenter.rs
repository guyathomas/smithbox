mod common;

use std::collections::VecDeque;
use std::io;
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{gpu, TestGpu};
use parking_lot::Mutex;
use sb_contract::{assert_bindings, Answer, Call, Host, Registry, Shared};
use sb_render::gpu_core::{self, Pipelines, RenderPipelineDesc, ShaderFiles, ShaderKey, Shaders};
use sb_render::presenter::protocol::{Camera, FrameRequest, InputEvent, Modifiers, PixelFormat};
use sb_render::presenter::{self, *};
use serde_json::json;
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

const TIMEOUT: Duration = Duration::from_secs(30);
/// Longer than a viewport waits before the final picture
const REST: Duration = Duration::from_millis(400);
const PAGE: &str = "http://tauri.localhost";

#[test]
fn bindings() {
    assert_bindings("sb-render/presenter", presenter::register);
}

/// Shows a gradient, of colours above and of greys below, and does what the test tells it
struct TestScene {
    script: Arc<Mutex<Script>>,
    pipeline: wgpu::RenderPipeline,
}

#[derive(Default)]
struct Script {
    /// What `advance` answers, and then `None`
    changes: VecDeque<Change>,
    inputs: Vec<InputEvent>,
    panics: bool,
}

const FILES: ShaderFiles = &[(
    "Gradient.wgsl",
    "#include \"FullScreen.wgsl\"
    @fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
        let x = in.uv.x;
        return vec4<f32>(select(vec3<f32>(x, in.uv.y, 1.0 - x), vec3<f32>(x), in.uv.y > 0.51), 1.0);
    }",
)];

impl Scene for TestScene {
    fn input(&mut self, _: [u32; 2], events: &[InputEvent]) {
        self.script.lock().inputs.extend_from_slice(events);
    }

    fn advance(&mut self) -> Change {
        let mut script = self.script.lock();
        assert!(!script.panics, "on purpose");
        script.changes.pop_front().unwrap_or(Change::None)
    }

    fn draw(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: [u32; 2]) -> Camera {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.draw(0..3, 0..1);
        let mut view = [0.0; 16];
        view[..2].copy_from_slice(&size.map(|length| length as f32));
        Camera { view, projection: [2.5; 16] }
    }
}

struct Setup {
    pipelines: Pipelines,
    host: Arc<Host>,
    viewports: Arc<Viewports>,
    gpu: TestGpu,
}

impl Setup {
    fn new() -> Option<Self> {
        let gpu = gpu()?;
        let pipelines = Pipelines::new(&gpu, Shaders::new(&gpu, &[gpu_core::SHADERS, presenter::SHADERS, FILES]));
        let mut registry = Registry::default();
        sb_render::register(&mut registry);
        let shared = Shared::default();
        let viewports = shared.get::<Viewports>();
        Some(Self { pipelines, host: Host::new(shared, registry), viewports, gpu })
    }

    fn open(&self) -> (Arc<Viewport>, Arc<Mutex<Script>>) {
        let script = Arc::new(Mutex::new(Script::default()));
        let desc = RenderPipelineDesc::full_screen(ShaderKey::new("Gradient"), vec![], TARGET_FORMAT);
        let scene = TestScene { script: script.clone(), pipeline: self.pipelines.render(&desc).unwrap() };
        (self.viewports.open(&self.gpu, &self.pipelines, || Box::new(scene)).unwrap(), script)
    }

    fn call(&self, name: &str, args: serde_json::Value) -> sb_contract::Result<Answer> {
        self.host.call(Call { name: name.to_owned(), project: None, args })
    }
}

#[derive(Debug, Clone)]
struct Picture {
    number: u32,
    input: u32,
    size: [u32; 2],
    format: u32,
    stride: usize,
    is_final: bool,
    camera: Vec<f32>,
    pixels: Vec<u8>,
}

/// Reads a picture as the page does
fn parse(bytes: &[u8]) -> Picture {
    let number = |index: usize| u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap());
    let start = number(0) as usize;
    Picture {
        number: number(1),
        input: number(2),
        size: [number(3), number(4)],
        format: number(5),
        stride: number(6) as usize,
        is_final: number(7) == 1,
        camera: (11..43).map(|index| f32::from_bits(number(index))).collect(),
        pixels: bytes[start..].to_vec(),
    }
}

/// RGB, whatever the format is
fn colors(picture: &Picture) -> Vec<[u8; 3]> {
    let [width, height] = picture.size.map(|length| length as usize);
    let at = |x: usize, y: usize| -> [u8; 3] {
        if picture.format == PixelFormat::Rgba as u32 {
            return picture.pixels[y * picture.stride + x * 4..][..3].try_into().unwrap();
        }
        let blue = picture.stride * height + y / 2 * picture.stride / 2 + x / 2;
        let red = blue + picture.stride / 2 * height.div_ceil(2);
        let color = |index: usize| (f32::from(picture.pixels[index]) - 128.0) / 255.0;
        let (light, blue, red) = (f32::from(picture.pixels[y * picture.stride + x]) / 255.0, color(blue), color(red));
        [light + 1.5748 * red, light - 0.1873 * blue - 0.4681 * red, light + 1.8556 * blue]
            .map(|value| (value * 255.0).round() as u8)
    };
    (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect()
}

/// A page without a socket
struct Direct {
    connection: Connection,
    pictures: Receiver<Picture>,
}

struct DirectPresenter(Mutex<Sender<Picture>>);

impl FramePresenter for DirectPresenter {
    fn present(&self, header: &[u8], pixels: &[u8]) -> io::Result<()> {
        let picture = parse(&[header, pixels].concat());
        self.0.lock().send(picture).map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    fn stop(&self) {}
}

impl Direct {
    fn new(viewport: &Viewport) -> Self {
        let (send, pictures) = mpsc::channel();
        Self { connection: viewport.connect(Arc::new(DirectPresenter(Mutex::new(send)))), pictures }
    }

    fn ask(&self, size: [u32; 2], pictures: u32, input: u32, events: Vec<InputEvent>) {
        assert!(self.connection.request(FrameRequest { size, pictures, input, events }));
    }

    #[track_caller]
    fn next(&self) -> Picture {
        self.pictures.recv_timeout(TIMEOUT).unwrap()
    }

    #[track_caller]
    fn nothing(&self) {
        assert_eq!(self.pictures.recv_timeout(REST).map(|picture| picture.number).ok(), None);
    }
}

fn key(code: &str) -> InputEvent {
    InputEvent::KeyDown { code: code.to_owned(), modifiers: Modifiers::default() }
}

#[test]
fn draws_only_what_is_asked_for_and_new() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let page = Direct::new(&viewport);
    // There is no canvas yet
    page.ask([0, 100], 1, 0, vec![]);
    page.nothing();
    page.ask([70, 40], 1, 0, vec![]);
    let first = page.next();
    assert_eq!((first.number, first.size, first.is_final), (1, [70, 40], true));
    assert_eq!((&first.camera[..3], first.camera[16]), (&[70.0, 40.0, 0.0][..], 2.5));

    // It may, but nothing has changed, nor does this input change anything
    page.ask([70, 40], 5, 3, vec![key("KeyA")]);
    page.nothing();
    script.lock().changes.push_back(Change::Still);
    page.ask([70, 40], 5, 4, vec![key("KeyB")]);
    let second = page.next();
    assert_eq!((second.number, second.input, second.is_final), (2, 4, true));
    assert_eq!(script.lock().inputs, [InputEvent::Blur, key("KeyA"), key("KeyB")]);

    // A change that isn't from the page
    script.lock().changes.push_back(Change::Still);
    page.nothing();
    viewport.changed();
    assert_eq!(page.next().number, 3);

    // Another size is always a new picture
    page.ask([71, 40], 5, 4, vec![]);
    assert_eq!(page.next().size, [71, 40]);

    // Nothing more may be sent than the page can take
    script.lock().changes.extend([Change::Still; 10]);
    for _ in 0..5 {
        viewport.changed();
    }
    assert_eq!(page.next().number, 5);
    viewport.changed();
    page.nothing();
    page.ask([71, 40], 6, 4, vec![]);
    viewport.changed();
    assert_eq!(page.next().number, 6);
}

#[test]
fn is_quick_while_moving_and_good_at_rest() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let page = Direct::new(&viewport);
    // Odd, so that rows and planes have to be filled up
    page.ask([75, 43], 100, 0, vec![]);
    let still = page.next();
    assert_eq!((still.format, still.stride), (PixelFormat::Rgba as u32, 512));

    script.lock().changes.extend([Change::Moving; 4]);
    let begun = Instant::now();
    viewport.changed();
    let moving: Vec<_> = (0..4).map(|_| page.next()).collect();
    assert!(moving.iter().all(|picture| !picture.is_final && picture.format == PixelFormat::Planes as u32));
    assert_eq!((moving[0].stride, moving[0].pixels.len()), (80, 80 * (43 + 22)));
    let last = page.next();
    assert!(last.is_final && begun.elapsed() >= Duration::from_millis(150));
    assert_eq!((last.number, &last.pixels), (6, &still.pixels));
    page.nothing();

    let expected = colors(&still);
    assert_eq!((expected[74], expected[75 * 43 - 1]), ([253, 3, 2], [253, 253, 253]));
    for (index, (shown, expected)) in colors(&moving[0]).iter().zip(&expected).enumerate() {
        // Pixels share their colour in fours, which only shows where there is one. Row 21 is the last above the middle
        let tolerance = if index < 75 * 22 { 7 } else { 1 };
        let is_close = shown.iter().zip(expected).all(|(a, b)| a.abs_diff(*b) <= tolerance);
        assert!(is_close, "{shown:?} instead of {expected:?} at {index}");
    }

    viewport.set_moving_quality(MovingQuality { format: PixelFormat::Rgba, scale: 0.5 });
    script.lock().changes.push_back(Change::Moving);
    viewport.changed();
    let small = page.next();
    assert_eq!((small.size, small.format, small.is_final), ([38, 22], PixelFormat::Rgba as u32, false));
    assert_eq!(page.next().size, [75, 43]);
}

#[test]
fn the_last_page_has_the_viewport() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let first = Direct::new(&viewport);
    first.ask([32, 32], 9, 0, vec![]);
    first.next();
    let second = Direct::new(&viewport);
    assert!(!first.connection.request(FrameRequest { size: [32, 32], pictures: 9, ..Default::default() }));
    first.connection.close();
    second.ask([32, 32], 9, 0, vec![]);
    assert_eq!(second.next().number, 1);
    assert_eq!(first.pictures.recv_timeout(TIMEOUT).err(), Some(mpsc::RecvTimeoutError::Disconnected));

    // A page that is gone without a word
    drop(second.pictures);
    script.lock().changes.extend([Change::Moving; 3]);
    viewport.changed();
    let third = Direct::new(&viewport);
    third.ask([32, 32], 9, 0, vec![]);
    assert_eq!(third.next().number, 1);
}

#[test]
fn a_viewport_ends_when_it_is_closed_or_its_scene_panics() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, _script) = setup.open();
    let page = Direct::new(&viewport);
    page.ask([32, 32], 9, 0, vec![]);
    page.next();
    let id = viewport.id;
    drop(viewport);
    setup.viewports.close(id);
    assert!(setup.viewports.get(id).is_none());
    assert_eq!(page.pictures.try_recv().err(), Some(mpsc::TryRecvError::Disconnected), "its threads have ended");
    assert!(!page.connection.request(FrameRequest::default()));

    let (viewport, script) = setup.open();
    let page = Direct::new(&viewport);
    page.ask([32, 32], 9, 0, vec![]);
    page.next();
    script.lock().panics = true;
    viewport.changed();
    assert_eq!(page.pictures.recv_timeout(TIMEOUT).err(), Some(mpsc::RecvTimeoutError::Disconnected));
    assert!(!viewport.is_open());
}

type Socket = WebSocket<TcpStream>;

fn connect(port: u16, origin: Option<&str>) -> Result<Socket, String> {
    let mut request = format!("ws://127.0.0.1:{port}/").into_client_request().unwrap();
    if let Some(origin) = origin {
        request.headers_mut().insert("origin", origin.parse().unwrap());
    }
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    tungstenite::client(request, stream).map(|(socket, _)| socket).map_err(|error| error.to_string())
}

fn say(socket: &mut Socket, message: &impl serde::Serialize) {
    let _ = socket.send(Message::text(serde_json::to_string(message).unwrap()));
}

fn receive(socket: &mut Socket) -> Option<Picture> {
    match socket.read() {
        Ok(Message::Binary(bytes)) => Some(parse(&bytes)),
        _ => None,
    }
}

#[test]
fn pictures_go_over_the_socket() {
    let Some(setup) = Setup::new() else { return };
    let viewports = [setup.open(), setup.open()];
    let Ok(Answer::Json(address)) = setup.call("viewport/socket", json!(null)) else { panic!() };
    let address: serde_json::Value = serde_json::from_str(&address).unwrap();
    let port = address["port"].as_u64().unwrap() as u16;
    let hello = |viewport: u32, again| json!({ "token": address["token"], "viewport": viewport, "again": again });
    assert_eq!(setup.viewports.socket().unwrap().port, port, "there is only one");

    let mut sockets: Vec<_> = viewports
        .iter()
        .map(|(viewport, _)| {
            let mut socket = connect(port, Some(PAGE)).unwrap();
            say(&mut socket, &hello(viewport.id.0, false));
            socket
        })
        .collect();
    // Larger than what a socket keeps, and at the same time
    let request = |size, pictures| json!({ "size": size, "pictures": pictures, "input": 7, "events": [] });
    say(&mut sockets[0], &request([1000, 700], 1));
    say(&mut sockets[1], &request([300, 200], 1));
    for (socket, size) in sockets.iter_mut().zip([[1000, 700], [300, 200]]) {
        let picture = receive(socket).unwrap();
        assert_eq!((picture.number, picture.input, picture.size), (1, 7, size));
        assert_eq!(picture.pixels.len(), picture.stride * size[1] as usize);
        assert!(matches!(colors(&picture)[0], [0..=1, 0..=1, 254..=255]), "the top left");
    }

    // A page that is loaded again takes its viewport back
    let mut again = connect(port, Some(PAGE)).unwrap();
    say(&mut again, &hello(viewports[0].0.id.0, false));
    say(&mut again, &request([100, 100], 1));
    assert_eq!(receive(&mut again).unwrap().size, [100, 100]);
    assert!(receive(&mut sockets[0]).is_none());

    // The one that lost it doesn't, until it is free
    let mut before = connect(port, Some(PAGE)).unwrap();
    say(&mut before, &hello(viewports[0].0.id.0, true));
    assert!(receive(&mut before).is_none());
    drop(again);
    let begun = Instant::now();
    let picture = std::iter::from_fn(|| {
        assert!(begun.elapsed() < TIMEOUT);
        let mut before = connect(port, Some(PAGE)).unwrap();
        say(&mut before, &hello(viewports[0].0.id.0, true));
        say(&mut before, &request([90, 90], 1));
        Some(receive(&mut before))
    });
    assert_eq!(picture.flatten().next().unwrap().size, [90, 90]);

    let (other, _) = &viewports[1];
    setup.viewports.close(other.id);
    drop(viewports);
    assert!(receive(&mut sockets[1]).is_none());
}

#[test]
fn strangers_get_nothing() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, _script) = setup.open();
    let address = setup.viewports.socket().unwrap();
    for origin in [None, Some("https://example.com"), Some("null")] {
        let refusal = connect(address.port, origin).unwrap_err();
        assert!(refusal.contains("403"), "{origin:?}: {refusal}");
    }
    assert!(address.token.len() >= 32);
    for (token, viewport) in [("", viewport.id), ("0", viewport.id), (address.token.as_str(), ViewportId(99))] {
        let mut socket = connect(address.port, Some(PAGE)).unwrap();
        say(&mut socket, &json!({ "token": token, "viewport": viewport, "again": false }));
        say(&mut socket, &json!({ "size": [10, 10], "pictures": 1, "input": 0, "events": [] }));
        assert!(receive(&mut socket).is_none(), "{token}");
    }
    // A message that makes no sense ends the connection, not the viewport
    let mut socket = connect(address.port, Some(PAGE)).unwrap();
    say(&mut socket, &json!({ "token": address.token, "viewport": viewport.id, "again": false }));
    say(&mut socket, &json!({ "size": "large" }));
    assert!(receive(&mut socket).is_none());
    assert!(viewport.is_open());
}

#[test]
fn a_page_without_the_socket_asks_for_each_picture() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let ask = |first: bool, again: bool, pictures: u32| {
        let request = json!({ "size": [60, 40], "pictures": pictures, "input": 1, "events": [] });
        let args = json!({ "viewport": viewport.id, "first": first, "again": again, "request": request });
        setup.call("viewport/picture", args).map(|answer| answer.into_bytes().unwrap())
    };
    let picture = |first: bool, pictures: u32| ask(first, false, pictures);
    let wait = |pictures: u32| {
        let begun = Instant::now();
        loop {
            let bytes = picture(false, pictures).unwrap();
            if !bytes.is_empty() {
                return parse(&bytes);
            }
            assert!(begun.elapsed() < TIMEOUT);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    assert!(picture(false, 1).is_err(), "it has to begin");
    picture(true, 0).unwrap();
    assert_eq!(wait(1).number, 1);
    assert!(picture(false, 1).unwrap().is_empty());
    script.lock().changes.push_back(Change::Still);
    viewport.changed();
    assert_eq!(wait(2).number, 2);

    // Loaded again
    picture(true, 0).unwrap();
    assert_eq!(wait(1).number, 1);
    // The page that had it before doesn't get it back
    assert!(ask(true, true, 0).is_err());
    script.lock().changes.push_back(Change::Still);
    viewport.changed();
    assert_eq!(wait(2).number, 2);
    setup.viewports.close(viewport.id);
    assert!(picture(true, 0).is_err() && picture(false, 9).is_err());
}
