
// ---------------------------------------------------------------------------------------------------------------------
// With the real cpal, on the ALSA device of /tmp/check-ed-b/clock. Run by run-audio.sh, which makes `default_output` public.

/// Sines with 16 bits, of 400 Hz in the first channel, 800 in the second and so on.
#[cfg(feature = "audio")]
struct Sines {
    rate: u32,
    channels: u16,
    frames: usize,
    amplitude: f64,
}

#[cfg(feature = "audio")]
impl Decoder for Sines {
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn info(&self, _: &Source) -> Result<SoundInfo> {
        Err(AppError::unsupported("no"))
    }
    fn decode(&self, _: &Source) -> Result<Box<dyn Read + Send>> {
        let value = |frame: usize, channel: u16| {
            let angle = std::f64::consts::TAU * 400.0 * f64::from(channel + 1) * frame as f64 / f64::from(self.rate);
            // cos, so that the first frame is loud
            ((angle.cos() * self.amplitude * 32767.0).round() as i16).to_le_bytes()
        };
        let samples = (0..self.frames).flat_map(|frame| (0..self.channels).flat_map(move |c| value(frame, c)));
        Ok(Box::new(io::Cursor::new(wav(self.rate, self.channels, &samples.collect::<Vec<_>>()))))
    }
}

#[cfg(feature = "audio")]
#[derive(Clone, Copy, Debug)]
struct Config {
    format: u32,
    channels: u32,
    rate: u32,
    period: u32,
    buffer: u32,
    latency: u32,
}

#[cfg(feature = "audio")]
impl Config {
    fn set(&self) {
        let set = |name: &str, value: u32| std::env::set_var(name, value.to_string());
        set("CLOCK_FORMATS", self.format);
        set("CLOCK_CHANNELS", self.channels);
        set("CLOCK_RATES", self.rate);
        set("CLOCK_PERIOD", self.period);
        set("CLOCK_BUFFER", self.buffer);
        set("CLOCK_LATENCY", self.latency);
        std::env::remove_var("CLOCK_DIE_MS");
        std::env::set_var("CLOCK_OUT", OUT);
    }

    fn read(&self, data: &[u8]) -> Vec<f64> {
        match self.format {
            1 => data.iter().map(|b| (f64::from(*b) - 128.0) / 128.0).collect(),
            2 => data.as_chunks().0.iter().map(|b| f64::from(i16::from_le_bytes(*b)) / 32768.0).collect(),
            4 => data.as_chunks().0.iter().map(|b| (f64::from(u16::from_le_bytes(*b)) - 32768.0) / 32768.0).collect(),
            // S24_LE: the low three bytes. What is in the fourth is ignored by the hardware
            6 => data.as_chunks().0.iter().map(|b| f64::from(i32::from_le_bytes(*b) << 8 >> 8) / 8388608.0).collect(),
            10 => data.as_chunks().0.iter().map(|b| f64::from(i32::from_le_bytes(*b)) / 2147483648.0).collect(),
            14 => data.as_chunks().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect(),
            16 => data.as_chunks().0.iter().map(|b| f64::from_le_bytes(*b)).collect(),
            other => panic!("{other}"),
        }
    }
}

#[cfg(feature = "audio")]
const OUT: &str = "/tmp/check-ed-b/tmp/heard";

#[cfg(feature = "audio")]
fn take_heard() -> Option<(String, Vec<u8>)> {
    let mut found = None;
    let mut paths: Vec<_> = fs::read_dir("/tmp/check-ed-b/tmp").unwrap().map(|file| file.unwrap().path()).collect();
    // `.txt` is written last and read first
    paths.sort_by_key(|path| path.extension().is_none_or(|e| e != "txt"));
    if !paths.iter().any(|path| path.to_str().unwrap().starts_with(OUT) && path.extension().is_some_and(|e| e == "txt")) {
        return None;
    }
    for path in paths {
        let name = path.to_str().unwrap().to_owned();
        if name.starts_with(OUT) && name.ends_with(".txt") {
            let data = fs::read(name.replace(".txt", ".heard")).unwrap_or_default();
            found = Some((fs::read_to_string(&path).unwrap(), data));
        }
        if name.starts_with(OUT) {
            fs::remove_file(&path).unwrap();
        }
    }
    found
}

