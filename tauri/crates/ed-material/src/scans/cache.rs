//! What both scans have in common: reading many files, and keeping what was found in the project's folder.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{DateTime, SecondsFormat, Utc};
use rayon::prelude::*;
use sb_contract::{AppError, Result, TaskContext};
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::json::{self, Encoder};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer};

/// Goes through `all` files with all processors but one, as this can take a minute. `read` gets the index of a file.
pub fn scan_files<T: Send>(cx: &TaskContext, all: usize, read: impl Fn(usize) -> T + Sync) -> Result<Vec<T>> {
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().saturating_sub(1).max(1));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    let pool = pool.map_err(|error| AppError::internal(error.to_string()))?;
    let done = AtomicUsize::new(0);
    pool.install(|| {
        let files = (0..all).into_par_iter().map(|index| {
            cx.check()?;
            let found = read(index);
            cx.progress(done.fetch_add(1, Ordering::Relaxed) + 1, all)?;
            Ok(found)
        });
        files.collect()
    })
}

fn path_of(name: &str) -> Result<VfsPath> {
    VfsPath::new(&format!("/.smithbox/Project/Material/{name}"))
}

/// `None` when nothing was kept.
pub fn read_cache<T: DeserializeOwned>(files: &ProjectFiles, name: &str) -> Result<Option<T>> {
    let Some(data) = files.project().try_read(&path_of(name)?)? else { return Ok(None) };
    json::from_str(&json::decode(&data)).map_err(|error| AppError::invalid(error.to_string()))
}

pub fn write_cache(files: &ProjectFiles, name: &str, text: &str) -> Result<()> {
    files.write(&path_of(name)?, text.as_bytes(), &WriteOptions::NO_COPIES)
}

/// A text in JSON as .NET writes it.
pub fn quoted(text: &str) -> Result<String> {
    json::to_string(text, Encoder::Default).map_err(|error| AppError::internal(error.to_string()))
}

/// A time as `JsonSerializer` writes it: parts of 100 ns, without zeros at the end.
pub fn time_text(time: DateTime<Utc>) -> String {
    let text = time.to_rfc3339_opts(SecondsFormat::Nanos, true);
    // The last two digits of "….123456789Z" are less than .NET counts
    let exact = text.strip_suffix('Z').map_or(text.as_str(), |text| &text[..text.len() - 2]);
    format!("{}Z", exact.trim_end_matches('0').trim_end_matches('.'))
}

/// For the field of a time in a file.
pub fn read_time<'de, D: Deserializer<'de>>(from: D) -> std::result::Result<DateTime<Utc>, D::Error> {
    let text = String::deserialize(from)?;
    DateTime::parse_from_rfc3339(&text).map(|time| time.to_utc()).map_err(D::Error::custom)
}

/// The time that a file keeps, which is a little before the moment it was made.
pub fn now() -> DateTime<Utc> {
    let now = Utc::now();
    now - chrono::TimeDelta::nanoseconds(i64::from(now.timestamp_subsec_nanos() % 100))
}

/// Whether a file in a folder was written after a time. `is_meant` gets its whole path in lower case. What can't be read is
/// no reason to distrust a scan.
pub fn has_newer(folder: &Path, time: DateTime<Utc>, is_meant: impl Fn(&str) -> bool) -> bool {
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if is_meant(&entry.path().to_string_lossy().to_lowercase()) {
                let written = entry.metadata().and_then(|data| data.modified());
                if written.is_ok_and(|written| DateTime::<Utc>::from(written) > time) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_as_dotnet_does() {
        let text = |nanos| time_text(DateTime::from_timestamp(1_700_000_000, nanos).unwrap());
        assert_eq!(text(0), "2023-11-14T22:13:20Z");
        assert_eq!(text(120_000_000), "2023-11-14T22:13:20.12Z");
        assert_eq!(text(123_456_700), "2023-11-14T22:13:20.1234567Z");
    }
}
