//! Plays one sound at a time: `SoundPlayer.cs`.
//!
//! Each start has a number, its session, and a thread that decodes, opens the audio device and waits for the end. The
//! device asks for samples when it needs them, so volume, loop and a seek are heard at once. Nobody waits for a thread to
//! end: one whose session is over sees that and does nothing more. What was decoded stays until another sound is played.

use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use sb_contract::{AppError, ErrorCode, Result};
use serde::Serialize;
use ts_rs::TS;

use super::decode::{Decoder, Source, WavHeader};
use super::output::{AudioFormat, AudioOutput, AudioStream};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub enum PlayerState {
    #[default]
    Stopped,
    /// Until there is enough to begin with.
    Loading,
    Playing,
    Paused,
    Failed,
}

/// What a player does right now. Between two events the page counts the position on by itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlayerInfo {
    pub state: PlayerState,
    /// The last sound it had, by its id, which it may have lost.
    pub sound: Option<u32>,
    pub name: Option<String>,
    /// What is heard now, in seconds.
    pub position: f64,
    /// 0 when it isn't known.
    pub duration: f64,
    /// How far it can seek yet.
    pub decoded: f64,
    pub is_looping: bool,
    /// From 0 to 1.
    pub volume: f32,
    pub error: Option<AppError>,
}

pub struct Player(Arc<Inner>);

struct Inner {
    decoder: Arc<dyn Decoder>,
    output: Arc<dyn AudioOutput>,
    playing: Mutex<Playing>,
    changed: Condvar,
    /// Told when the state changed by itself.
    on_change: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Playing {
    session: u64,
    state: PlayerState,
    error: Option<AppError>,
    source: Option<(u32, Source)>,
    pcm: Pcm,
    /// As the decoder said it before it was done.
    expected: f64,
    /// The next frame for the device.
    cursor: usize,
    /// Where it last began, or was moved to. What the device still has from before isn't shown as a position.
    origin: usize,
    heard: Option<Heard>,
    /// The device has got the last frame.
    is_over: bool,
    /// The device is gone, such as headphones that were unplugged.
    is_lost: bool,
    is_looping: bool,
    volume: f32,
}

/// When the last frames that the device got are heard.
#[derive(Clone, Copy)]
struct Heard {
    first: usize,
    count: usize,
    at: Instant,
}

/// Decoded samples. The pieces have the same size, so that adding to them moves nothing.
#[derive(Default)]
struct Pcm {
    format: AudioFormat,
    pieces: Vec<Vec<i16>>,
    samples: usize,
    is_complete: bool,
}

const PIECE: usize = 1 << 16;

impl Pcm {
    fn frames(&self) -> usize {
        self.samples / self.format.channels.max(1)
    }

    fn seconds(&self, frames: f64) -> f64 {
        if self.format.rate == 0 {
            0.0
        } else {
            frames / f64::from(self.format.rate)
        }
    }

    fn push(&mut self, mut samples: &[i16]) {
        self.samples += samples.len();
        while !samples.is_empty() {
            if self.pieces.last().is_none_or(|piece| piece.len() == PIECE) {
                self.pieces.push(Vec::with_capacity(PIECE));
            }
            let Some(piece) = self.pieces.last_mut() else { return };
            let (now, later) = samples.split_at(samples.len().min(PIECE - piece.len()));
            piece.extend_from_slice(now);
            samples = later;
        }
    }

    /// Fills `out` from a sample on, as far as there are any.
    fn copy(&self, mut from: usize, out: &mut [f32], volume: f32) {
        let mut out = out.iter_mut();
        while let Some(piece) = self.pieces.get(from / PIECE).map(|piece| &piece[from % PIECE..]) {
            let before = out.len();
            // The samples come first: `zip` would take one from `out` before it sees that there is no sample for it
            for (sample, out) in piece.iter().zip(out.by_ref()) {
                *out = f32::from(*sample) / 32768.0 * volume;
            }
            from += before - out.len();
            if out.len() == 0 || piece.is_empty() {
                return;
            }
        }
    }
}

/// So much has to be decoded before it begins, in seconds.
const BEGIN: f64 = 0.25;

/// So often a device may get lost while one sound plays.
const MAX_LOST: usize = 3;

impl Player {
    /// `on_change` is called from other threads, when a sound begins, ends or fails.
    pub fn new(
        decoder: Arc<dyn Decoder>,
        output: Arc<dyn AudioOutput>,
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let playing = Mutex::new(Playing { volume: 1.0, ..Playing::default() });
        Self(Arc::new(Inner { decoder, output, playing, changed: Condvar::new(), on_change: Box::new(on_change) }))
    }

