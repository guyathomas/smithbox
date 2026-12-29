//! One viewport: a thread that draws when the page can take a picture and something has changed, and one that waits for
//! the graphics card and sends. So the next picture can be drawn while the last one is on its way.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex, MutexGuard};
use sb_core::app_host::crash::guarded;

use super::pictures::{Converter, Copier, Layout, Readback, Target};
use super::protocol::{Camera, FrameRequest, Header, InputEvent, PixelFormat};
use super::ViewportId;
use crate::capture::{self, CaptureRequest, Captured, Job, PendingCapture, Readiness};
use crate::gpu_core::{stop_waits_on_close, Gpu};
use crate::scene_pipeline::SnapDepthRequest;

/// After this long without movement comes the final picture
const REST: Duration = Duration::from_millis(150);
/// Pictures that can be on their way at the same time
const READBACKS: usize = 3;
/// Larger than any screen; the page could ask for anything
const MAX_SIZE: u32 = 8192;

/// How the next picture would differ from the last one that was drawn
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing would, so none is drawn
    None,
    /// Once, as by a selection
    Still,
    /// The camera or something else is moving, so speed comes first. It is asked again right after.
    Moving,
}

/// What a viewport shows, with its camera and tools. Everything is called on the viewport's thread.
pub trait Scene: Send {
    /// Takes what the user did on a canvas of `size`, in pixels of the screen. A picture can be smaller than the canvas.
    fn input(&mut self, size: [u32; 2], events: &[InputEvent]);

    /// Moves on what moves by itself, such as the camera while a key is held. Asked before each picture.
    fn advance(&mut self) -> Change;

    /// Drain pending scene changes before rendering a picture or sampling
    /// the existing geometry for placement tools (`None`).
    fn capture_ready(&mut self, _picture: Option<&CaptureRequest>) -> Readiness {
        Readiness::Ready
    }

    /// Project the scene's surfaces along a given direction for placement tools.
    fn snap_depth(&mut self, _request: &SnapDepthRequest) -> sb_contract::Result<Vec<Option<f32>>> {
        Err(sb_contract::AppError::refused("This view has no depth geometry"))
    }

    /// Draw to a separate target. Editor scenes can hide helpers or substitute a camera here.
    fn capture(&mut self, gpu: &Gpu, request: &CaptureRequest) -> sb_contract::Result<Captured> {
        if request.material {
            return Err(sb_contract::AppError::invalid("This scene has no material targets"));
        }
        let output = capture::output(gpu, request.size)?;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("capture") });
        self.draw(&mut encoder, &output, request.size);
        if gpu.submit("rendering a snapshot", encoder.finish()).is_none() {
            return Err(sb_contract::AppError::internal("The snapshot did not render"));
        }
        capture::read(gpu, &output, None)
    }

    /// Records the drawing of a picture in [`TARGET_FORMAT`](super::TARGET_FORMAT). The encoder is always submitted.
    fn draw(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: [u32; 2]) -> Camera;
}

/// How pictures reach the page
pub trait FramePresenter: Send + Sync {
    /// Sends one picture, and waits until it is on its way. An error means that the page is gone. Only one thread calls it.
    fn present(&self, header: &[u8], pixels: &[u8]) -> io::Result<()>;

    /// Tells the page that it gets no more, and makes a `present` that waits give up.
    fn stop(&self);
}

/// How pictures are made while something moves. At rest they are RGBA in full size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovingQuality {
    pub format: PixelFormat,
    /// Of the width and height, up to 1
    pub scale: f32,
}

impl Default for MovingQuality {
    fn default() -> Self {
        Self { format: PixelFormat::Planes, scale: 1.0 }
    }
}

/// A viewport that is open. It ends when this is dropped, which waits for its threads.
pub struct Viewport {
    pub id: ViewportId,
    shared: Arc<Mailbox>,
    threads: Vec<JoinHandle<()>>,
}

#[derive(Default)]
struct Mailbox {
    state: Mutex<State>,
    wake: Condvar,
    /// Signal GPU workers before taking the mailbox lock to finish closing.
    closing: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    page: Option<Page>,
    connections: u64,
    request: FrameRequest,
    /// How often the canvas got another size. Each time it needs a new picture, also at a size it had before
    resized: u64,
    /// Something changed that the scene must be asked about
    changed: bool,
    quality: MovingQuality,
    closed: bool,
    // A snapshot is independent of the page and its frame credits.
    captures: VecDeque<Box<Job>>,
    active_capture: std::sync::Weak<()>,
}

