use std::path::Path;

use chrono::{Datelike, Local, Timelike};
use ed_preview::composition::{is_composite, Characters};
use sb_contract::{AppError, InFile, Project, Registry, Result, TaskContext};
use sb_fbx::interchange::InterchangeMesh;
use sb_fbx::{export, FbxExportSettings, FbxTimestamp};
use sb_project::locators::models;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_resources::animation_data::{Model, ModelKind};
use serde::Deserialize;
use ts_rs::TS;

use super::interchange::{clip, rounded, skeleton};
use super::mesh::{meshes, MeshReport};
use super::{file_name, Handedness, Report};
use crate::bank::{opened, readable_clip, AnimationCharacter, Source};

pub(super) fn register(r: &mut Registry) {
    r.task("animation/fbx/export", |cx, args: Args| run(&cx, &args));
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ExportFbx")]
#[serde(rename_all = "camelCase")]
struct Args {
    clips: Vec<u32>,
    to: To,
    handedness: Handedness,
    /// Writes root motion, on a node above the skeleton.
    root_motion: bool,
    /// Writes the model of the character, too.
    mesh: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FbxExportTo")]
#[serde(tag = "kind")]
enum To {
    /// One file with a take for each clip.
    File { path: String },
    /// A file for each clip, by its name.
    Folder { path: String },
}

/// The meshes of the character and what there is to say about them.
#[derive(Default)]
struct Meshes {
    all: Vec<InterchangeMesh>,
    report: MeshReport,
    notes: Vec<String>,
}

/// The files with the models of a character: its own one, or the parts of a bare body for `c0000`. Its weapons follow a bone as a whole
/// and are left out.
fn model_files(project: &Project, character: &AnimationCharacter) -> Result<Vec<(String, Option<VfsPath>)>> {
    if character.kind != ModelKind::Character || !is_composite(&character.name) {
        return Ok(vec![(character.name.clone(), character.container.clone())]);
    }
    let model = project.parts.get::<ProjectModel>()?;
    let bare = Characters::of(project)?.of_row(-1, None);
    let worn = bare.parts.into_iter().filter(|part| part.container.is_none() && part.hand.is_none());
    Ok(worn.map(|part| (part.name.clone(), models::part(model, &part.name).container(model))).collect())
}

fn read_meshes(cx: &TaskContext, character: &AnimationCharacter) -> Result<Meshes> {
    let (source, files) = cx.read(|project| Ok((Source::of(project)?, model_files(project, character)?)))?;
    let mut found = Meshes::default();
    for (name, file) in files {
        let Some(file) = file else {
            found.notes.push(format!("{name}: no model file"));
            continue;
        };
        let Some(data) = source.files.fs().try_read(&file)? else {
            found.notes.push(format!("{name}: no model file"));
            continue;
        };
        match Model::read(character.format.game, data.to_vec(), &name, &character.format.options)? {
            Some(Model::Flver2(model)) => {
                found.all.extend(meshes(&model, &name, character.skeleton(), &mut found.report)?);
            }
            Some(Model::Flver0(_)) => {
                found.notes.push(format!("{name}: FLVER0 models (Demon's Souls) aren't exported yet"));
            }
            None => found.notes.push(format!("{name}: no model in {file}")),
        }
    }
    Ok(found)
}

fn with_extension(path: &str) -> String {
    match path.to_ascii_lowercase().ends_with(".fbx") {
        true => path.to_owned(),
        false => format!("{path}.fbx"),
    }
}

fn now() -> FbxTimestamp {
    let now = Local::now();
    FbxTimestamp {
        year: now.year(),
        month: now.month() as i32,
        day: now.day() as i32,
        hour: now.hour() as i32,
        minute: now.minute() as i32,
        second: now.second() as i32,
        // A leap second has more
        millisecond: (now.nanosecond() / 1_000_000).min(999) as i32,
    }
}

fn run(cx: &TaskContext, args: &Args) -> Result<Report> {
    let (character, sources) = cx.read(|project| {
        let open = opened(project)?;
        let sources = args.clips.iter().map(|clip| Ok((*clip, open.source(*clip)?.name.clone())));
        Ok((open.character.clone(), sources.collect::<Result<Vec<_>>>()?))
    })?;
    let words = character.format.words.clone();
    let of_all = |sources: &[(u32, String)]| match sources {
        [(_, name)] => name.clone(),
        _ => format!("{} clips", sources.len()),
    };
    let (To::File { path } | To::Folder { path }) = &args.to;
    let read = match args.mesh {
        true => read_meshes(cx, &character).map(Some),
        false => Ok(None),
    };
    let found = read.map_err(|error| {
        let message = words.format("ANIM_Fbx_Export_Failed", &[&of_all(&sources), path]);
        AppError { message, ..error.clone().with_details(error.to_string()) }
    })?;
    let bones = skeleton(character.skeleton());

    let write = |clips: &[(u32, String)], path: &str| -> Result<String> {
        let mut notes = Vec::new();
        let (mut data, mut unreadable) = (Vec::new(), 0);
        for (at, (id, name)) in clips.iter().enumerate() {
            cx.progress(at, clips.len())?;
            match readable_clip(cx, *id) {
                Ok(own) => data.push(clip(&own, character.skeleton(), name, &mut notes)),
                Err(error) if clips.len() == 1 => return Err(error),
                Err(_) => unreadable += 1,
            }
        }
        let settings = FbxExportSettings {
            handedness: args.handedness.into(),
            root_motion_node: args.root_motion,
            meshes: found.as_ref().map_or(&[], |found| &found.all),
            created: now(),
            ..FbxExportSettings::default()
        };
        let (document, made) = export(&bones, &data, &settings)?;
        std::fs::write(path, document.to_bytes()?).in_file(Path::new(path))?;

        let file = file_name(path);
        let mut text = vec![match &*data {
            [clip] => words.format(
                "ANIM_Fbx_Exported",
                &[
                    &clip.name,
                    &file,
                    &made.joints,
                    &made.animated_joints,
                    &made.frames,
                    &rounded(made.frame_rate, 2),
                    &made.curves,
                ],
            ),
            _ => words.format("ANIM_Fbx_Exported_Takes", &[&made.takes, &file, &made.joints, &made.curves]),
        }];
        if made.root_motion {
            text.push(words.get("ANIM_Fbx_Exported_Root_Motion").to_owned());
        }
        if made.float_tracks > 0 {
            text.push(words.format("ANIM_Fbx_Exported_Floats", &[&made.float_tracks]));
        }
        if let Some(Meshes { report, notes: own, .. }) = &found {
            text.push(match made.meshes {
                0 => words.get("ANIM_Fbx_Exported_No_Mesh").to_owned(),
                _ => words.format(
                    "ANIM_Fbx_Exported_Mesh",
                    &[
                        &made.meshes,
                        &made.mesh_vertices,
                        &made.mesh_triangles,
                        &made.clusters,
                        &rounded(f64::from(report.worst_gap * 1000.0), 1),
                    ],
                ),
            });
            if !report.strange_nodes.is_empty() {
                let names = report.strange_nodes.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
                text.push(words.format("ANIM_Fbx_Exported_Mesh_Nodes", &[&report.strange_nodes.len(), &names]));
            }
            notes.extend(own.iter().cloned());
        }
        if unreadable > 0 {
            text.push(words.format("ANIM_Fbx_Batch_Unreadable", &[&unreadable]));
        }
        let mut seen = std::collections::HashSet::new();
        notes.retain(|note| seen.insert(note.clone()));
        if !notes.is_empty() {
            text.push(notes.join("; "));
        }
        let text = text.join(" ");
        tracing::info!("{text} ({path})");
        Ok(text)
    };
    let failed = |clips: &[(u32, String)], path: &str, error: AppError| {
        let message = words.format("ANIM_Fbx_Export_Failed", &[&of_all(clips), &path]);
        AppError { message, ..error.clone().with_details(error.to_string()) }
    };

    match &args.to {
        To::File { path } => {
            let path = with_extension(path);
            let text = write(&sources, &path).map_err(|error| failed(&sources, &path, error))?;
            Ok(Report { text, warns: false })
        }
        To::Folder { path } => {
            let mut written = 0;
            for (at, source) in sources.iter().enumerate() {
                cx.progress(at, sources.len())?;
                let file = Path::new(path).join(format!("{}.fbx", source.1)).to_string_lossy().into_owned();
                match write(std::slice::from_ref(source), &file) {
                    Ok(_) => written += 1,
                    Err(error) => {
                        cx.check()?;
                        let error = failed(std::slice::from_ref(source), &file, error);
                        tracing::error!(details = error.details.as_deref(), "{}", error.message);
                    }
                }
            }
            let text = words.format("ANIM_Fbx_Batch_Done", &[&written, &sources.len(), path]);
            tracing::info!("{text}");
            Ok(Report { text, warns: written < sources.len() })
        }
    }
}