    pub fn decoder(&self) -> &Arc<dyn Decoder> {
        &self.0.decoder
    }

    /// An independent voice for overlapping events on a preview timeline.
    /// It uses the project's audio output without taking over the editor.
    pub fn voice(&self) -> Self {
        Self::new(self.0.decoder.clone(), self.0.output.clone(), || {})
    }

    /// Plays a sound from its start, in place of any other. Doesn't wait for anything.
    pub fn play(&self, sound: u32, source: Source) {
        let mut playing = self.0.playing.lock();
        let is_same = playing.source.as_ref().is_some_and(|(_, old)| is_same(old, &source));
        let is_decoded = is_same && playing.pcm.is_complete && playing.state != PlayerState::Failed;
        playing.source = Some((sound, source));
        if !is_decoded {
            playing.pcm = Pcm::default();
            playing.expected = 0.0;
        }
        self.start(&mut playing, 0);
    }

    fn start(&self, playing: &mut Playing, frame: usize) {
        playing.session += 1;
        playing.state = if playing.pcm.is_complete { PlayerState::Playing } else { PlayerState::Loading };
        playing.error = None;
        playing.is_lost = false;
        playing.move_to(frame);
        let (inner, session) = (self.0.clone(), playing.session);
        self.0.changed.notify_all();
        std::thread::spawn(move || inner.run(session));
    }

    /// What was decoded stays, so that it can be played again.
    pub fn stop(&self) {
        let mut playing = self.0.playing.lock();
        playing.session += 1;
        if playing.state != PlayerState::Failed {
            playing.state = PlayerState::Stopped;
        }
        self.0.changed.notify_all();
    }

    /// Pauses, goes on, or plays the last sound again.
    pub fn toggle(&self) {
        let mut playing = self.0.playing.lock();
        match playing.state {
            PlayerState::Playing => playing.state = PlayerState::Paused,
            PlayerState::Paused => playing.state = PlayerState::Playing,
            PlayerState::Loading => {}
            PlayerState::Stopped | PlayerState::Failed => {
                let source = playing.source.clone();
                drop(playing);
                if let Some((sound, source)) = source {
                    self.play(sound, source);
                }
            }
        }
    }

    /// Goes to a place, as far as it is decoded. A sound that is over goes on from there.
    pub fn seek(&self, seconds: f64) {
        let mut playing = self.0.playing.lock();
        let last = playing.pcm.frames().saturating_sub(1);
        // NaN is 0
        let frame = ((seconds * f64::from(playing.pcm.format.rate)) as usize).min(last);
        match playing.state {
            PlayerState::Stopped if playing.pcm.is_complete && playing.pcm.samples > 0 => {
                self.start(&mut playing, frame)
            }
            PlayerState::Stopped | PlayerState::Failed => {}
            _ => playing.move_to(frame),
        }
    }

    pub fn set_looping(&self, is_looping: bool) {
        self.0.playing.lock().is_looping = is_looping;
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.0.playing.lock().volume = if volume.is_nan() { 0.0 } else { volume.clamp(0.0, 1.0) };
    }

    pub fn info(&self) -> PlayerInfo {
        let playing = self.0.playing.lock();
        let pcm = &playing.pcm;
        let decoded = pcm.seconds(pcm.frames() as f64);
        PlayerInfo {
            state: playing.state,
            sound: playing.source.as_ref().map(|(sound, _)| *sound),
            name: playing.source.as_ref().map(|(_, source)| source.name.clone()),
            position: pcm.seconds(playing.position(Instant::now())),
            duration: if pcm.is_complete { decoded } else { playing.expected },
            decoded,
            is_looping: playing.is_looping,
            volume: playing.volume,
            error: playing.error.clone(),
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self.0.playing.lock().state, PlayerState::Loading | PlayerState::Playing | PlayerState::Paused)
    }

    /// An idle voice can replay its last source from memory. Include
    /// the subsong when several sounds share one file.
    pub fn idle_for(&self, source: &Source) -> bool {
        let playing = self.0.playing.lock();
        !matches!(playing.state, PlayerState::Loading | PlayerState::Playing | PlayerState::Paused)
            && playing.source.as_ref().is_some_and(|(_, previous)| is_same(previous, source))
    }

