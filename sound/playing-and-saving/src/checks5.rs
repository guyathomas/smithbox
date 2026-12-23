
// ---------------------------------------------------------------------------------------------------------------------

/// What a user does: exports a Wwise bank (four at once, each sound a file of its own), and listens to its sounds meanwhile.
#[test]
#[ignore]
fn check_listening_during_an_export() {
    let decoder = Arc::new(backend::Vgmstream::at(std::env::var_os("VGMSTREAM_CLI").unwrap().into()));
    let player = Player::new(decoder.clone(), Arc::new(backend::Silence), || {});
    let sources: Vec<Source> = (0..300u32).map(|media| {
        let samples: Vec<i16> = (0..(i64::from(media) % 5 * 200_000 + 3000)).map(|at| (at % 1000) as i16).collect();
        let data: &'static [u8] = wem(&samples, 1, 48000, None).leak();
        Source { extension: "wem", key: SourceKey { stamp: 1, part: media }, ..source("/cs_main.bnk", 0, data) }
    }).collect();
    let (failed, done, played, bad) = <(AtomicUsize, AtomicUsize, AtomicUsize, AtomicUsize)>::default();
    let first: Mutex<Option<String>> = Mutex::default();
    let is_over = std::sync::atomic::AtomicBool::new(false);
    let rounds = 20;
    thread::scope(|scope| {
        scope.spawn(|| {
            let mut at = 5usize;
            while !is_over.load(Relaxed) {
                // The one that the export is at, about
                at = (at * 1103515245 + 12345) % (1 << 31);
                let near = (done.load(Relaxed) + at / 65536 % 12) % sources.len();
                player.play(1, sources[near].clone());
                played.fetch_add(1, Relaxed);
                thread::sleep(Duration::from_millis(50));
                if player.info().error.is_some() {
                    bad.fetch_add(1, Relaxed);
                }
            }
        });
        for _ in 0..rounds {
            let next = AtomicUsize::new(0);
            done.store(0, Relaxed);
            thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| while let Some(source) = sources.get(next.fetch_add(1, Relaxed)) {
                        let mut data = Vec::new();
                        let result = decoder.decode(source).map_err(|e| e.to_string())
                            .and_then(|mut input| input.read_to_end(&mut data).map_err(|e| e.to_string()));
                        done.fetch_add(1, Relaxed);
                        let expected = 44 + 2 * (source.key.part as usize % 5 * 200_000 + 3000);
                        if result.is_err() || data.len() != expected {
                            failed.fetch_add(1, Relaxed);
                            first.lock().unwrap().get_or_insert(format!("{result:?}, {} of {expected} bytes", data.len()));
                        }
                    });
                }
            });
        }
        is_over.store(true, Relaxed);
    });
    println!("{} of {} exported sounds failed, {} of {} played ones: {:?}", failed.load(Relaxed), rounds * sources.len(),
        bad.load(Relaxed), played.load(Relaxed), first.lock().unwrap());
}
