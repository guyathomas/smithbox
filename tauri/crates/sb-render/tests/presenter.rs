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
    small: wgpu::Buffer,
}

#[derive(Default)]
struct Script {
    /// What `advance` answers, and then `None`
    changes: VecDeque<Change>,
    inputs: Vec<InputEvent>,
    /// The canvas that the last input was on
    canvas: [u32; 2],
    asked: usize,
    draws: usize,
    draw_time: Duration,
    panics: bool,
    /// Pictures with a command that the card refuses
    wrong: usize,
    /// Its own viewport, which it can close, or be the last to have
    own: Option<(Arc<Viewports>, Arc<Viewport>)>,
    closes: bool,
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
    fn input(&mut self, size: [u32; 2], events: &[InputEvent]) {
        let mut script = self.script.lock();
        script.canvas = size;
        script.inputs.extend_from_slice(events);
    }

    fn advance(&mut self) -> Change {
        let mut script = self.script.lock();
        script.asked += 1;
        assert!(!script.panics, "on purpose");
        if script.closes {
            let (viewports, viewport) = script.own.take().unwrap();
            let id = viewport.id;
            drop(viewport);
            viewports.close(id);
        }
        script.changes.pop_front().unwrap_or(Change::None)
    }

    fn draw(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: [u32; 2]) -> Camera {
        let mut script = self.script.lock();
        script.draws += 1;
        std::thread::sleep(script.draw_time);
        if script.wrong > 0 {
            script.wrong -= 1;
            encoder.copy_buffer_to_buffer(&self.small, 0, &self.small, 0, 64);
        }
        drop(script);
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
        let usage = wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST;
        let small = wgpu::BufferDescriptor { label: None, size: 16, usage, mapped_at_creation: false };
        let small = self.gpu.device.create_buffer(&small);
        let scene = TestScene { script: script.clone(), pipeline: self.pipelines.render(&desc).unwrap(), small };
        (self.viewports.open(&self.gpu, &self.pipelines, || Box::new(scene)).unwrap(), script)
    }

    /// What holds the card. A viewport does so until both of its threads have ended.
    fn users(&self) -> usize {
        Arc::strong_count(&self.gpu)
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
    /// To draw, and to wait for the card
    times: [Duration; 2],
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
        times: [number(8), number(9)].map(|time| Duration::from_micros(time.into())),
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
fn a_canvas_that_was_hidden_gets_its_picture_again() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let page = Direct::new(&viewport);
    page.ask([50, 40], 9, 0, vec![]);
    page.next();
    // The page may have painted the picture at the size in between
    for between in [[0, 0], [60, 40]] {
        let draws = script.lock().draws;
        page.ask(between, 0, 0, vec![]);
        page.ask([50, 40], 9, 0, vec![]);
        assert_eq!(page.next().size, [50, 40]);
        page.nothing();
        assert_eq!(script.lock().draws, draws + 1);
    }
    // No screen is as large as that
    page.ask([100_000, 1], 9, 0, vec![]);
    assert_eq!((page.next().size, script.lock().canvas), ([8192, 1], [8192, 1]));
}

#[test]
fn a_wrong_picture_is_left_out_and_the_next_ones_come() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let page = Direct::new(&viewport);
    // More than can be on their way
    script.lock().wrong = 5;
    page.ask([50, 40], 1, 0, vec![]);
    let picture = page.next();
    assert_eq!((picture.number, picture.is_final, script.lock().draws), (1, true, 6));
    assert!(viewport.is_open());
    assert!(!setup.gpu.take_errors().is_empty());
}

#[test]
fn a_viewport_ends_with_the_card() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let page = Direct::new(&viewport);
    page.ask([50, 40], 2, 0, vec![]);
    page.next();
    script.lock().changes.extend([Change::Moving; 100]);
    viewport.changed();
    page.next();
    // wgpu panics here when another thread still reads a picture, which a card that is really lost doesn't do
    std::thread::sleep(Duration::from_millis(100));
    setup.gpu.device.destroy();
    page.ask([50, 40], 1000, 0, vec![]);
    let begun = Instant::now();
    while viewport.is_open() {
        assert!(begun.elapsed() < TIMEOUT);
        viewport.changed();
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(viewport);
    setup.gpu.take_errors();
}

/// Waits until it is told to go on, as a page that is slow
struct Slow {
    go: Mutex<Receiver<()>>,
    has_failed: Sender<()>,
}

