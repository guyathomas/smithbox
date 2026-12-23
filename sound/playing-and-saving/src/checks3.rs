
// ---------------------------------------------------------------------------------------------------------------------

fn with_vgmstream(world: &World) {
    let decoder = Arc::new(backend::Vgmstream::at(std::env::var_os("VGMSTREAM_CLI").unwrap().into()));
    world.host.shared.provide::<dyn Decoder>(decoder);
}

/// How long the files of the decoder stay after the project was closed while a sound plays.
#[test]
#[ignore]
fn check_time_until_files_are_gone() {
    let sound = std::env::temp_dir().join("Smithbox/Sound");
    let folders = || -> BTreeSet<PathBuf> { fs::read_dir(&sound).into_iter().flatten().map(|f| f.unwrap().path()).collect() };
    let mut longest = Duration::ZERO;
    for round in 0..20 {
        let before = folders();
        let (world, _) = elden_ring_world();
        with_vgmstream(&world);
        // Provided services hold the decoder. The program has none, and then it belongs to the player alone
        world.host.shared.provide::<dyn Decoder>(Arc::new(Tone(1)));
        world.host.shared.provide::<dyn AudioOutput>(Arc::new(Joining::new(Duration::from_millis(10), Duration::ZERO)));
        let decoder = Arc::new(backend::Vgmstream::at(std::env::var_os("VGMSTREAM_CLI").unwrap().into()));
        let player = Player::new(decoder, Arc::new(backend::Silence), || {});
        player.play(1, long_fsb());
        until(|| player.info(), |info| info.state == PlayerState::Playing);
        thread::sleep(Duration::from_millis(round * 3));
        drop(player);
        let start = Instant::now();
        while folders() != before && start.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_micros(200));
        }
        longest = longest.max(start.elapsed());
        print!("{:?} ", start.elapsed());
    }
    println!("the files are gone at most {longest:?} after the player was dropped");
}