    /// Whether it plays, or will play or go on with, a sound that this is true for.
    pub fn has(&self, is_it: impl FnOnce(&Source) -> bool) -> bool {
        self.is_active() && self.0.playing.lock().source.as_ref().is_some_and(|(_, source)| is_it(source))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

fn is_same(a: &Source, b: &Source) -> bool {
    a.key == b.key && a.number == b.number
}

impl Playing {
    fn move_to(&mut self, frame: usize) {
        self.cursor = frame;
        self.origin = frame;
        self.heard = None;
        self.is_over = false;
    }

    /// The frame that is heard at a time.
    fn position(&self, now: Instant) -> f64 {
        let Some(heard) = self.heard else { return self.cursor as f64 };
        let seconds = match now.checked_duration_since(heard.at) {
            Some(since) => since.as_secs_f64(),
            None => -heard.at.saturating_duration_since(now).as_secs_f64(),
        };
        let frames = (seconds * f64::from(self.pcm.format.rate)).min(heard.count as f64);
        (heard.first as f64 + frames).max(self.origin as f64)
    }

    /// Gives the device its next frames, which will be heard after `delay`. They were silent before.
    fn fill(&mut self, mut out: &mut [f32], delay: Duration) {
        if self.state != PlayerState::Playing {
            return;
        }
        let channels = self.pcm.format.channels;
        let volume = if self.volume >= 0.999 { 1.0 } else { self.volume };
        let (mut at, frames) = (Instant::now() + delay, self.pcm.frames());
        while !out.is_empty() {
            if self.cursor >= frames {
                if !self.pcm.is_complete {
                    return;
                }
                if !self.is_looping || frames == 0 {
                    self.is_over = true;
                    return;
                }
                self.move_to(0);
            }
            let count = (frames - self.cursor).min(out.len() / channels);
            if count == 0 {
                return;
            }
            let (now, later) = out.split_at_mut(count * channels);
            self.pcm.copy(self.cursor * channels, now, volume);
            self.heard = Some(Heard { first: self.cursor, count, at });
            self.cursor += count;
            at += Duration::from_secs_f64(self.pcm.seconds(count as f64));
            out = later;
        }
    }
}

impl Inner {
    fn run(self: Arc<Self>, session: u64) {
        let result = self.play(session);
        let mut playing = self.playing.lock();
        if playing.session != session {
            return;
        }
        match result {
            Ok(()) => playing.state = PlayerState::Stopped,
            Err(error) => {
                tracing::warn!("{error}");
                playing.state = PlayerState::Failed;
                playing.error = Some(error);
            }
        }
        drop(playing);
        (self.on_change)();
    }

    /// Returns when the sound is over or the session is.
    fn play(self: &Arc<Self>, session: u64) -> Result<()> {
        // Made before the lock is taken, so that the device is closed after it is released: closing waits for a `fill` that
        // is running, and that waits for the lock
        let mut output = Output { inner: self, session, stream: None, lost: 0 };
        let mut playing = self.playing.lock();
        if playing.session != session {
            return Ok(());
        }
        let source = playing.source.as_ref().filter(|_| !playing.pcm.is_complete).map(|(_, source)| source.clone());
        if let Some(source) = source {
            drop(playing);
            self.decode(&source, &mut output)?;
            playing = self.playing.lock();
        }

        while playing.session == session {
            if output.stream.is_none() || playing.is_lost {
                drop(playing);
                output.open()?;
                playing = self.playing.lock();
                continue;
            }
            if !playing.is_over {
                self.changed.wait(&mut playing);
                continue;
            }
            // The device has it all, but it isn't heard yet
            let end =
                playing.heard.map(|heard| heard.at + Duration::from_secs_f64(playing.pcm.seconds(heard.count as f64)));
            match end.filter(|end| *end > Instant::now()) {
                Some(end) => _ = self.changed.wait_until(&mut playing, end),
                None => return Ok(()),
            }
        }
        Ok(())
    }

    fn decode(self: &Arc<Self>, source: &Source, output: &mut Output) -> Result<()> {
        let failed =
            |reason: &str| AppError::new(ErrorCode::Io, format!("vgmstream couldn't decode {}: {reason}", source.name));
        let mut input = self.decoder.decode(source)?;
        let header = WavHeader::read(&mut input).map_err(|error| failed(&error.to_string()))?;
        let Some(header) = header else {
            // The decoder says why only at its end
            let error = std::io::copy(&mut input, &mut std::io::sink()).err().map(|error| error.to_string());
            return Err(failed(error.as_deref().unwrap_or("there is no sound in it")));
        };
        if header.bits != 16 {
            return Err(failed(&format!("it has {} bits for a sample", header.bits)));
        }
        let format = AudioFormat { rate: header.sample_rate, channels: header.channels.into() };
        let frame_size = format.channels * 2;
        {
            let mut playing = self.playing.lock();
            if playing.session != output.session {
                return Ok(());
            }
            playing.pcm = Pcm { format, ..Pcm::default() };
            playing.expected = playing.pcm.seconds(f64::from(header.data_size) / frame_size as f64);
        }
        output.open()?;

        // Whole frames, so that a part of one at the end is left out
        let mut data = vec![0; (32 * 1024 / frame_size).max(1) * frame_size];
        let mut samples = Vec::with_capacity(data.len() / 2);
        loop {
            let (size, error) = read_full(&mut input, &mut data);
            let is_complete = size < data.len();
            samples.clear();
            samples.extend(data[..size - size % frame_size].as_chunks().0.iter().copied().map(i16::from_le_bytes));

            let mut playing = self.playing.lock();
            if playing.session != output.session {
                return Ok(());
            }
            playing.pcm.push(&samples);
            if let Some(error) = error {
                if playing.pcm.samples == 0 {
                    return Err(failed(&error.to_string()));
                }
                tracing::warn!("{} is only decoded in part: {error}", source.name);
            }
            playing.pcm.is_complete = is_complete;
            let has_enough = is_complete || playing.pcm.seconds(playing.pcm.frames() as f64) >= BEGIN;
            let begins = playing.state == PlayerState::Loading && has_enough;
            if begins {
                playing.state = PlayerState::Playing;
            }
            let is_lost = playing.is_lost;
            drop(playing);
            if begins || is_complete {
                (self.on_change)();
            }
            if is_lost {
                output.open()?;
            }
            if is_complete {
                return Ok(());
            }
        }
    }
}

/// Reads until the buffer is full or there is no more, and gives the size and what went wrong.
fn read_full(input: &mut impl Read, buffer: &mut [u8]) -> (usize, Option<std::io::Error>) {
    let mut size = 0;
    while size < buffer.len() {
        match input.read(&mut buffer[size..]) {
            Ok(0) => break,
            Ok(count) => size += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return (size, Some(error)),
        }
    }
    (size, None)
}

/// The audio device of a session. It is opened, used and closed on the session's thread.
struct Output<'a> {
    inner: &'a Arc<Inner>,
    session: u64,
    stream: Option<Box<dyn AudioStream>>,
    lost: usize,
}

impl Output<'_> {
    /// Opens the device, or that which is the system's now if the last one got lost.
    fn open(&mut self) -> Result<()> {
        if self.stream.take().is_some() {
            self.lost += 1;
        }
        let format = {
            let mut playing = self.inner.playing.lock();
            if playing.session != self.session {
                return Ok(());
            }
            playing.is_lost = false;
            playing.pcm.format
        };
        let (filled, lost, session) = (Arc::downgrade(self.inner), Arc::downgrade(self.inner), self.session);
        let fill = move |out: &mut [f32], delay: Duration| {
            out.fill(0.0);
            let Some(inner) = filled.upgrade() else { return };
            let mut playing = inner.playing.lock();
            if playing.session == session {
                playing.fill(out, delay);
                if playing.is_over {
                    inner.changed.notify_all();
                }
            }
        };
        let may_retry = self.lost < MAX_LOST;
        let on_lost = move |error: AppError| {
            let Some(inner) = lost.upgrade() else { return };
            let mut playing = inner.playing.lock();
            if playing.session != session {
                return;
            }
            tracing::warn!("The audio device is gone: {error}");
            if may_retry {
                playing.is_lost = true;
            } else {
                playing.session += 1;
                playing.state = PlayerState::Failed;
                playing.error = Some(error);
            }
            drop(playing);
            inner.changed.notify_all();
            if !may_retry {
                (inner.on_change)();
            }
        };
        self.stream = Some(self.inner.output.open(format, Box::new(fill), Box::new(on_lost))?);
        Ok(())
    }
}
