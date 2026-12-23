//! The audio device: `SoundOutput.cs`, with cpal in place of SDL.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_contract::{AppError, Result};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioFormat {
    pub rate: u32,
    pub channels: usize,
}

/// Fills a buffer with the next samples, one for each channel in turn, from -1 to 1. They will be heard after the time that it
/// gets.
pub type Fill = Box<dyn FnMut(&mut [f32], Duration) + Send>;

/// Called when the device is gone and nothing more will be asked for.
pub type OnLost = Box<dyn FnMut(AppError) + Send>;

/// Something that plays. Dropping it ends that.
pub trait AudioStream {}

/// Where sounds are heard. A service, so that tests can bring their own.
pub trait AudioOutput: Send + Sync {
    /// Opens the system's device and begins to call `fill`, on another thread.
    fn open(&self, format: AudioFormat, fill: Fill, on_lost: OnLost) -> Result<Box<dyn AudioStream>>;
}

/// That of the system, or [`Silence`] in a program that is built without it.
pub fn default_output() -> Arc<dyn AudioOutput> {
    #[cfg(feature = "audio")]
    return Arc::new(device::Device);
    #[cfg(not(feature = "audio"))]
    Arc::new(Silence)
}

/// Takes the samples as fast as a device would, and drops them.
pub struct Silence;

struct SilentStream(Arc<AtomicBool>);

impl AudioStream for SilentStream {}

impl Drop for SilentStream {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

impl AudioOutput for Silence {
    fn open(&self, format: AudioFormat, mut fill: Fill, _: OnLost) -> Result<Box<dyn AudioStream>> {
        const STEP: Duration = Duration::from_millis(10);
        let is_over = Arc::new(AtomicBool::new(false));
        let stream = SilentStream(is_over.clone());
        let mut buffer = vec![0.0; (format.rate as usize / 100).max(1) * format.channels];
        std::thread::spawn(move || {
            let mut next = Instant::now();
            while !is_over.load(Relaxed) {
                fill(&mut buffer, STEP);
                next += STEP;
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        });
        Ok(Box::new(stream))
    }
}

/// Changes the rate and the channels to those of the device.
#[cfg_attr(not(feature = "audio"), allow(dead_code))]
struct Converter {
    fill: Fill,
    from: AudioFormat,
    to: AudioFormat,
    /// How much of each channel (column) goes to each of the device's (row).
    gains: Vec<f32>,
    /// `None` when the rates are the same.
    filter: Option<Filter>,
    buffer: Vec<f32>,
    /// With the channels of the device. The next frame is made from those from the start on.
    frames: Vec<f32>,
}

/// A low pass whose values are known at some places between two frames: a sinc with a Blackman window.
struct Filter {
    taps: usize,
    /// `PHASES + 1` times `taps`.
    values: Vec<f32>,
    from: u32,
    to: u32,
    /// Between the two frames in the middle, in parts of the device's rate.
    phase: u32,
}

const PHASES: usize = 256;

#[cfg_attr(not(feature = "audio"), allow(dead_code))]
impl Converter {
    fn new(from: AudioFormat, to: AudioFormat, fill: Fill) -> Self {
        let filter = (from.rate != to.rate).then(|| Filter::new(from.rate, to.rate));
        let before = filter.as_ref().map_or(0, |filter| filter.taps / 2 - 1);
        let frames = vec![0.0; before * to.channels];
        Self { fill, from, to, gains: gains(from.channels, to.channels), filter, buffer: Vec::new(), frames }
    }

    fn write(&mut self, out: &mut [f32], delay: Duration) {
        let count = out.len() / self.to.channels;
        let needed = self.filter.as_ref().map_or(count, |filter| filter.needed(count));
        self.read(needed.saturating_sub(self.frames.len() / self.to.channels), delay);

        let channels = self.to.channels;
        let used = match &mut self.filter {
            None => {
                out[..count * channels].copy_from_slice(&self.frames[..count * channels]);
                count
            }
            Some(filter) => {
                let mut start = 0;
                for out in out.chunks_exact_mut(channels) {
                    filter.write(&self.frames[start * channels..], out);
                    start += filter.advance();
                }
                start
            }
        };
        self.frames.drain(..used * channels);
    }

