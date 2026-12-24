//! Compares with fixtures written by the C# library (tauri/parity).

mod cases;

use cases::{check_file, check_meshes};
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/recast").join(name)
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

/// Larger maps with the shapes of collision.
#[test]
fn maps() {
    check_file(&path("maps.jsonl"));
}

/// The last step by itself, with contours that the steps before it seldom or never make.
#[test]
fn meshes() {
    check_meshes(&path("meshes.jsonl"));
}
