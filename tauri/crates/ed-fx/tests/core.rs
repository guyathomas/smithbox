//! The bank of effects, compared with the C# app: `tests/fixtures/core` is made by
//! `parity-app/Generators/VisualFxCore.cs`.

#[path = "core/binders.rs"]
mod binders;
#[path = "core/import.rs"]
mod import;
#[path = "core/links.rs"]
mod links;
#[path = "core/loading.rs"]
mod loading;
#[path = "core/projects.rs"]
mod projects;
#[path = "core/races.rs"]
mod races;
#[path = "core/saving.rs"]
mod saving;
#[path = "core/undo.rs"]
mod undo;
#[path = "core/world.rs"]
mod world;