#[derive(Clone)]
struct Page {
    number: u64,
    presenter: Arc<dyn FramePresenter>,
    /// Pictures that were drawn for it
    drawn: u32,
}

/// A page's connection to a viewport. The last one gets the pictures.
#[derive(Clone)]
pub struct Connection {
    number: u64,
    shared: Arc<Mailbox>,
}

enum Work {
    Live(Turn),
    Capture(Box<Job>),
}

/// What to draw next
struct Turn {
    page: Page,
    size: [u32; 2],
    resized: u64,
    input: u32,
    events: Vec<InputEvent>,
    quality: MovingQuality,
}

/// A picture that the graphics card is working on
struct Pending {
    page: Page,
    submission: wgpu::SubmissionIndex,
    readback: Readback,
    layout: Layout,
    header: Header,
    submitted: Instant,
}

impl Viewport {
    /// Enqueues a picture even when no page is currently connected.
    pub fn capture(&self, request: CaptureRequest) -> sb_contract::Result<PendingCapture> {
        request.validate()?;
        self.enqueue(Job::new(request))
    }

    pub fn snap_depth(&self, request: SnapDepthRequest) -> sb_contract::Result<PendingCapture<Vec<Option<f32>>>> {
        request.validate()?;
        self.enqueue(Job::snap(request))
    }

    fn enqueue<T>(&self, (job, pending): (Job, PendingCapture<T>)) -> sb_contract::Result<PendingCapture<T>> {
        let mut state = self.shared.state.lock();
        if state.closed {
            return Err(sb_contract::AppError::not_found("The viewport is closed"));
        }
        state.captures.retain(|job| job.requested.strong_count() != 0);
        if state.captures.len() + usize::from(state.active_capture.strong_count() != 0) >= 4 {
            return Err(sb_contract::AppError::conflict("The snapshot queue for this viewport is full"));
        }
        state.captures.push_back(Box::new(job));
        self.shared.wake.notify_all();
        Ok(pending)
    }

    pub(super) fn open(
        id: ViewportId,
        gpu: Arc<Gpu>,
        converter: Arc<Converter>,
        scene: impl FnOnce() -> Box<dyn Scene> + Send + 'static,
    ) -> io::Result<Self> {
        let shared = Arc::new(Mailbox::default());
        let (pending, sending) = mpsc::channel();
        let (give_back, free) = mpsc::channel();
        for _ in 0..READBACKS {
            let _ = give_back.send(Readback::default());
        }
        let mailbox = shared.clone();
        let copier = Copier::new(gpu.clone(), converter);
        let draw = move |gpu: Arc<Gpu>| {
            let (shared, scene) = (mailbox.clone(), scene());
            Drawing { shared, gpu, copier, scene, pending, free, unused: None, targets: Vec::new() }.run();
        };
        let name = |what| thread::Builder::new().name(format!("viewport {} {what}", id.0));
        let (drawing_gpu, mailbox) = (gpu.clone(), shared.clone());
        let drawing = name("draw").spawn(move || {
            stop_waits_on_close(&mailbox.closing);
            guarded(|| draw(drawing_gpu));
            // After a panic the page is told by the end of its connection
            mailbox.close();
        })?;
        let mut viewport = Self { id, shared, threads: vec![drawing] };
        let mailbox = viewport.shared.clone();
        let sending = name("send").spawn(move || {
            stop_waits_on_close(&mailbox.closing);
            guarded(|| send(&gpu, &mailbox, &sending, &give_back));
            mailbox.close();
        })?;
        viewport.threads.push(sending);
        Ok(viewport)
    }

    /// Lets a page have the pictures, instead of the one that had them. It gets the first at once.
    pub fn connect(&self, presenter: Arc<dyn FramePresenter>) -> Connection {
        self.join(self.shared.state.lock(), presenter)
    }

    /// For a page that lost its connection. Not when another one has the pictures now, or the two would take them from
    /// each other without end.
    pub fn reconnect(&self, presenter: Arc<dyn FramePresenter>) -> Option<Connection> {
        let state = self.shared.state.lock();
        state.page.is_none().then(|| self.join(state, presenter))
    }