impl FramePresenter for Slow {
    fn present(&self, _: &[u8], _: &[u8]) -> io::Result<()> {
        let _ = self.go.lock().recv();
        let _ = self.has_failed.send(());
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn stop(&self) {}
}

#[test]
fn draws_while_pictures_are_on_their_way() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, script) = setup.open();
    let (go, wait) = mpsc::channel();
    let (has_failed, failed) = mpsc::channel();
    let page = viewport.connect(Arc::new(Slow { go: Mutex::new(wait), has_failed }));
    script.lock().changes.extend([Change::Moving; 9]);
    page.request(FrameRequest { size: [50, 40], pictures: 9, ..Default::default() });
    let begun = Instant::now();
    while script.lock().draws < 3 {
        assert!(begun.elapsed() < TIMEOUT);
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(REST);
    assert_eq!(script.lock().draws, 3);

    // Its page is gone then, so one that had the viewport may have it again
    assert!(viewport.reconnect(Arc::new(DirectPresenter(Mutex::new(mpsc::channel().0)))).is_none());
    drop(go);
    failed.recv_timeout(TIMEOUT).unwrap();
    let begun = Instant::now();
    while viewport.reconnect(Arc::new(DirectPresenter(Mutex::new(mpsc::channel().0)))).is_none() {
        assert!(begun.elapsed() < TIMEOUT);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// How long the threads of a viewport have to end when nobody waits for them
#[track_caller]
fn wait_for_users(setup: &Setup, users: usize) {
    let begun = Instant::now();
    while setup.users() > users {
        assert!(begun.elapsed() < TIMEOUT, "its threads never end");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_scene_can_close_its_viewport_or_be_the_last_to_have_it() {
    let Some(setup) = Setup::new() else { return };
    let (first, _) = setup.open();
    setup.viewports.close(first.id);
    drop(first);
    let users = setup.users();
    for closes in [true, false] {
        let (viewport, script) = setup.open();
        let page = Direct::new(&viewport);
        page.ask([32, 32], 9, 0, vec![]);
        page.next();
        let weak = Arc::downgrade(&viewport);
        if !closes {
            setup.viewports.close(viewport.id);
        }
        {
            let mut script = script.lock();
            script.own = Some((setup.viewports.clone(), viewport));
            script.closes = closes;
            script.panics = !closes;
        }
        // The scene has the only one, so that nothing here keeps it
        drop(script);
        weak.upgrade().unwrap().changed();
        wait_for_users(&setup, users);
        assert!(weak.upgrade().is_none());
    }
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
    let moved = begun.elapsed();
    let last = page.next();
    assert!(last.is_final && begun.elapsed() >= Duration::from_millis(150));
    assert_eq!((last.number, &last.pixels), (6, &still.pixels));
    // None waits for the time of rest, and the last one not for longer than that
    assert!(moved < Duration::from_millis(400) && begun.elapsed() - moved < Duration::from_secs(1), "{moved:?}");
    let asked = script.lock().asked;
    page.nothing();
    assert_eq!(script.lock().asked, asked, "nothing is done at rest");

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
    assert_eq!(script.lock().canvas, [75, 43]);

    // A page that has none yet gets a good one at once
    let page = Direct::new(&viewport);
    script.lock().draw_time = Duration::from_millis(100);
    page.ask([75, 43], 100, 0, vec![]);
    let first = page.next();
    assert!(first.is_final && first.size == [75, 43]);
    assert!(first.times[0] >= Duration::from_millis(100) && first.times[1] < first.times[0], "{:?}", first.times);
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

/// The next picture, or `None` when the connection has ended
#[track_caller]
fn receive(socket: &mut Socket) -> Option<Picture> {
    match socket.read() {
        Ok(Message::Binary(bytes)) => Some(parse(&bytes)),
        Err(tungstenite::Error::Io(error))
            if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
        {
            panic!("the connection hasn't ended")
        }
        _ => None,
    }
}

/// Only so many may connect, those that are gone count no more, and those that never say who they are have to go. One that
/// has said it may be quiet for as long as it likes.
#[test]
fn places_are_given_back() {
    let Some(setup) = Setup::new() else { return };
    let (viewport, _script) = setup.open();
    let address = setup.viewports.socket().unwrap();
    let hello = json!({ "token": address.token, "viewport": viewport.id, "again": false });
    let mut quiet = connect(address.port, Some(PAGE)).unwrap();
    say(&mut quiet, &hello);

    for _ in 0..70 {
        let mut socket = connect(address.port, Some(PAGE)).unwrap();
        say(&mut socket, &json!({ "token": "", "viewport": viewport.id, "again": false }));
        assert!(receive(&mut socket).is_none());
    }

    let begun = Instant::now();
    let mut silent = Vec::new();
    while let Ok(socket) = connect(address.port, Some(PAGE)) {
        silent.push(socket);
        assert!(silent.len() < 64);
    }
    assert!(silent.len() > 50, "{}", silent.len());
    // Saying something without a meaning gains no time
    while connect(address.port, Some(PAGE)).is_err() {
        assert!(begun.elapsed() < TIMEOUT);
        for socket in &mut silent {
            let _ = socket.send(Message::Ping(Default::default()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!((Duration::from_secs(4)..Duration::from_secs(10)).contains(&begun.elapsed()), "{:?}", begun.elapsed());

    say(&mut quiet, &json!({ "size": [40, 30], "pictures": 1, "input": 0, "events": [] }));
    assert_eq!(receive(&mut quiet).unwrap().size, [40, 30]);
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
    let ask = |page: u32, first: bool, again: bool, pictures: u32| {
        let request = json!({ "size": [60, 40], "pictures": pictures, "input": 1, "events": [] });
        let args = json!({ "viewport": viewport.id, "page": page, "first": first, "again": again, "request": request });
        setup.call("viewport/picture", args).map(|answer| answer.into_bytes().unwrap())
    };
    let picture = |first: bool, pictures: u32| ask(1, first, false, pictures);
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
    // An answer got lost, so the page doesn't know that it has the viewport
    ask(1, true, true, 0).unwrap();
    assert_eq!(wait(1).number, 1);
    // The page that had it before doesn't get it back, nor what is for this one
    assert!(ask(2, true, true, 0).is_err() && ask(2, false, false, 9).is_err());
    script.lock().changes.push_back(Change::Still);
    viewport.changed();
    assert_eq!(wait(2).number, 2);
    setup.viewports.close(viewport.id);
    assert!(picture(true, 0).is_err() && picture(false, 9).is_err());
}
