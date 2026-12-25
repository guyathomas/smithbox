//! Decoding with vgmstream: `VgmstreamCli.cs`, `SoundSource.cs`, `WavHeader.cs`.
//!
//! Its program for the command line runs once for each sound. It reads files only, and tells formats by their extension, so
//! what is in a bank or archive is written to a file for it. What it decodes comes through a pipe, so that a long sound
//! starts to play at once.

use std::collections::VecDeque;
use std::fs;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::JoinHandle;

use parking_lot::Mutex;
use sb_contract::{AppError, ErrorCode, InFile, Result};
use sb_settings::Assets;
use serde::Serialize;
use ts_rs::TS;

use super::media_map::MediaKey;

/// A sound for the decoder.
#[derive(Clone)]
pub struct Source {
    /// For messages: `/sound/fdp_c1070.fsb #3`.
    pub name: String,
    /// What format the data has: `fsb` or `wem`.
    pub extension: &'static str,
    /// Its number in the file, from 1 on. 0 for a file that is one sound.
    pub number: u32,
    /// Sources with the same key have the same data.
    pub key: SourceKey,
    /// Which sound of the Wwise games it is.
    pub media: Option<MediaKey>,
    pub data: Arc<dyn SourceData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceKey {
    /// Of the bank that was read, or of the replacement.
    pub stamp: u64,
    pub part: u32,
}

/// Where the data of a sound comes from. Only asked for when the decoder has no file with it yet.
pub trait SourceData: Send + Sync {
    fn read(&self) -> Result<Arc<[u8]>>;
}

impl<F: Fn() -> Result<Arc<[u8]>> + Send + Sync> SourceData for F {
    fn read(&self) -> Result<Arc<[u8]>> {
        self()
    }
}

/// What the decoder says about a sound.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SoundInfo {
    pub sample_rate: i32,
    pub channels: i32,
    #[ts(type = "number")]
    pub samples: i64,
    pub seconds: f64,
    pub encoding: Option<String>,
    /// How it read the file.
    pub metadata: Option<String>,
    pub stream_name: Option<String>,
    pub stream_index: i32,
    pub stream_total: i32,
    #[ts(type = "number | null")]
    pub loop_start: Option<i64>,
    #[ts(type = "number | null")]
    pub loop_end: Option<i64>,
}

/// Makes samples from the games' formats. A service, so that tests can bring their own.
pub trait Decoder: Send + Sync {
    /// Fails when it can't decode anything, because its program isn't there.
    fn check(&self) -> Result<()>;

    /// Format and length, without decoding.
    fn info(&self, source: &Source) -> Result<SoundInfo>;

    /// Decodes a sound once, without its loop, to a WAV file with 16 bits for a sample. It is read while it is decoded.
    /// Dropping it ends that.
    fn decode(&self, source: &Source) -> Result<Box<dyn Read + Send>>;
}

/// vgmstream-cli, in the folder `vgmstream` beside the program.
pub struct Vgmstream {
    program: PathBuf,
    folder: PathBuf,
    /// The files written for it that may be needed again, the last used at the end. A bank is one file for all its sounds.
    files: Mutex<VecDeque<Arc<Slot>>>,
    /// How many files were written, for their names. One that isn't kept any more may still be read when the same source is
    /// written again.
    written: AtomicU64,
}

struct Slot {
    key: SourceKey,
    file: Mutex<Option<Arc<TempFile>>>,
}

/// Removed when nobody uses it any more.
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) {
            tracing::debug!("{} stays: {error}", self.0.display());
        }
    }
}

const KEPT_FILES: usize = 8;

impl Default for Vgmstream {
    fn default() -> Self {
        let program = if cfg!(windows) { "vgmstream-cli.exe" } else { "vgmstream-cli" };
        // Beside `Assets`, also in development
        Self::at(Assets::path("").parent().unwrap_or(Path::new("")).join("vgmstream").join(program))
    }
}

