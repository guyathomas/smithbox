//! Compares selecting and the undo rules with C# (tauri/parity-app, RendererUndoSelection.cs), and checks what is new here.

mod allocations;
mod boxes;
mod clicks;
mod history;
mod maps;
mod quirks;
mod selection;
mod sessions;
mod undo;
mod user;

use std::path::PathBuf;

use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde::de::DeserializeOwned;

fn fixture(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "undo_selection", name].iter().collect()
}

/// Reads a file with one value of JSON in each line.
fn lines(name: &str) -> Vec<String> {
    std::fs::read_to_string(fixture(name)).unwrap().lines().map(str::to_owned).collect()
}

fn read<T: DeserializeOwned>(line: &str) -> T {
    serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))
}

/// A camera with these matrices, which are all that `world_to_screen` needs.
fn camera_view(
    mode: usize,
    is_slicing: bool,
    rect: ViewportRect,
    view: [f32; 16],
    projection: [f32; 16],
) -> CameraView {
    let matrix = |v: [f32; 16]| {
        Matrix4x4::from_rows([0, 4, 8, 12].map(|row| Vector4::new(v[row], v[row + 1], v[row + 2], v[row + 3])))
    };
    let (view, projection) = (matrix(view), matrix(projection));
    CameraView {
        mode: ViewMode::ALL[mode],
        rect,
        position: Vector3::ZERO,
        forward: Vector3::UNIT_Z,
        view,
        drawn_view: view,
        projection,
        view_projection: view * projection,
        is_slicing,
    }
}
