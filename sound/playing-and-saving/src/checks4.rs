
// ---------------------------------------------------------------------------------------------------------------------

/// Several channels as Xbox IMA: 36 bytes for 64 samples of each channel.
fn ima(samples: &[i16], channels: usize) -> Vec<u8> {
    const STEPS: [i32; 89] = [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143,
        157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552,
        1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487,
        12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
    ];
    const INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
    let frames = samples.len() / channels;
    let mut out = Vec::new();
    let mut index = vec![0i32; channels];
    for block in 0..frames.div_ceil(64) {
        let at = |frame: usize, channel: usize| i32::from(samples[(block * 64 + frame).min(frames - 1) * channels + channel]);
        let mut coded = Vec::new();
        for channel in 0..channels {
            let mut value = at(0, channel);
            out.extend((value as i16).to_le_bytes());
            out.extend([index[channel] as u8, 0]);
            let mut nibbles = Vec::new();
            for frame in 1..=64 {
                let step = STEPS[index[channel] as usize];
                let mut difference = at(frame, channel) - value;
                let mut nibble = if difference < 0 { 8 } else { 0 };
                difference = difference.abs();
                let mut change = step >> 3;
                for (bit, part) in [(4, step), (2, step >> 1), (1, step >> 2)] {
                    if difference >= part {
                        nibble |= bit;
                        difference -= part;
                        change += part;
                    }
                }
                value = (value + if nibble & 8 != 0 { -change } else { change }).clamp(-32768, 32767);
                index[channel] = (index[channel] + INDEX[nibble & 7]).clamp(0, 88);
                nibbles.push(nibble as u8);
            }
            coded.push(nibbles);
        }
        // Four bytes of each channel in turn
        for group in 0..8 {
            for nibbles in &coded {
                nibbles[group * 8..group * 8 + 8].chunks(2).for_each(|pair| out.push(pair[0] | pair[1] << 4));
            }
        }
    }
    out
}

/// A PCM wem as Wwise writes it, with a loop.
fn wem(samples: &[i16], channels: u16, rate: u32, looping: Option<(u32, u32)>) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x18\0\0\0\xFE\xFF".to_vec();
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(channels) * 2).to_le_bytes());
    file.extend((channels * 2).to_le_bytes());
    file.extend([16, 0, 6, 0]);
    file.extend([0u8; 6]);
    if let Some((start, end)) = looping {
        file.extend(b"smpl");
        file.extend(60u32.to_le_bytes());
        file.extend([0; 28]);
        file.extend(1u32.to_le_bytes());
        file.extend([0; 4]);
        for value in [0, 0, start, end, 0, 0] {
            file.extend(value.to_le_bytes());
        }
    }
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    let size = file.len() as u32 - 8;
    file[4..8].copy_from_slice(&size.to_le_bytes());
    file
}

/// Plays to the end, and gives all samples and the format of the device.
fn hear_all(player: &Player, speaker: &Speaker) -> std::result::Result<(AudioFormat, Vec<i16>), String> {
    let info = until(|| player.info(), |info| info.state == PlayerState::Failed || info.state == PlayerState::Playing && info.decoded == info.duration);
    if let Some(error) = info.error {
        return Err(error.message);
    }
    until(|| speaker.is_open(), |open| *open);
    let format = speaker.open.lock().unwrap()[0].format;
    let frames = (info.duration * f64::from(format.rate)).round() as usize;
    let mut heard = Vec::new();
    let mut size = 1;
    while heard.len() < frames * format.channels {
        // Devices ask for as much as they like. The player ends the stream when all of it is heard
        let count = size.min(frames - heard.len() / format.channels);
        heard.extend(speaker.hear(count).into_iter().map(|sample| sample as i16));
        size = size * 5 % 4001 + 1;
    }
    Ok((format, heard))
}