impl Vgmstream {
    pub fn at(program: PathBuf) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let own = format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join("Smithbox").join("Sound").join(own);
        Self { program, folder, files: Mutex::default(), written: AtomicU64::new(0) }
    }

    /// The file with the data of a source. It stays as long as somebody has it.
    fn file(&self, source: &Source) -> Result<Arc<TempFile>> {
        let slot = {
            let mut files = self.files.lock();
            let known = files.iter().position(|slot| slot.key == source.key).and_then(|index| files.remove(index));
            let slot = known.unwrap_or_else(|| Arc::new(Slot { key: source.key, file: Mutex::default() }));
            files.push_back(slot.clone());
            if files.len() > KEPT_FILES {
                files.pop_front();
            }
            slot
        };
        // Who needs the same one waits here, others don't
        let mut file = slot.file.lock();
        if let Some(file) = file.as_ref().filter(|file| file.0.is_file()) {
            return Ok(file.clone());
        }
        let data = source.data.read()?;
        fs::create_dir_all(&self.folder).in_file(&self.folder)?;
        let number = self.written.fetch_add(1, Relaxed);
        let written = Arc::new(TempFile(self.folder.join(format!("{number}.{}", source.extension))));
        fs::write(&written.0, &data).in_file(&written.0)?;
        Ok(file.insert(written).clone())
    }

    /// Runs it with these arguments. The name of a file from a game never gets among them.
    fn start(&self, options: &[&str], source: &Source) -> Result<Decoding> {
        self.check()?;
        let file = self.file(source)?;
        let mut command = Command::new(&self.program);
        command.args(options);
        if source.number > 0 {
            command.args(["-s", &source.number.to_string()]);
        }
        command.arg(&file.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(folder) = self.program.parent().filter(|folder| !folder.as_os_str().is_empty()) {
            command.current_dir(folder);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().in_file(&self.program)?;
        let (Some(output), Some(errors)) = (child.stdout.take(), child.stderr.take()) else {
            return Err(AppError::internal("vgmstream has no output"));
        };
        // On a thread of its own, or it would wait for someone to read them
        let errors = std::thread::spawn(move || read_errors(errors));
        let name = source.name.clone();
        Ok(Decoding {
            name,
            output: BufReader::with_capacity(64 * 1024, output),
            child,
            errors: Some(errors),
            _file: file,
        })
    }
}

impl Drop for Vgmstream {
    fn drop(&mut self) {
        self.files.lock().clear();
        // Not there if it wasn't used, and it stays when a sound is still being decoded
        let _ = fs::remove_dir(&self.folder);
    }
}

impl Decoder for Vgmstream {
    fn check(&self) -> Result<()> {
        if self.program.is_file() {
            return Ok(());
        }
        let program = self.program.display();
        Err(AppError::new(
            ErrorCode::NotFound,
            format!("vgmstream wasn't found at {program}, so sounds can't be played"),
        ))
    }

    fn info(&self, source: &Source) -> Result<SoundInfo> {
        let mut decoding = self.start(&["-m", "-I"], source)?;
        let mut output = Vec::new();
        decoding.read_to_end(&mut output).map_err(|error| unreadable(source, &error))?;
        // Other lines come before the JSON
        let start = output.iter().position(|byte| *byte == b'{');
        let info = start.and_then(|start| read_info(&output[start..]));
        info.ok_or_else(|| {
            let text = String::from_utf8_lossy(&output);
            unreadable(source, &io::Error::other(first_line(&text).unwrap_or("no output").to_owned()))
        })
    }

    fn decode(&self, source: &Source) -> Result<Box<dyn Read + Send>> {
        // Loops are ignored, and the WAV file goes to the pipe
        Ok(Box::new(self.start(&["-i", "-p"], source)?))
    }
}

fn unreadable(source: &Source, error: &io::Error) -> AppError {
    AppError::new(ErrorCode::Io, format!("vgmstream couldn't read {}: {error}", source.name))
}

/// The output of a decoder that runs. At its end it is an error when the decoder failed.
struct Decoding {
    name: String,
    output: BufReader<ChildStdout>,
    child: Child,
    errors: Option<JoinHandle<String>>,
    /// Must outlive the decoder: this field is dropped after `drop` waited for it.
    _file: Arc<TempFile>,
}

impl Read for Decoding {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.output.read(buffer)?;
        if count > 0 || buffer.is_empty() {
            return Ok(count);
        }
        let status = self.child.wait()?;
        let errors = self.errors.take().and_then(|errors| errors.join().ok()).unwrap_or_default();
        if status.success() {
            return Ok(0);
        }
        tracing::debug!("vgmstream ended with {status} for {}: {errors}", self.name);
        Err(io::Error::other(first_line(&errors).map_or_else(|| status.to_string(), str::to_owned)))
    }
}