/// Everything at once, with a fake decoder, and an output that doesn't wait (or the known hang would hide the others).
#[test]
#[ignore]
fn check_stress() {
    let seconds = std::env::var("STRESS_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
    let (world, _) = elden_ring_world();
    let real = std::env::var_os("STRESS_REAL").is_some();
    if real {
        with_vgmstream(&world);
    }
    world.host.shared.provide::<dyn AudioOutput>(Arc::new(backend::Silence));
    SoundEditor.load(&world.cx()).unwrap();
    // Another copy of the game's sound, so that there is always something to bring back
    let is_over = std::sync::atomic::AtomicBool::new(false);
    let counts: Mutex<BTreeMap<&str, (usize, usize, BTreeMap<String, usize>)>> = Mutex::default();
    let note = |what: &'static str, result: Result<Value>| {
        let mut counts = counts.lock().unwrap();
        let count = counts.entry(what).or_default();
        match result {
            Ok(_) => count.0 += 1,
            Err(error) => {
                count.1 += 1;
                let known = matches!(error.code, ErrorCode::NotFound | ErrorCode::Cancelled | ErrorCode::Unsupported);
                *count.2.entry(if known { format!("{:?}", error.code) } else { format!("{:?} {}", error.code, error.message) }).or_default() += 1;
                if error.code == ErrorCode::Internal {
                    println!("INTERNAL {what}: {error} {:?}", error.details);
                }
            }
        }
    };
    let last = AtomicUsize::new(0);
    let begin = Instant::now();
    let (is_over, note, last, world) = (&is_over, &note, &last, &world);
    let ids = || -> (Vec<u32>, Vec<u32>, Vec<u32>) {
        world.host.read_project(world.id, |project| {
            let Ok(sounds) = project.parts.get::<Sounds>() else { return Ok(Default::default()) };
            let exist = ["/cs_main.bnk", "/cs_c3250.bnk", "/enus/cs_main.bnk", "/cs_smain.bnk"];
            let banks: Vec<u32> = sounds.files().banks.iter().filter(|bank| exist.contains(&bank.path.as_str())).map(|bank| bank.id).collect();
            let loaded: Vec<_> = (0..sounds.files().banks.len()).filter_map(|bank| sounds.loaded(bank).cloned()).collect();
            let of_sounds = loaded.iter().flat_map(|bank| (0..bank.sounds.len()).map(|i| bank.sound_id(i))).collect();
            let of_events = loaded.iter().flat_map(|bank| (0..bank.events.len()).map(|i| bank.event_id(i))).collect();
            Ok((banks, of_sounds, of_events))
        }).unwrap_or_default()
    };
    let ids = &ids;
    let export_folder = &world.folder.join("stress");
    thread::scope(|scope| {
        for seed in 0..12u64 {
            scope.spawn(move || {
                let mut state = seed * 7919 + 12345;
                let mut random = move |below: usize| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    (state >> 33) as usize % below.max(1)
                };
                while !is_over.load(Relaxed) {
                    let (banks, sounds, events) = ids();
                    let pick = |ids: &[u32], at: usize| ids.get(at % ids.len().max(1)).copied().unwrap_or(0);
                    let at = random(1000);
                    let (bank, sound, event) = (pick(&banks, at), pick(&sounds, at), pick(&events, at));
                    match random(24) {
                        0 | 1 | 2 | 3 => note("play", world.try_call("sound/play", json!(sound))),
                        4 => note("play-event", world.try_call("sound/play-event", json!(event))),
                        5 | 6 => note("stop", world.try_call("sound/stop", Value::Null)),
                        7 => note("pause", world.try_call("sound/pause", Value::Null)),
                        8 | 9 => note("seek", world.try_call("sound/seek", json!([0.0, 0.5, -1.0, 1e300, 0.001][random(5)]))),
                        10 => note("volume", world.try_call("sound/set-volume", json!([0.0, 0.5, -1.0, 1e30][random(4)]))),
                        11 => note("loop", world.try_call("sound/set-loop", json!(random(2) == 0))),
                        12 | 13 => note("load-bank", world.try_task("sound/load-bank", json!(bank))),
                        14 => note("search", world.try_task("sound/search", json!("806"))),
                        15 => note("play-number", world.try_task("sound/play-number", json!({ "number": 325008100 }))),
                        16 => note("revert", world.try_task("sound/revert", json!({ "history": HISTORY, "sound": sound }))),
                        17 => note("discard", world.try_call("sound/discard", json!({ "history": HISTORY, "sound": sound }))),
                        18 => note("undo", world.host.edit_project(world.id, |p| Ok(json!(if random(3) == 0 { p.redo(HISTORY) } else { p.undo(HISTORY) }?.is_some())))),
                        19 => note("save", SoundEditor.save(&world.cx(), SaveScope::All).map(|report| {
                            assert_eq!(report.failed, []);
                            Value::Null
                        })),
                        20 if random(40) == 0 => note("load again", SoundEditor.load(&world.cx()).map(|()| Value::Null)),
                        21 => {
                            let folder = export_folder.join(format!("{seed}"));
                            let args = json!({ "what": { "kind": "Bank", "bank": bank }, "format": if random(2) == 0 { "Wav" } else { "Wem" }, "folder": folder });
                            let task: Result<TaskId> = world.try_call("sound/export", args).map(|id| serde_json::from_value(id).unwrap());
                            if let Ok(task) = task {
                                if random(3) == 0 {
                                    let _ = world.host.shared.tasks().cancel(task);
                                }
                                note("export", world.host.shared.tasks().wait(task).and_then(|answer| {
                                    let report: Value = serde_json::from_str(&answer.into_json()?)?;
                                    if report["failed"] != 0 {
                                        return Err(AppError::new(ErrorCode::Io, report["firstError"].to_string()));
                                    }
                                    Ok(report)
                                }));
                            }
                        }
                        22 => note("info", world.try_task("sound/decoder-info", json!(sound))),
                        _ => note("overview", world.try_call("sound/overview", Value::Null)),
                    }
                    last.store(begin.elapsed().as_millis() as usize, Relaxed);
                }
            });
        }
        while begin.elapsed() < Duration::from_secs(seconds) {
            thread::sleep(Duration::from_millis(100));
            let since = (begin.elapsed().as_millis() as usize).saturating_sub(last.load(Relaxed));
            if since > 10_000 {
                println!("HANG: nothing ended for {since} ms");
                std::process::abort();
            }
        }
        // The project is closed while all of them go on
        thread::sleep(Duration::from_millis(5));
        world.host.close_project(world.id, |project| {
            SoundEditor.unload(project);
            Ok(())
        }).unwrap();
        println!("closed after {:?}", begin.elapsed());
        thread::sleep(Duration::from_millis(300));
        is_over.store(true, Relaxed);
    });
    println!("all ended after {:?}", begin.elapsed());
    for (what, (good, bad, codes)) in &*counts.lock().unwrap() {
        println!("  {what}: {good} ended well, {bad} not: {codes:?}");
    }
    let parts: Vec<_> = walk(export_folder).into_iter().filter(|name| name.ends_with(".part")).collect();
    println!("  parts of exports that stayed: {parts:?}");
    thread::sleep(Duration::from_millis(500));
    println!("  threads that are left: {}", fs::read_dir("/proc/self/task").unwrap().count());
    let children = fs::read_dir("/proc").unwrap().flatten().filter(|p| {
        fs::read_to_string(p.path().join("stat")).is_ok_and(|stat| {
            stat.rsplit(')').next().and_then(|rest| rest.split_whitespace().nth(1)) == Some(&std::process::id().to_string())
        })
    });
    println!("  children that are left: {}", children.count());
}

