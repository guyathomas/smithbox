//! Compares with fixtures written by the C# library (tauri/parity).

mod cases;

use cases::check_file;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

#[test]
fn shapes() {
    check_file(&path("shapes.jsonl"));
}

#[test]
fn random() {
    check_file(&path("random.jsonl"));
}

/// Settings and points that no game file should have: not a number, far away,
/// negative, zero. The library returns or fails, and so must we.
#[test]
fn odd() {
    check_file(&path("odd.jsonl"));
}