impl Drop for Decoding {
    fn drop(&mut self) {
        // It may have ended by itself
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What is more than this is read, but not kept.
const MAX_ERRORS: u64 = 16 * 1024;

fn read_errors(mut errors: impl Read) -> String {
    let mut text = Vec::new();
    let _ = errors.by_ref().take(MAX_ERRORS).read_to_end(&mut text);
    let _ = io::copy(&mut errors, &mut io::sink());
    String::from_utf8_lossy(&text).into_owned()
}

fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

fn read_info(json: &[u8]) -> Option<SoundInfo> {
    let root = serde_json::Deserializer::from_slice(json).into_iter::<serde_json::Value>().next()?.ok()?;
    let part = |name: &str| root.get(name).filter(|value| value.is_object());
    let text = |value: &serde_json::Value, name: &str| value.get(name)?.as_str().map(str::to_owned);
    let number = |value: &serde_json::Value, name: &str| value.get(name)?.as_i64();
    let int = |value: &serde_json::Value, name: &str| number(value, name).and_then(|n| n.try_into().ok()).unwrap_or(0);

    let (stream, looping) = (part("streamInfo"), part("loopingInfo"));
    let sample_rate = int(&root, "sampleRate");
    let samples = number(&root, "numberOfSamples").unwrap_or(0);
    Some(SoundInfo {
        sample_rate,
        channels: int(&root, "channels"),
        samples,
        seconds: if sample_rate > 0 { samples as f64 / f64::from(sample_rate) } else { 0.0 },
        encoding: text(&root, "encoding"),
        metadata: text(&root, "metadataSource"),
        stream_name: stream.and_then(|stream| text(stream, "name")),
        stream_index: stream.map_or(0, |stream| int(stream, "index")),
        stream_total: stream.map_or(0, |stream| int(stream, "total")),
        loop_start: looping.and_then(|looping| number(looping, "start")),
        loop_end: looping.and_then(|looping| number(looping, "end")),
    })
}

/// The start of a WAV file, up to the samples.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WavHeader {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u16,
    /// Of the samples. vgmstream knows it before it decodes them.
    pub data_size: u32,
}

impl WavHeader {
    /// Reads up to the first sample. `None` when it isn't a WAV file.
    pub fn read(input: &mut impl Read) -> io::Result<Option<Self>> {
        let mut start = [0; 12];
        if !fill(input, &mut start)? || &start[..4] != b"RIFF" || &start[8..] != b"WAVE" {
            return Ok(None);
        }
        let mut header = Self::default();
        loop {
            let mut chunk = [0; 8];
            if !fill(input, &mut chunk)? {
                return Ok(None);
            }
            let [_, _, _, _, a, b, c, d] = chunk;
            let size = u32::from_le_bytes([a, b, c, d]);
            if chunk.starts_with(b"data") {
                header.data_size = size;
                return Ok((header.channels > 0 && header.sample_rate > 0).then_some(header));
            }
            let mut body = Vec::new();
            let padded = u64::from(size) + u64::from(size & 1);
            input.take(padded).read_to_end(&mut body)?;
            if body.len() as u64 != padded {
                return Ok(None);
            }
            if chunk.starts_with(b"fmt ") && body.len() >= 16 {
                header.channels = u16::from_le_bytes([body[2], body[3]]);
                header.sample_rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
                header.bits = u16::from_le_bytes([body[14], body[15]]);
            }
        }
    }
}

/// Whether there was enough.
fn fill(input: &mut impl Read, buffer: &mut [u8]) -> io::Result<bool> {
    match input.read_exact(buffer) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_of_a_wav_file() {
        let mut file =
            b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x80\xBB\0\0\0\xEE\x02\0\x04\0\x10\0LIST\x03\0\0\0abc\0"
                .to_vec();
        assert_eq!(WavHeader::read(&mut &file[..]).unwrap(), None);
        file.extend(b"data\x08\0\0\0\x01\0");
        let mut rest = &file[..];
        let header = WavHeader::read(&mut rest).unwrap().unwrap();
        assert_eq!(header, WavHeader { sample_rate: 48000, channels: 2, bits: 16, data_size: 8 });
        assert_eq!(rest, [1, 0]);

        assert_eq!(WavHeader::read(&mut &b"OggS and more than that"[..]).unwrap(), None);
        // A chunk that says it has gigabytes
        let long = b"RIFF\0\0\0\0WAVEfmt \xF0\xFF\xFF\xFF\x01\0";
        assert_eq!(WavHeader::read(&mut &long[..]).unwrap(), None);
    }

    #[test]
    fn what_vgmstream_says() {
        let json = r#"{ "version": "r2168", "sampleRate": 48000, "channels": 2, "channelLayout": null, "loopingInfo": { "start": 10,
            "end": 95990 }, "encoding": "MPEG Layer III Audio (MP3)", "metadataSource": "FMOD FSB4 header",
            "numberOfSamples": 96000, "streamInfo": { "index": 2, "name": "c107001001", "total": 9 } } trailing"#;
        let info = read_info(json.as_bytes()).unwrap();
        assert_eq!((info.sample_rate, info.channels, info.samples, info.seconds), (48000, 2, 96000, 2.0));
        assert_eq!((info.loop_start, info.loop_end), (Some(10), Some(95990)));
        assert_eq!((info.stream_index, info.stream_total, info.stream_name.as_deref()), (2, 9, Some("c107001001")));
        assert_eq!(read_info(b"{ \"sampleRate\": "), None);
    }
}