/// Plays it to its end through cpal, and gives what the device heard, frame after frame from the first that isn't silent.
#[cfg(feature = "audio")]
fn hear(config: Config, sines: Sines) -> std::result::Result<(String, Vec<Vec<f64>>, usize), String> {
    take_heard();
    config.set();
    let player = Player::new(Arc::new(sines), backend::default_output(), || {});
    player.play(1, source("sines", 1, b""));
    let info = until(|| player.info(), |info| matches!(info.state, PlayerState::Stopped | PlayerState::Failed));
    if let Some(error) = info.error {
        return Err(format!("{}: {:?}", error.message, error.details));
    }
    let (text, data) = until(take_heard, |heard| heard.is_some()).unwrap();
    let samples = config.read(&data);
    let frames: Vec<Vec<f64>> = samples.chunks(config.channels as usize).map(<[f64]>::to_vec).collect();
    let first = frames.iter().position(|frame| frame.iter().any(|sample| sample.abs() > 0.02)).unwrap_or(frames.len());
    Ok((text, frames, first))
}

/// How much of a frequency is in a channel of the device.
#[cfg(feature = "audio")]
fn loudness(frames: &[Vec<f64>], channel: usize, frequency: f64, rate: u32) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (index, frame) in frames.iter().enumerate() {
        let angle = std::f64::consts::TAU * frequency * index as f64 / f64::from(rate);
        re += frame[channel] * angle.cos();
        im += frame[channel] * angle.sin();
    }
    (re * re + im * im).sqrt() * 2.0 / frames.len() as f64
}