/// Real decoding of what is made here: against what went in, and what vgmstream gives C# with the same arguments.
#[test]
#[ignore]
fn check_real_sounds() {
    let program = std::env::var_os("VGMSTREAM_CLI").unwrap();
    let folder = std::env::temp_dir().join("check-real");
    fs::create_dir_all(&folder).unwrap();
    let decoder = Arc::new(backend::Vgmstream::at(program.clone().into()));
    let wave = |frames: usize, channels: usize| -> Vec<i16> {
        let value = |frame: usize, channel: usize| ((frame as f64 * 0.03 * (channel + 1) as f64).sin() * 12000.0) as i16 + (frame % 7) as i16;
        (0..frames).flat_map(|frame| (0..channels).map(move |channel| value(frame, channel))).collect()
    };
    let mut cases: Vec<(String, &'static str, Vec<u8>, Vec<i16>, i32)> = Vec::new();
    // 0, 1 and a few frames, and lengths around the 65536 samples of a piece, and the 32 KB of a read
    for (channels, frames) in [(1, 1), (1, 37), (1, 16384), (1, 65536), (1, 65537), (2, 32768), (2, 40000), (6, 30000), (8, 24000), (1, 700_000)] {
        let samples = wave(frames, channels);
        let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        cases.push((format!("fsb pcm16 {channels} ch {frames}"), "fsb", fsb_with(2, channels as u64, frames as u64, &bytes, None), samples.clone(), 0));
        cases.push((format!("wem pcm16 {channels} ch {frames}"), "wem", wem(&samples, channels as u16, 44100, None), samples, 0));
    }
    let samples = wave(20000, 2);
    let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    cases.push(("fsb pcm16 with a loop".into(), "fsb", fsb_with(2, 2, 20000, &bytes, Some((5000, 14999))), samples.clone(), 0));
    cases.push(("wem pcm16 with a loop".into(), "wem", wem(&samples, 2, 48000, Some((5000, 14999))), samples.clone(), 0));
    let floats: Vec<u8> = samples.iter().flat_map(|sample| (f32::from(*sample) / 32768.0).to_le_bytes()).collect();
    cases.push(("fsb float".into(), "fsb", fsb_with(5, 2, 20000, &floats, None), samples.clone(), 1));
    let bytes8: Vec<u8> = samples.iter().map(|sample| ((sample >> 8) + 128) as u8).collect();
    cases.push(("fsb pcm8".into(), "fsb", fsb_with(1, 2, 20000, &bytes8, None), samples.clone(), 256));
    let bytes24: Vec<u8> = samples.iter().flat_map(|sample| [0, sample.to_le_bytes()[0], sample.to_le_bytes()[1]]).collect();
    cases.push(("fsb pcm24".into(), "fsb", fsb_with(3, 2, 20000, &bytes24, None), samples.clone(), 1));
    let bytes32: Vec<u8> = samples.iter().flat_map(|sample| (i32::from(*sample) << 16).to_le_bytes()).collect();
    cases.push(("fsb pcm32".into(), "fsb", fsb_with(4, 2, 20000, &bytes32, None), samples.clone(), 1));
    for channels in [1, 2] {
        let samples = wave(64 * 700, channels);
        cases.push((format!("fsb ima {channels} ch"), "fsb", fsb_with(7, channels as u64, 64 * 700, &ima(&samples, channels), None), samples.clone(), 900));
        cases.push((format!("fsb ima {channels} ch with a loop"), "fsb", fsb_with(7, channels as u64, 64 * 700, &ima(&samples, channels), Some((640, 6399))), samples, 900));
    }

    for (number, (name, extension, data, expected, tolerance)) in cases.into_iter().enumerate() {
        let file = folder.join(format!("{number}.{extension}"));
        fs::write(&file, &data).unwrap();
        // As C#: SoundPlayer reads the pipe, SoundExport lets vgmstream write a file
        let raw = std::process::Command::new(&program).args(["-i", "-p"]).arg(&file).output().unwrap();
        let written = folder.join("out.wav");
        let _ = fs::remove_file(&written);
        std::process::Command::new(&program).args(["-i", "-o"]).arg(&written).arg(&file).output().unwrap();
        let written = fs::read(&written).unwrap_or_default();

        let data: &'static [u8] = data.leak();
        let source = Source { extension, key: SourceKey { stamp: 1000 + number as u64, part: 0 }, ..source(&name, 0, data) };
        let speaker = Arc::new(Speaker::default());
        let player = Player::new(decoder.clone(), speaker.clone(), || {});
        player.play(1, source.clone());
        let mut exported = Vec::new();
        let result = decoder.decode(&source).unwrap().read_to_end(&mut exported);
        match hear_all(&player, &speaker) {
            Err(error) => println!("{name}: {error}; vgmstream itself: {}", String::from_utf8_lossy(&raw.stderr).lines().next().unwrap_or("")),
            Ok((format, heard)) => {
                let start = raw.stdout.windows(4).position(|w| w == b"data").unwrap() + 8;
                let of_cs: Vec<i16> = raw.stdout[start..].as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                let count = heard.len().min(expected.len());
                let error = (if name.contains("ima") { 500.min(count) } else { 0 }..count).map(|i| (i32::from(heard[i]) - i32::from(expected[i])).abs()).max().unwrap_or(0);
                println!("{name}: {} Hz {} ch, {} samples (in: {}), as C# plays it: {}, largest error {error}{}, export as C#'s: {}{}",
                    format.rate, format.channels, heard.len(), expected.len(), heard == of_cs,
                    if error > tolerance { " TOO MUCH" } else { "" }, exported == written && result.is_ok(),
                    if exported != written { format!(" ({} and {} bytes)", exported.len(), written.len()) } else { String::new() });
            }
        }
    }
}
