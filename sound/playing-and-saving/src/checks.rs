
// ---------------------------------------------------------------------------------------------------------------------
// Checks of the second agent. They come after a copy of tests/backend.rs, for its World.

/// A device as cpal's: a thread that asks for samples in periods, and that is joined when the stream is dropped
/// (cpal 0.18.2: src/host/alsa/mod.rs `impl Drop for Stream`, src/host/wasapi/stream.rs `impl Drop for Stream`).
struct Joining {
    period: Duration,
    /// Between the wake-up of the thread and the call of `fill`: GetCurrentPadding, GetBuffer, filling it with silence.
    before: Duration,
    /// Streams that are being dropped right now, with the time that this began.
    dropping: Arc<Mutex<BTreeMap<usize, Instant>>>,
    next: AtomicUsize,
}

struct JoiningStream {
    is_over: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
    dropping: Arc<Mutex<BTreeMap<usize, Instant>>>,
    number: usize,
}

impl AudioStream for JoiningStream {}

impl Drop for JoiningStream {
    fn drop(&mut self) {
        self.dropping.lock().unwrap().insert(self.number, Instant::now());
        self.is_over.store(true, Relaxed);
        let _ = self.thread.take().unwrap().join();
        self.dropping.lock().unwrap().remove(&self.number);
    }
}

impl Joining {
    fn new(period: Duration, before: Duration) -> Self {
        Self { period, before, dropping: Arc::default(), next: AtomicUsize::new(0) }
    }

    /// How many are in their `drop` for more than a second.
    fn hung(&self) -> usize {
        self.dropping.lock().unwrap().values().filter(|since| since.elapsed() > Duration::from_secs(1)).count()
    }
}

impl AudioOutput for Joining {
    fn open(&self, format: AudioFormat, mut fill: Fill, _: OnLost) -> Result<Box<dyn AudioStream>> {
        let is_over = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let over = is_over.clone();
        let (period, before) = (self.period, self.before);
        let frames = (f64::from(format.rate) * period.as_secs_f64()) as usize;
        let mut buffer = vec![0.0; frames * format.channels];
        let thread = thread::spawn(move || {
            let mut next = Instant::now();
            while !over.load(Relaxed) {
                let work = Instant::now();
                while work.elapsed() < before {
                    std::hint::spin_loop();
                }
                fill(&mut buffer, period * 2);
                next += period;
                // As WaitForMultipleObjects does, it also wakes up when the stream is to end
                while !over.load(Relaxed) && Instant::now() < next {
                    thread::sleep(Duration::from_micros(200));
                }
            }
        });
        let number = self.next.fetch_add(1, Relaxed);
        Ok(Box::new(JoiningStream { is_over, thread: Some(thread), dropping: self.dropping.clone(), number }))
    }
}

struct Tone(usize);

impl Decoder for Tone {
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn info(&self, _: &Source) -> Result<SoundInfo> {
        Err(AppError::unsupported("no"))
    }
    fn decode(&self, _: &Source) -> Result<Box<dyn Read + Send>> {
        let samples: Vec<u8> = (0..self.0).flat_map(|at| (at as i16).to_le_bytes()).collect();
        Ok(Box::new(io::Cursor::new(wav(48000, 1, &samples))))
    }
}

/// Plays short sounds to their end, and others that are stopped, on many players, and counts how many of them hang.
fn count_hangs(period_ms: u64, before_us: u64, stops: bool) -> (usize, usize) {
    let output = Arc::new(Joining::new(Duration::from_millis(period_ms), Duration::from_micros(before_us)));
    let (rounds, players) = (40, 25);
    let ended = Arc::new(AtomicUsize::new(0));
    for player in 0..players {
        let (output, ended) = (output.clone(), ended.clone());
        // Not joined: one that hangs never ends
        thread::spawn(move || {
            for round in 0..rounds {
                // 20 to 60 ms
                let player = Player::new(Arc::new(Tone(1000 + (round * 37 + player * 71) % 2000)), output.clone(), || {});
                player.play(1, source("tone", 1, b""));
                if stops {
                    thread::sleep(Duration::from_millis(30 + (round as u64 * 7 + player_number(round)) % 11));
                    player.stop();
                    // Whether it ended isn't told, so the next one just begins
                    thread::sleep(Duration::from_millis(30));
                } else {
                    while player.info().state != PlayerState::Stopped {
                        thread::sleep(Duration::from_millis(2));
                    }
                }
                ended.fetch_add(1, Relaxed);
            }
        });
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) && ended.load(Relaxed) < rounds * players as usize {
        thread::sleep(Duration::from_millis(50));
    }
    thread::sleep(Duration::from_millis(1500));
    (ended.load(Relaxed), output.hung())
}

fn player_number(round: usize) -> u64 {
    (round * 13 % 5) as u64
}

#[test]
#[ignore]
fn check_deadlock_with_a_device_that_joins() {
    for before in [5, 20, 100] {
        for stops in [false, true] {
            let (ended, hung) = count_hangs(10, before, stops);
            println!("{before} us before fill, {}: {ended} of 1000 sounds ended, {hung} hang for good",
                if stops { "stopped" } else { "to the end" });
        }
    }
}

/// The same for the whole project: when the player hangs, so does each command.
#[test]
#[ignore]
fn check_deadlock_blocks_the_project() {
    /// Asks for samples at the moment that its stream is dropped: the worst time, which only takes luck
    struct AtTheWorstTime;
    struct Stream(Arc<std::sync::Barrier>, Option<thread::JoinHandle<()>>);
    impl AudioStream for Stream {}
    impl Drop for Stream {
        fn drop(&mut self) {
            self.0.wait();
            let _ = self.1.take().unwrap().join();
        }
    }
    impl AudioOutput for AtTheWorstTime {
        fn open(&self, _: AudioFormat, mut fill: Fill, _: OnLost) -> Result<Box<dyn AudioStream>> {
            let barrier = Arc::new(std::sync::Barrier::new(2));
            let at = barrier.clone();
            let thread = thread::spawn(move || {
                fill(&mut [0.0; 100], Duration::ZERO);
                at.wait();
                fill(&mut [0.0; 100], Duration::ZERO);
            });
            Ok(Box::new(Stream(barrier, Some(thread))))
        }
    }
    let (world, _) = elden_ring_world();
    world.host.shared.provide::<dyn AudioOutput>(Arc::new(AtTheWorstTime));
    SoundEditor.load(&world.cx()).unwrap();
    world.call("sound/play", json!(world.sound(MAIN, 901)));
    world.until(|info| info.state == PlayerState::Playing && info.decoded == info.duration);
    thread::sleep(Duration::from_millis(50));
    let (host, id) = (world.host.clone(), world.id);
    let (done, wait) = std::sync::mpsc::channel();
    let stop = done.clone();
    let again = host.clone();
    thread::spawn(move || {
        let _ = again.call(Call { name: "sound/stop".into(), project: Some(id), args: Value::Null });
        let _ = stop.send("sound/stop");
    });
    thread::sleep(Duration::from_millis(100));
    thread::spawn(move || {
        let _ = host.read_project(id, |_| Ok(()));
        let _ = done.send("reading the project");
    });
    match wait.recv_timeout(Duration::from_secs(5)) {
        Ok(what) => println!("no hang: {what} came back"),
        Err(_) => println!("HANG: after 5 s neither sound/stop nor any read of the project came back"),
    }
    std::mem::forget(world);
}