    fn join(&self, mut state: MutexGuard<State>, presenter: Arc<dyn FramePresenter>) -> Connection {
        state.connections += 1;
        let number = state.connections;
        state.request = FrameRequest::default();
        if !state.closed {
            // The keys and buttons of the page before are let go
            state.request.events.push(InputEvent::Blur);
            if let Some(before) = state.page.replace(Page { number, presenter, drawn: 0 }) {
                before.presenter.stop();
            }
        } else {
            presenter.stop();
        }
        Connection { number, shared: self.shared.clone() }
    }

    /// Makes the scene look for changes. Call it when something else than input changes the picture.
    pub fn changed(&self) {
        self.shared.state.lock().changed = true;
        self.shared.wake.notify_all();
    }

    pub fn set_moving_quality(&self, quality: MovingQuality) {
        self.shared.state.lock().quality = quality;
    }

    /// Whether it still draws. A scene that panicked doesn't.
    pub fn is_open(&self) -> bool {
        !self.shared.state.lock().closed
    }
}

impl Drop for Viewport {
    fn drop(&mut self) {
        self.shared.close();
        // The scene can be what had the last reference to self. The other thread then ends after this one, so waiting for it
        // would never end.
        if self.threads.iter().any(|thread| thread.thread().id() == thread::current().id()) {
            return;
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Connection {
    /// Takes the input of the page, and what it can receive. False when the page has no part in the viewport any more.
    pub fn request(&self, request: FrameRequest) -> bool {
        let mut state = self.shared.state.lock();
        if state.page.as_ref().is_none_or(|page| page.number != self.number) {
            return false;
        }
        let mut events = std::mem::take(&mut state.request.events);
        join(&mut events, request.events);
        let size = request.size.map(|length| length.min(MAX_SIZE));
        state.resized += u64::from(state.request.size != size);
        state.request = FrameRequest { size, events, ..request };
        drop(state);
        self.shared.wake.notify_all();
        true
    }

    pub fn close(&self) {
        self.shared.disconnect(self.number);
    }
}

/// Adds events to those that wait. Moves in a row become one, so that they can't pile up while nothing is drawn.
fn join(events: &mut Vec<InputEvent>, more: Vec<InputEvent>) {
    for event in more {
        if let (Some(InputEvent::Move { at, by, modifiers }), InputEvent::Move { at: to, by: more, modifiers: now }) =
            (events.last_mut(), &event)
        {
            if modifiers == now {
                *at = *to;
                *by = [by[0] + more[0], by[1] + more[1]];
                continue;
            }
        }
        events.push(event);
    }
}

impl Mailbox {
    fn close(&self) {
        self.closing.store(true, Relaxed);
        let mut state = self.state.lock();
        state.closed = true;
        state.captures.clear();
        if let Some(page) = state.page.take() {
            page.presenter.stop();
        }
        drop(state);
        self.wake.notify_all();
    }

    fn disconnect(&self, number: u64) {
        if let Some(page) = self.state.lock().page.take_if(|page| page.number == number) {
            page.presenter.stop();
        }
    }
}

struct Drawing {
    shared: Arc<Mailbox>,
    gpu: Arc<Gpu>,
    copier: Copier,
    scene: Box<dyn Scene>,
    pending: Sender<Pending>,
    free: Receiver<Readback>,
    /// Taken from `free`, but its picture was left out
    unused: Option<Readback>,
    /// Of the last two sizes: at rest and while moving
    targets: Vec<Target>,
}

enum Drawn {
    Sent,
    /// The scene did something that the card refuses, or there was no memory. That was reported
    LeftOut,
    /// It is time to end
    Ended,
}

impl Drawing {
    fn run(mut self) {
        let mut last: Option<Shown> = None;
        while let Some(work) = self.next_turn(last.as_ref()) {
            let turn = match work {
                Work::Live(turn) => turn,
                Work::Capture(job) => {
                    let next = job.step(self.scene.as_mut(), &self.gpu);
                    let mut state = self.shared.state.lock();
                    state.active_capture = Default::default();
                    if let Some(job) = next.filter(|job| !state.closed && job.requested.strong_count() != 0) {
                        state.captures.push_front(Box::new(job));
                    }
                    continue;
                }
            };
            self.scene.input(turn.size, &turn.events);
            let change = self.scene.advance();
            let now = Instant::now();
            let is_new = last.as_ref().is_none_or(|last| last.page != turn.page.number || last.resized != turn.resized);
            let moved = last.as_ref().and_then(|last| last.moved);
            let rests = moved.is_none_or(|moved| now - moved >= REST);
            let is_final = change != Change::Moving && (is_new || rests);
            let was_final = last.as_ref().is_some_and(|last| last.is_final);
            let draws = is_new || change != Change::None || (is_final && !was_final);
            let mut shown = Shown {
                page: turn.page.number,
                resized: turn.resized,
                is_final: if draws { is_final } else { was_final },
                moved: if change == Change::Moving { Some(now) } else { moved },
                is_moving: change == Change::Moving,
            };
            if draws {
                match self.draw(&turn, is_final) {
                    Drawn::Sent => {}
                    // Tried again after a while, as if something had moved
                    Drawn::LeftOut => {
                        shown = Shown { is_final: false, moved: Some(Instant::now()), is_moving: false, ..shown };
                    }
                    Drawn::Ended => return,
                }
            }
            last = Some(shown);
        }
    }

    /// Waits until the page can take a picture, and there may be one to draw
    fn next_turn(&self, last: Option<&Shown>) -> Option<Work> {
        let mut state = self.shared.state.lock();
        loop {
            if state.closed {
                return None;
            }
            let capture_at = state.captures.front().map(|job| job.due);
            if capture_at.is_some_and(|due| due <= Instant::now()) {
                let job = state.captures.pop_front()?;
                state.active_capture = job.requested.clone();
                return Some(Work::Capture(job));
            }
            let State { page, request, resized, changed, quality, .. } = &mut *state;
            let has_room = request.size.iter().all(|&length| length > 0);
            let page = page.as_mut().filter(|page| has_room && page.drawn < request.pictures);
            let mut deadline = None;
            if let Some(page) = page {
                let is_new = last.is_none_or(|last| last.page != page.number || last.resized != *resized);
                deadline = last.filter(|last| !last.is_final).and_then(|last| last.moved).map(|moved| moved + REST);
                let rests = deadline.is_some_and(|deadline| deadline <= Instant::now());
                let is_moving = last.is_some_and(|last| last.is_moving);
                if is_new || rests || is_moving || *changed || !request.events.is_empty() {
                    *changed = false;
                    return Some(Work::Live(Turn {
                        page: page.clone(),
                        size: request.size,
                        resized: *resized,
                        input: request.input,
                        events: std::mem::take(&mut request.events),
                        quality: *quality,
                    }));
                }
            }
            let deadline = deadline.into_iter().chain(capture_at).min();
            match deadline {
                Some(deadline) => _ = self.shared.wake.wait_until(&mut state, deadline),
                None => self.shared.wake.wait(&mut state),
            }
        }
    }

    fn draw(&mut self, turn: &Turn, is_final: bool) -> Drawn {
        let Some(mut readback) = self.unused.take().or_else(|| self.free.recv().ok()) else { return Drawn::Ended };
        let begun = Instant::now();
        let (format, scale) =
            if is_final { (PixelFormat::Rgba, 1.0) } else { (turn.quality.format, turn.quality.scale) };
        let size = turn.size.map(|length| ((length as f32 * scale).round() as u32).clamp(1, length));
        let mut encoder =
            self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        let target = target(&self.gpu, &mut self.targets, size);
        let camera = self.scene.draw(&mut encoder, &target.view, size);
        let layout = self.copier.copy(&mut encoder, target, format, &mut readback);
        // There is no submission when a command is wrong, or the card is lost
        let submission = self.gpu.submit("copying the viewport picture", encoder.finish());
        if submission.is_none() {
            // Which of the two it is, wgpu may only say when it is asked
            let _ = self.gpu.device.poll(wgpu::PollType::Poll);
        }
        if self.gpu.lost().is_some() {
            return Drawn::Ended;
        }
        if layout.is_none() {
            self.gpu.report("no memory to read a picture back".to_owned());
        }
        let (Some(submission), Some(layout)) = (submission, layout) else {
            self.unused = Some(readback);
            return Drawn::LeftOut;
        };
        readback.buffer().map_async(wgpu::MapMode::Read, ..layout.bytes, |_| {});

        let number = {
            let mut state = self.shared.state.lock();
            match state.page.as_mut().filter(|page| page.number == turn.page.number) {
                Some(page) => {
                    page.drawn += 1;
                    page.drawn
                }
                // It is gone, and sending will find out
                None => 0,
            }
        };
        let header = Header {
            number,
            input: turn.input,
            width: size[0],
            height: size[1],
            format,
            stride: layout.stride,
            is_final,
            draw_time: begun.elapsed().as_micros() as u32,
            wait_time: 0,
            camera,
        };
        let page = turn.page.clone();
        let pending = Pending { page, submission, readback, layout, header, submitted: Instant::now() };
        self.pending.send(pending).map_or(Drawn::Ended, |()| Drawn::Sent)
    }
}

/// What the page has, or will have when the last picture arrives
struct Shown {
    page: u64,
    resized: u64,
    is_final: bool,
    /// When something last moved
    moved: Option<Instant>,
    is_moving: bool,
}

fn target<'a>(gpu: &Gpu, targets: &'a mut Vec<Target>, size: [u32; 2]) -> &'a Target {
    let found = targets.iter().position(|target| target.size == size);
    let target = found.map_or_else(|| Target::new(gpu, size), |index| targets.remove(index));
    targets.truncate(1);
    targets.insert(0, target);
    &targets[0]
}

/// Waits for each picture and sends it, until the drawing ends or the card is lost
fn send(gpu: &Gpu, shared: &Mailbox, pending: &Receiver<Pending>, free: &Sender<Readback>) {
    while let Ok(mut picture) = pending.recv() {
        if !gpu.wait_for(picture.submission) {
            return;
        }
        let buffer = picture.readback.buffer();
        let Ok(pixels) = buffer.get_mapped_range(..picture.layout.bytes) else { return };
        picture.header.wait_time = picture.submitted.elapsed().as_micros() as u32;
        if picture.page.presenter.present(&picture.header.to_bytes(), &pixels).is_err() {
            shared.disconnect(picture.page.number);
        }
        drop(pixels);
        buffer.unmap();
        let _ = free.send(picture.readback);
    }
}

#[cfg(test)]
mod tests {
    use super::super::protocol::Modifiers;
    use super::super::Viewports;
    use super::*;