fn walk(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.path().is_dir() {
            true => found.extend(walk(&entry.path())),
            false => found.push(entry.path().display().to_string()),
        }
    }
    found
}

/// A player with the real vgmstream, that many threads use at once. Sounds of different lengths from two banks.
#[test]
#[ignore]
fn check_stress_real_decoder() {
    let decoder = Arc::new(backend::Vgmstream::at(std::env::var_os("VGMSTREAM_CLI").unwrap().into()));
    let changes = Arc::new(AtomicUsize::new(0));
    let told = changes.clone();
    let player = Player::new(decoder.clone(), Arc::new(backend::Silence), move || _ = told.fetch_add(1, Relaxed));
    let sources: Vec<Source> = (0..12u64).map(|bank| {
        let samples: Vec<i16> = (0..(bank as i64 % 4 * 100_000 + 3000)).map(|at| (at % 1000) as i16).collect();
        let data: &'static [u8] = fsb(&samples).leak();
        Source { key: SourceKey { stamp: 100 + bank, part: 0 }, ..source("/sound/bank.fsb #1", 1, data) }
    }).collect();
    let calls = AtomicUsize::new(0);
    let is_over = std::sync::atomic::AtomicBool::new(false);
    let (player_, sources_, calls_, over, decoder_) = (&player, &sources, &calls, &is_over, &decoder);
    let failed: Mutex<BTreeMap<String, usize>> = Mutex::default();
    let failed_ = &failed;
    thread::scope(|scope| {
        for seed in 0..6usize {
            scope.spawn(move || {
                let mut at = seed * 31 + 7;
                while !over.load(Relaxed) {
                    at = (at * 1103515245 + 12345) % (1 << 31);
                    match at / 65536 % 12 {
                        0..=4 => player_.play(at as u32, sources_[at / 1000 % sources_.len()].clone()),
                        5 => player_.stop(),
                        6 => player_.toggle(),
                        7 => player_.seek(at as f64 / 1e9),
                        8 => player_.set_looping(at % 2 == 0),
                        9 => {
                            // As an export does it
                            let source = &sources_[at / 1000 % sources_.len()];
                            let mut data = Vec::new();
                            let result = decoder_.decode(source).map_err(|e| e.to_string())
                                .and_then(|mut input| input.read_to_end(&mut data).map_err(|e| e.to_string()));
                            match result {
                                Err(error) => *failed_.lock().unwrap().entry(error).or_default() += 1,
                                Ok(_) => {
                                    let bank = source.key.stamp as usize - 100;
                                    let expected = 44 + 2 * (bank % 4 * 100_000 + 3000);
                                    if data.len() != expected {
                                        *failed_.lock().unwrap().entry(format!("NO ERROR, BUT {} OF {expected} BYTES", data.len())).or_default() += 1;
                                    }
                                }
                            }
                        }
                        _ => {
                            let info = player_.info();
                            assert!(info.position.is_finite() && info.position >= 0.0, "{info:?}");
                            if let Some(error) = info.error {
                                *failed_.lock().unwrap().entry(format!("player: {error} {:?}", error.details)).or_default() += 1;
                            }
                        }
                    }
                    calls_.fetch_add(1, Relaxed);
                    thread::sleep(Duration::from_micros((at / 7 % 3000) as u64));
                }
            });
        }
        thread::sleep(Duration::from_secs(25));
        over.store(true, Relaxed);
    });
    player.set_looping(false);
    player.play(1, sources[1].clone());
    until(|| player.info(), |info| info.state == PlayerState::Stopped);
    println!("{} calls, {} changes told, failures: {:?}", calls.load(Relaxed), changes.load(Relaxed), failed.lock().unwrap());
    drop((player, decoder));
    thread::sleep(Duration::from_millis(300));
    println!("threads that are left: {}", fs::read_dir("/proc/self/task").unwrap().count());
    println!("files that are left: {:?}", walk(&std::env::temp_dir().join("Smithbox/Sound")).iter().filter(|name| name.contains(&format!("/{}-", std::process::id()))).count());
}