    /// Gets more frames and mixes their channels.
    fn read(&mut self, count: usize, delay: Duration) {
        self.buffer.resize(count * self.from.channels, 0.0);
        let waiting = self.frames.len() / self.to.channels;
        (self.fill)(&mut self.buffer, delay + Duration::from_secs_f64(waiting as f64 / f64::from(self.from.rate)));
        for frame in self.buffer.chunks_exact(self.from.channels) {
            let mixed = self.gains.chunks_exact(self.from.channels);
            self.frames
                .extend(mixed.map(|gains| gains.iter().zip(frame).map(|(gain, sample)| gain * sample).sum::<f32>()));
        }
    }
}

impl Filter {
    fn new(from: u32, to: u32) -> Self {
        // Lower than the lower of the two rates allows, as the filter isn't infinitely steep
        let cutoff = (f64::from(to) / f64::from(from)).min(1.0) * 0.95;
        let half = ((16.0 / cutoff).ceil() as usize).min(512);
        let taps = half * 2;
        let mut values = Vec::with_capacity((PHASES + 1) * taps);
        for phase in 0..=PHASES {
            let middle = (half - 1) as f64 + phase as f64 / PHASES as f64;
            let row = (0..taps).map(|tap| {
                let x = tap as f64 - middle;
                let angle = std::f64::consts::PI * x / half as f64;
                let window =
                    if x.abs() < half as f64 { 0.42 + 0.5 * angle.cos() + 0.08 * (2.0 * angle).cos() } else { 0.0 };
                let sinc = std::f64::consts::PI * x * cutoff;
                window * if sinc == 0.0 { cutoff } else { cutoff * sinc.sin() / sinc }
            });
            let row: Vec<f64> = row.collect();
            let sum: f64 = row.iter().sum();
            values.extend(row.into_iter().map(|value| (value / sum) as f32));
        }
        Self { taps, values, from, to, phase: 0 }
    }

    /// How many frames `count` of the device's need.
    fn needed(&self, count: usize) -> usize {
        let last = u64::from(self.phase) + count as u64 * u64::from(self.from);
        (last / u64::from(self.to)) as usize + self.taps
    }

    /// Goes to the device's next frame, and gives how many frames that is further.
    fn advance(&mut self) -> usize {
        let phase = u64::from(self.phase) + u64::from(self.from);
        self.phase = (phase % u64::from(self.to)) as u32;
        (phase / u64::from(self.to)) as usize
    }