#[cfg(feature = "audio")]
#[test]
#[ignore]
fn audio_formats() {
    let names = [(1, "u8"), (2, "i16"), (4, "u16"), (6, "i24"), (10, "i32"), (14, "f32"), (16, "f64")];
    for (format, name) in names {
        for (from, to) in [(48000, 48000), (44100, 48000), (24000, 192000), (48000, 44100)] {
            let config = Config { format, channels: 2, rate: to, period: to / 100, buffer: to / 25, latency: to / 50 };
            let frames = from as usize / 5;
            match hear(config, Sines { rate: from, channels: 2, frames, amplitude: 0.5 }) {
                Err(error) => println!("{name} {from} to {to}: {error}"),
                Ok((text, heard, first)) => {
                    // The place of the first frame that fits best, in frames of the device
                    let error_at = |start: f64| {
                        let steady = first + 400..first + heard.len().saturating_sub(first + 400).min(4000);
                        steady.map(|index| {
                            let time = (index as f64 - start) / f64::from(to);
                            let expected = |channel: usize| 0.5 * (std::f64::consts::TAU * 400.0 * (channel + 1) as f64 * time).cos();
                            (0..2).map(|c| (heard[index][c] - expected(c)).abs()).fold(0.0, f64::max)
                        }).fold(0.0, f64::max)
                    };
                    let best = (-400..=400).map(|step| first as f64 + f64::from(step) * 0.1);
                    let (start, error) = best.map(|start| (start, error_at(start))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                    let last = heard.iter().rposition(|frame| frame.iter().any(|sample| sample.abs() > 0.02)).unwrap();
                    let length = last as f64 + 1.0 - start;
                    println!("{name} {from} to {to}: error {error:.5}, {length:.1} of {:.1} frames, after {} heard | {}",
                        frames as f64 * f64::from(to) / f64::from(from), heard.len() - last - 1, text.trim());
                }
            }
        }
    }
}

#[cfg(feature = "audio")]
#[test]
#[ignore]
fn audio_channels() {
    let only: Vec<u16> = std::env::var("FROM").map(|f| f.split(',').map(|n| n.parse().unwrap()).collect()).unwrap_or(vec![1, 2, 4, 6, 8]);
    for from in only {
        for to in [1u32, 2, 4, 6, 8, 16] {
            let config = Config { format: 14, channels: to, rate: 48000, period: 480, buffer: 1920, latency: 0 };
            match hear(config, Sines { rate: 48000, channels: from, frames: 9600, amplitude: 0.5 }) {
                Err(error) => println!("{from} to {to}: {error}"),
                Ok((_, heard, first)) => {
                    let part = &heard[first..first + 9600];
                    println!("{from} channels on a device with {to}:");
                    for target in 0..to as usize {
                        let row = (0..from).map(|c| loudness(part, target, 400.0 * f64::from(c + 1), 48000) * 2.0);
                        let row: Vec<_> = row.map(|gain| format!("{gain:.2}")).collect();
                        println!("   {target}: {}", row.join(" "));
                    }
                }
            }
        }
    }
}

/// A full scale signal gets louder than 1 when its rate is changed.
#[cfg(feature = "audio")]
#[test]
#[ignore]
fn audio_too_loud() {
    struct Square;
    impl Decoder for Square {
        fn check(&self) -> Result<()> {
            Ok(())
        }
        fn info(&self, _: &Source) -> Result<SoundInfo> {
            Err(AppError::unsupported("no"))
        }
        fn decode(&self, _: &Source) -> Result<Box<dyn Read + Send>> {
            // Clipped, as loud game sounds are
            let samples = (0..8820i32).flat_map(|at| if at / 50 % 2 == 0 { 32767i16 } else { -32768 }.to_le_bytes());
            Ok(Box::new(io::Cursor::new(wav(44100, 1, &samples.collect::<Vec<_>>()))))
        }
    }
    for (format, name) in [(2, "i16"), (6, "i24"), (10, "i32"), (14, "f32")] {
        take_heard();
        let config = Config { format, channels: 2, rate: 48000, period: 480, buffer: 1920, latency: 0 };
        config.set();
        let player = Player::new(Arc::new(Square), backend::default_output(), || {});
        player.play(1, source("square", 1, b""));
        until(|| player.info(), |info| matches!(info.state, PlayerState::Stopped | PlayerState::Failed));
        let (_, data) = until(take_heard, |heard| heard.is_some()).unwrap();
        let left: Vec<f64> = config.read(&data).chunks(2).map(|frame| frame[0]).collect();
        let jumps = left.windows(2).filter(|pair| (pair[0] - pair[1]).abs() > 1.5).count();
        let loudest = left.iter().fold(0.0, |a: f64, b| a.max(b.abs()));
        println!("{name}: loudest {loudest:.3}, {jumps} jumps from one end to the other between two frames (the signal has {} edges)", 8820 / 50 - 1);
    }
}

#[cfg(feature = "audio")]
#[test]
#[ignore]
fn audio_deadlock() {
    let config = Config { format: 14, channels: 2, rate: 48000, period: 480, buffer: 1440, latency: 960 };
    config.set();
    std::env::remove_var("CLOCK_OUT");
    for stops in [false, true] {
        let ended = Arc::new(AtomicUsize::new(0));
        let (rounds, players) = (50, 10);
        let stuck: Arc<Mutex<BTreeSet<usize>>> = Arc::default();
        for number in 0..players {
            let (ended, stuck) = (ended.clone(), stuck.clone());
            thread::spawn(move || {
                stuck.lock().unwrap().insert(number);
                for round in 0..rounds {
                    let frames = 2000 + (round * 137 + number * 71) % 2000;
                    let player = Player::new(Arc::new(Tone(frames)), backend::default_output(), || {});
                    player.play(1, source("tone", 1, b""));
                    if stops {
                        thread::sleep(Duration::from_micros(40000 + (round as u64 * 1370) % 11000));
                        player.stop();
                        thread::sleep(Duration::from_millis(30));
                        // Hangs when the thread of the player does
                        player.info();
                    } else {
                        while player.info().state != PlayerState::Stopped {
                            thread::sleep(Duration::from_millis(3));
                        }
                        thread::sleep(Duration::from_millis(20));
                        player.info();
                    }
                    ended.fetch_add(1, Relaxed);
                }
                stuck.lock().unwrap().remove(&number);
            });
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(40) && !(start.elapsed() > Duration::from_secs(1) && stuck.lock().unwrap().is_empty()) {
            thread::sleep(Duration::from_millis(50));
        }
        println!("real cpal, {}: {} sounds ended, {} of {players} players hang for good",
            if stops { "stopped" } else { "to the end" }, ended.load(Relaxed), stuck.lock().unwrap().len());
    }
}

/// The device goes away while a sound plays.
#[cfg(feature = "audio")]
#[test]
#[ignore]
fn audio_unplugged() {
    for deaths in [1, 3, 9] {
        let config = Config { format: 14, channels: 2, rate: 48000, period: 480, buffer: 1920, latency: 0 };
        config.set();
        std::env::set_var("CLOCK_DIE_MS", "200");
        std::env::set_var("CLOCK_DEATHS", deaths.to_string());
        let player = Player::new(Arc::new(Sines { rate: 48000, channels: 1, frames: 96000, amplitude: 0.5 }), backend::default_output(), || {});
        let start = Instant::now();
        player.play(1, source("sines", 1, b""));
        let info = until(|| player.info(), |info| matches!(info.state, PlayerState::Stopped | PlayerState::Failed));
        println!("{deaths} streams (so far) die: {:?} after {:?}, {:?}", info.state, start.elapsed(), info.error);
    }
}

/// A sound server with a big buffer, as cpal's own notes say PipeWire has: how long does a pause take?
#[cfg(feature = "audio")]
#[test]
#[ignore]
fn audio_big_buffer() {
    let config = Config { format: 14, channels: 2, rate: 48000, period: 1024, buffer: 1 << 20, latency: 0 };
    config.set();
    take_heard();
    let player = Player::new(Arc::new(Sines { rate: 48000, channels: 1, frames: 480000, amplitude: 0.5 }), backend::default_output(), || {});
    player.play(1, source("sines", 1, b""));
    thread::sleep(Duration::from_millis(1000));
    println!("position after 1 s: {:?}", player.info().position);
    player.toggle();
    thread::sleep(Duration::from_millis(3000));
    println!("position 3 s after the pause: {:?} {:?}", player.info().position, player.info().state);
    player.stop();
    let (text, data) = until(take_heard, |heard| heard.is_some()).unwrap();
    let left: Vec<f64> = config.read(&data).chunks(2).map(|frame| frame[0]).collect();
    let last = left.iter().rposition(|sample| sample.abs() > 0.02).unwrap();
    println!("sound was heard for {:.2} s, the pause was after 1 s | {}", last as f64 / 48000.0, text.trim());
}

/// One sound after another, as one user hears them. Each that hangs is left behind.
#[cfg(feature = "audio")]
#[test]
#[ignore]
fn audio_alone_deadlock() {
    let config = Config { format: 14, channels: 2, rate: 48000, period: 480, buffer: 1440, latency: 960 };
    config.set();
    std::env::remove_var("CLOCK_OUT");
    for stops in [false, true] {
        let mut hung = Vec::new();
        for round in 0..1000usize {
            let (done, wait) = std::sync::mpsc::channel();
            thread::spawn(move || {
                let player = Player::new(Arc::new(Tone(2000 + round * 137 % 2000)), backend::default_output(), || {});
                player.play(1, source("tone", 1, b""));
                if stops {
                    thread::sleep(Duration::from_micros(40000 + (round as u64 * 1370) % 11000));
                    player.stop();
                } else {
                    while player.info().state != PlayerState::Stopped {
                        thread::sleep(Duration::from_millis(3));
                    }
                }
                thread::sleep(Duration::from_millis(10));
                player.info();
                let _ = done.send(());
            });
            if wait.recv_timeout(Duration::from_secs(2)).is_err() {
                hung.push(round);
            }
        }
        println!("one player with real cpal, {}: {} of 1000 hang for good: {hung:?}", if stops { "stopped" } else { "to the end" }, hung.len());
    }
}