    #[test]
    fn checking_a_viewport_under_a_project_lock_never_takes_ownership() {
        let views = Viewports::default();
        let id = ViewportId(1);
        let viewport = Arc::new(Viewport { id, shared: Arc::default(), threads: Vec::new() });
        let weak = Arc::downgrade(&viewport);
        views.open.lock().insert(id, viewport);
        assert!(views.is_open(id));
        views
            .with_viewport(id, |viewport| {
                assert_eq!(weak.strong_count(), 1, "only the registry should own the viewport");
                assert!(views.open.try_lock().is_none(), "close must wait for the check to finish");
                viewport.shared.close();
            })
            .unwrap();
        assert!(!views.is_open(id), "a stopped worker can still be registered");
        views.close(id);
        assert!(weak.upgrade().is_none());
        assert!(!views.is_open(id));
    }

    #[test]
    fn moves_in_a_row_are_joined() {
        let modifiers = Modifiers::default();
        let step = |x: f32| InputEvent::Move { at: [x, 0.0], by: [1.0, 2.0], modifiers };
        let down = InputEvent::Down { button: 0, at: [2.0, 0.0], modifiers };
        let mut events = vec![step(1.0)];
        join(&mut events, vec![step(2.0), down.clone(), step(3.0), step(4.0)]);
        assert_eq!(
            events,
            [
                InputEvent::Move { at: [2.0, 0.0], by: [2.0, 4.0], modifiers },
                down,
                InputEvent::Move { at: [4.0, 0.0], by: [2.0, 4.0], modifiers }
            ]
        );
        let shift = Modifiers { shift: true, ..modifiers };
        join(&mut events, vec![InputEvent::Move { at: [5.0, 0.0], by: [1.0, 0.0], modifiers: shift }]);
        assert_eq!(events.len(), 4, "shift changes what a move does");
    }
}