    /// One frame of the device from the first `taps` frames.
    fn write(&self, frames: &[f32], out: &mut [f32]) {
        let place = f64::from(self.phase) / f64::from(self.to) * PHASES as f64;
        let (row, part) = (place as usize, place.fract() as f32);
        let (low, high) = (&self.values[row * self.taps..], &self.values[(row + 1) * self.taps..]);
        out.fill(0.0);
        let channels = out.len();
        for ((frame, low), high) in frames.chunks_exact(channels).take(self.taps).zip(low).zip(high) {
            let gain = low + (high - low) * part;
            out.iter_mut().zip(frame).for_each(|(out, sample)| *out += gain * sample);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Speaker {
    FrontLeft,
    FrontRight,
    Center,
    Low,
    BackLeft,
    BackRight,
    BackCenter,
    SideLeft,
    SideRight,
}

/// The speakers in the order of a WAV file.
fn speakers(channels: usize) -> &'static [Speaker] {
    use Speaker::*;
    match channels {
        1 => &[Center],
        2 => &[FrontLeft, FrontRight],
        3 => &[FrontLeft, FrontRight, Center],
        4 => &[FrontLeft, FrontRight, BackLeft, BackRight],
        5 => &[FrontLeft, FrontRight, Center, BackLeft, BackRight],
        6 => &[FrontLeft, FrontRight, Center, Low, BackLeft, BackRight],
        7 => &[FrontLeft, FrontRight, Center, Low, BackCenter, SideLeft, SideRight],
        8 => &[FrontLeft, FrontRight, Center, Low, BackLeft, BackRight, SideLeft, SideRight],
        _ => &[],
    }
}

/// How much of each channel goes to each of the device's. What a device has no speaker for goes to those nearby.
fn gains(from: usize, to: usize) -> Vec<f32> {
    use Speaker::*;
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let mut gains = vec![0.0; from * to];
    // Devices with more channels have the usual ones first
    let (sources, targets) = (speakers(from), speakers(to.min(8)));
    if sources.is_empty() || targets.is_empty() || from == to {
        // Nobody knows what they are for
        (0..from.min(to)).for_each(|channel| gains[channel * from + channel] = 1.0);
        return gains;
    }
    let place = |speaker: Speaker| targets.iter().position(|target| *target == speaker);
    for (channel, speaker) in sources.iter().enumerate() {
        // The first that the device has
        let choices: &[&[(Speaker, f32)]] = match speaker {
            // One channel alone is as loud as two
            Center if from == 1 => &[&[(FrontLeft, 1.0), (FrontRight, 1.0)]],
            Center => &[&[(Center, 1.0)], &[(FrontLeft, HALF), (FrontRight, HALF)]],
            FrontLeft | FrontRight => &[&[(*speaker, 1.0)], &[(Center, HALF)]],
            Low => &[&[(Low, 1.0)]],
            BackLeft => &[&[(BackLeft, 1.0)], &[(SideLeft, 1.0)], &[(FrontLeft, HALF)], &[(Center, 0.5)]],
            BackRight => &[&[(BackRight, 1.0)], &[(SideRight, 1.0)], &[(FrontRight, HALF)], &[(Center, 0.5)]],
            SideLeft => &[&[(SideLeft, 1.0)], &[(BackLeft, 1.0)], &[(FrontLeft, HALF)], &[(Center, 0.5)]],
            SideRight => &[&[(SideRight, 1.0)], &[(BackRight, 1.0)], &[(FrontRight, HALF)], &[(Center, 0.5)]],
            BackCenter => &[
                &[(BackCenter, 1.0)],
                &[(BackLeft, HALF), (BackRight, HALF)],
                &[(FrontLeft, 0.5), (FrontRight, 0.5)],
                &[(Center, 0.5)],
            ],
        };
        let choice = choices.iter().find(|choice| choice.iter().all(|(speaker, _)| place(*speaker).is_some()));
        for (speaker, gain) in choice.into_iter().copied().flatten() {
            if let Some(target) = place(*speaker) {
                gains[target * from + channel] = *gain;
            }
        }
    }
    // Together they must not be louder than the loudest possible
    let loudest = gains.chunks_exact(from).map(|row| row.iter().sum()).fold(1.0, f32::max);
    gains.iter_mut().for_each(|gain| *gain /= loudest);
    gains
}

#[cfg(feature = "audio")]
mod device {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

    use super::*;

    /// The system's standard device, with the format it has.
    pub struct Device;

    struct DeviceStream(#[allow(dead_code)] cpal::Stream);

    impl AudioStream for DeviceStream {}

    impl AudioOutput for Device {
        fn open(&self, format: AudioFormat, fill: Fill, on_lost: OnLost) -> Result<Box<dyn AudioStream>> {
            let device = cpal::default_host().default_output_device();
            let device = device.ok_or_else(|| AppError::not_found("There is no audio device to play sounds with"))?;
            let config = device.default_output_config().map_err(failed)?;
            let to = AudioFormat { rate: config.sample_rate(), channels: config.channels().into() };
            let converter = Converter::new(format, to, fill);
            let (kind, config) = (config.sample_format(), config.config());
            let stream = match kind {
                SampleFormat::F32 => start::<f32>(&device, config, converter, on_lost),
                SampleFormat::F64 => start::<f64>(&device, config, converter, on_lost),
                SampleFormat::I32 => start::<i32>(&device, config, converter, on_lost),
                SampleFormat::I24 => start::<cpal::I24>(&device, config, converter, on_lost),
                SampleFormat::I16 => start::<i16>(&device, config, converter, on_lost),
                SampleFormat::U16 => start::<u16>(&device, config, converter, on_lost),
                SampleFormat::U8 => start::<u8>(&device, config, converter, on_lost),
                other => Err(AppError::unsupported(format!("The audio device wants its samples as {other}"))),
            }?;
            Ok(Box::new(DeviceStream(stream)))
        }
    }

    fn start<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: StreamConfig,
        mut converter: Converter,
        mut on_lost: OnLost,
    ) -> Result<cpal::Stream> {
        let mut buffer = Vec::new();
        let write = move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
            let times = info.timestamp();
            buffer.resize(out.len(), 0.0);
            converter.write(&mut buffer, times.playback.duration_since(times.callback));
            // Between two loud samples the filter can go beyond 1, where 24 bits would begin again at the other end
            const LOUDEST: f32 = 1.0 - f32::EPSILON / 2.0;
            out.iter_mut().zip(&buffer).for_each(|(out, sample)| *out = T::from_sample(sample.clamp(-1.0, LOUDEST)));
        };
        let on_error = move |error: cpal::Error| {
            use cpal::ErrorKind::*;
            let is_over = match error.kind() {
                DeviceNotAvailable | StreamInvalidated => true,
                Xrun | RealtimeDenied | DeviceChanged => false,
                // cpal ends its thread after any other error on Windows, and goes on elsewhere
                _ => cfg!(windows),
            };
            if is_over {
                on_lost(failed(error));
            } else {
                tracing::debug!("The audio device says: {error}");
            }
        };
        let stream = device.build_output_stream(config, write, on_error, None).map_err(failed)?;
        stream.play().map_err(failed)?;
        Ok(stream)
    }

    fn failed(error: cpal::Error) -> AppError {
        AppError::new(sb_contract::ErrorCode::Io, "The audio device can't be used").with_details(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono(rate: u32) -> AudioFormat {
        AudioFormat { rate, channels: 1 }
    }

    /// A tone of 1 kHz at one rate, as a device with another one gets it.
    fn convert(from: u32, to: u32, frames: usize, frequency: f64) -> Vec<f32> {
        let mut next = 0;
        let tone = move |frame: usize, rate: u32| {
            (std::f64::consts::TAU * frequency * frame as f64 / f64::from(rate)).sin() as f32 * 0.5
        };
        let fill = move |out: &mut [f32], _: Duration| {
            for out in out {
                *out = tone(next, from);
                next += 1;
            }
        };
        let mut converter = Converter::new(mono(from), mono(to), Box::new(fill));
        let mut result = vec![0.0; frames];
        // Devices ask for different sizes
        let (mut rest, mut size) = (&mut result[..], 1);
        while !rest.is_empty() {
            let (now, later) = rest.split_at_mut(size.min(rest.len()));
            converter.write(now, Duration::ZERO);
            (rest, size) = (later, size * 3 % 701 + 1);
        }
        result
    }

    #[test]
    fn a_tone_stays_the_same_at_another_rate() {
        for (from, to) in
            [(44100, 48000), (48000, 44100), (22050, 48000), (48000, 48000), (24000, 192_000), (96000, 44100)]
        {
            let converted = convert(from, to, to as usize / 4, 1000.0);
            let expected =
                |frame: usize| (std::f64::consts::TAU * 1000.0 * frame as f64 / f64::from(to)).sin() as f32 * 0.5;
            // The first frames follow after silence, which isn't part of the tone
            let error = converted.iter().enumerate().skip(400).map(|(frame, sample)| (sample - expected(frame)).abs());
            let error = error.fold(0.0, f32::max);
            assert!(error < 0.001, "{from} to {to}: {error}");
        }
    }

    #[test]
    fn what_a_low_rate_cant_have_is_left_out() {
        let converted = convert(48000, 16000, 4000, 11000.0);
        let loudest = converted.iter().skip(400).fold(0.0, |loudest: f32, sample| loudest.max(sample.abs()));
        assert!(loudest < 0.001, "{loudest}");
    }

    #[test]
    fn channels() {
        assert_eq!(gains(1, 2), [1.0, 1.0]);
        assert_eq!(gains(2, 2), [1.0, 0.0, 0.0, 1.0]);
        // Two channels on a device with six: only in front
        let six = gains(2, 6);
        assert_eq!(six[..4], [1.0, 0.0, 0.0, 1.0]);
        assert!(six[4..].iter().all(|gain| *gain == 0.0));
        // None gets louder than it may be, and none but the low one is lost
        for from in 1..=8 {
            for to in 1..=8 {
                let gains = gains(from, to);
                assert!(gains.chunks(from).all(|row| row.iter().sum::<f32>() < 1.0001), "{from} to {to}");
                for channel in 0..from {
                    let is_heard = (0..to).any(|target| gains[target * from + channel] > 0.0);
                    assert!(is_heard || speakers(from)[channel] == Speaker::Low, "{channel} of {from} to {to}");
                }
            }
        }
        // More than anybody knows
        assert_eq!(gains(12, 2).iter().sum::<f32>(), 2.0);
        assert_eq!(gains(1, 16)[..3], [1.0, 1.0, 0.0]);
    }
}
