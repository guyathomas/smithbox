
// ---------------------------------------------------------------------------------------------------------------------

/// Two uses of one file, with eight others between them: the second writes it again, and the end of the first deletes it.
#[cfg(unix)]
#[test]
#[ignore]
fn check_files_of_the_decoder() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join("check-files");
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("vgmstream-cli");
    // Reads its file a second after it began, as one that waits for the processor or a virus scanner
    fs::write(&program, "#!/bin/sh\nfor file; do :; done\necho started\nsleep 1\ncat \"$file\"\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let decoder = backend::Vgmstream::at(program);
    let of = |stamp: u64| Source { key: SourceKey { stamp, part: 0 }, ..source("bank", 0, b"the bank") };
    let first = decoder.decode(&of(1)).unwrap();
    let others: Vec<_> = (2..10).map(|stamp| decoder.decode(&of(stamp)).unwrap()).collect();
    let mut second = decoder.decode(&of(1)).unwrap();
    // The first sound is stopped
    drop(first);
    let mut data = String::new();
    let result = second.read_to_string(&mut data);
    println!("the second one gets {data:?}, {result:?}");
    drop(others);
}

/// What `sound/stop` does to a `sound/play-number` that is under way, and which of two of them wins.
#[test]
#[ignore]
fn check_stop_while_a_number_loads() {
    let (world, _) = elden_ring_world();
    let start = |args: Value| -> TaskId { serde_json::from_value(world.call("sound/play-number", args)).unwrap() };
    let task = start(json!({ "number": 325008100 }));
    thread::sleep(Duration::from_millis(1));
    // The user presses the button again, which is a stop
    let info = world.call("sound/stop", Value::Null);
    let result = world.host.shared.tasks().wait(task).map(|_| ());
    thread::sleep(Duration::from_millis(100));
    println!("after stop: {}, the task gave {result:?}, and then the player is {:?}", info["state"], world.player().state);
}

/// Who follows the document of a bank hears of its save?
#[test]
#[ignore]
fn check_events_of_a_save() {
    let (world, _) = elden_ring_world();
    let bank = DocId(world.bank(MAIN));
    world.load(MAIN);
    let told = |what: &str| {
        let events = std::mem::take(&mut *world.events.lock().unwrap());
        let changes = events.iter().filter_map(|event| match event {
            sb_contract::Event::DocChanged(change) => Some(change),
            _ => None,
        });
        let changes: Vec<_> = changes.collect();
        let of_bank = changes.iter().filter(|change| change.docs.contains(&bank)).count();
        println!("{what}: {} doc-changed, {of_bank} of them name the document of the bank", changes.len());
    };
    told("until it is read");
    world.revert(MAIN, 15243803);
    told("a sound of it is replaced");
    world.save();
    told("it is saved");
    println!("its state is {:?}", world.read(|_, sounds| matches!(sounds.state(sounds.find_bank(bank.0).unwrap()), BankState::NotLoaded)));
}

/// An edit that is made while a save writes.
#[test]
#[ignore]
fn check_undo_of_an_edit_during_a_save() {
    let mut kept = 0;
    let mut lost = 0;
    for _ in 0..40 {
        let (world, _) = elden_ring_world();
        let other = world.sound(BOSS, 1003515668);
        world.revert(MAIN, 15243803);
        world.task("sound/find-edited-banks", Value::Null);
        let world = &world;
        thread::scope(|scope| {
            let saving = scope.spawn(|| world.save());
            // As soon as the save has taken what it writes
            until(|| world.host.read_project(world.id, |project| Ok(project.is_saving())).unwrap(), |is_saving| *is_saving || saving.is_finished());
            let _ = world.try_task("sound/revert", json!({ "history": HISTORY, "sound": other }));
            assert_eq!(saving.join().unwrap().failed, []);
        });
        let edits = world.read(|_, sounds| sounds.edit_count());
        if edits == 1 {
            match world.edit(|project| project.undo(HISTORY)).is_some() {
                true => kept += 1,
                false => lost += 1,
            }
        }
    }
    println!("an edit during a save stayed {} times: it could be undone {kept} times, and not {lost} times", kept + lost);
}

/// Two exports of the same bank at once.
#[test]
#[ignore]
fn check_two_exports_at_once() {
    let mut failed = 0;
    let mut first = None;
    for _ in 0..30 {
        let (world, _) = elden_ring_world();
        let bank = world.bank(MAIN);
        world.load(MAIN);
        let folder = world.folder.join("out");
        let args = json!({ "what": { "kind": "Bank", "bank": bank }, "format": "Wav", "folder": folder });
        let start = || -> TaskId { serde_json::from_value(world.call("sound/export", args.clone())).unwrap() };
        for task in [start(), start()] {
            let report: Value = serde_json::from_str(&world.host.shared.tasks().wait(task).unwrap().into_json().unwrap()).unwrap();
            if report["failed"] != 0 {
                failed += 1;
                first.get_or_insert(report["firstError"].clone());
            }
        }
    }
    println!("{failed} of 60 exports had sounds that failed: {first:?}");
}

/// A sound that never comes: does the thread and the process of the decoder end?
#[cfg(unix)]
#[test]
#[ignore]
fn check_a_decoder_that_says_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join("check-silent");
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("vgmstream-cli");
    fs::write(&program, "#!/bin/sh\necho $$ >> ids\nexec sleep 15\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let decoder = backend::Vgmstream::at(program);
    let player = Player::new(Arc::new(decoder), Arc::new(Speaker::default()), || {});
    for number in 0..5 {
        player.play(number, source("silent", number, b"x"));
        thread::sleep(Duration::from_millis(100));
    }
    player.stop();
    drop(player);
    thread::sleep(Duration::from_secs(3));
    let ids = fs::read_to_string(folder.join("ids")).unwrap();
    let alive = ids.lines().filter(|id| Path::new("/proc").join(id).exists()).count();
    println!("3 s after the player was dropped, {alive} of {} decoders run", ids.lines().count());
    fs::remove_file(folder.join("ids")).unwrap();
}

/// Files that stay when the program ends while something plays. Runs itself once more, for a program that exits.
#[test]
#[ignore]
fn check_files_after_the_end() {
    let sound = std::env::temp_dir().join("Smithbox/Sound");
    if std::env::var_os("CHECK_EXIT").is_some() {
        let (world, _) = elden_ring_world();
        let decoder = Arc::new(backend::Vgmstream::at(std::env::var_os("VGMSTREAM_CLI").unwrap().into()));
        world.host.shared.provide::<dyn Decoder>(decoder);
        world.host.shared.provide::<dyn AudioOutput>(Arc::new(backend::Silence));
        SoundEditor.load(&world.cx()).unwrap();
        // Ten seconds of a sound with 16 bits for a sample, as a bank of its own would be too much here
        let player = world.read(|_, sounds| sounds.player().clone());
        player.play(1, long_fsb());
        until(|| player.info(), |info| info.state == PlayerState::Playing);
        drop(player);
        // As app/exit: the projects are closed, then the program ends
        world.host.close_project(world.id, |project| { SoundEditor.unload(project); Ok(()) }).unwrap();
        std::process::exit(0);
    }
    let count = || fs::read_dir(&sound).map_or(0, |files| files.count());
    let before = count();
    for _ in 0..10 {
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        again.args(["--exact", "check_files_after_the_end", "--include-ignored"]).env("CHECK_EXIT", "1");
        again.output().unwrap();
    }
    println!("after ten ends of a program that played a sound, {} folders are left", count() - before);
    let mut size = 0;
    for folder in fs::read_dir(&sound).into_iter().flatten() {
        size += fs::read_dir(folder.unwrap().path()).into_iter().flatten().map(|file| file.unwrap().metadata().unwrap().len()).sum::<u64>();
    }
    println!("with {size} bytes");
}

/// An FSB5 file with one mono sound of 16 bits for a sample.
fn fsb(samples: &[i16]) -> Vec<u8> {
    fsb_with(2, 1, samples.len() as u64, &samples.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<_>>(), None)
}

/// `codec`: 1 is PCM8, 2 PCM16, 3 PCM24, 4 PCM32, 5 PCMFLOAT, 7 IMAADPCM.
fn fsb_with(codec: u32, channels: u64, frames: u64, data: &[u8], looping: Option<(u32, u32)>) -> Vec<u8> {
    let mut header = Vec::new();
    // more chunks, rate 48000, channels, offset, frames
    let channel_bits = match channels { 1 => 0u64, 2 => 1, 6 => 2, 8 => 3, _ => panic!() };
    header.extend((u64::from(looping.is_some()) | 9 << 1 | channel_bits << 5 | frames << 34).to_le_bytes());
    if let Some((start, end)) = looping {
        header.extend((8u32 << 1 | 3 << 25).to_le_bytes());
        header.extend(start.to_le_bytes());
        header.extend(end.to_le_bytes());
    }
    let mut fsb = b"FSB5".to_vec();
    let mut data = data.to_vec();
    while data.len() % 32 != 0 {
        data.push(0);
    }
    while (60 + header.len()) % 16 != 0 && looping.is_some() {
        header.extend([0; 4]);
        if header.len() > 64 { break }
    }
    for value in [1, 1, header.len() as u32, 0, data.len() as u32, codec] {
        fsb.extend(value.to_le_bytes());
    }
    fsb.extend([0; 32]);
    fsb.extend(header);
    fsb.extend(data);
    fsb
}

fn long_fsb() -> Source {
    let samples: Vec<i16> = (0..480_000).map(|at| (at % 1000) as i16).collect();
    let data: &'static [u8] = fsb(&samples).leak();
    source("/sound/long.fsb #1", 1, data)
}
