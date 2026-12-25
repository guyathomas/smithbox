//! The keys of a camera, and clips recorded in the Map Editor as keys (`CutscenePropertiesView.cs`, `CameraClipStore`).

use std::path::PathBuf;
use std::sync::Arc;

use sb_anim::ClipFormat;
use sb_contract::{Action, AppError, Changes, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow};
use sb_contract::{Registry, Result, Target, TaskContext, Widget};
use sb_core::props::format;
use sb_edit::Edit;
use sb_io::Vector3;
use sb_project::project_model::ProjectModel;
use sb_settings::settings::AppData;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::props::values::{edited, number, Part};
use super::scene::{Camera, Scene};
use super::views::{changes, CutsceneViews, OfView};
use super::{no_cut, words};
use crate::core::bank::{self, CutsceneBank};
use crate::core::camera::{
    file_fov, import, Axes, CameraClip, CameraKey, CameraKeys, CameraMode, Interpolation, Placing,
};
use crate::core::placement::root_of;

/// The values of a key. The object is the resource of its camera, and a path begins with the frame: `12/Position`.
pub(super) const KEY: &str = "cutscene/camera-key";

pub(super) fn register(r: &mut Registry) {
    r.provider(KEY, Arc::new(KeyProvider));
    r.query("cutscene/camera", camera);
    r.edit("cutscene/camera/mode", set_mode);
    r.edit("cutscene/camera/format", |project, args: SetFormat| {
        let format = args.format.into();
        edit_keys(project, args.view, args.camera, "CUTSCENE_Camera_Format", |keys, _, _| {
            keys.format = format;
            Ok(None)
        })
    });
    r.edit("cutscene/camera/convert", convert);
    r.edit("cutscene/camera/keys/add", add);
    r.edit("cutscene/camera/keys/delete", delete);
    r.edit("cutscene/camera/keys/move", move_key);
    r.edit("cutscene/camera/keys/curve", |project, args: SetCurve| {
        edit_keys(project, args.view, args.camera, "CUTSCENE_Keys_Interpolation", |keys, _, _| {
            change_key(keys, args.frame, |key| key.interpolation = args.curve.into())?;
            Ok(Some(args.frame))
        })
    });
    r.task("cutscene/camera/clips", |cx, (): ()| clips(&cx));
    r.task("cutscene/camera/clips/apply", |cx, args: ApplyClip| apply_clip(&cx, args));
}

macro_rules! mirror {
    ($(#[$doc:meta])* $name:ident as $title:literal = $other:ident { $($variant:ident)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
        #[ts(rename = $title)]
        pub enum $name { $($variant),* }

        impl From<$other> for $name {
            fn from(other: $other) -> Self {
                match other { $($other::$variant => Self::$variant),* }
            }
        }

        impl From<$name> for $other {
            fn from(this: $name) -> Self {
                match this { $($name::$variant => Self::$variant),* }
            }
        }
    };
}

mirror! {
    /// How the keys of a camera make its motion.
    Mode as "CameraKeysMode" = CameraMode { Vanilla Offset Keyed }
}
mirror! {
    /// What a save writes the clip as.
    Format as "CameraClipFormat" = ClipFormat { Auto Spline Interleaved }
}
mirror! {
    /// How a key goes over into the next one.
    Curve as "CameraKeyCurve" = Interpolation { Smooth Linear Hold }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SetCameraMode")]
pub struct SetMode {
    pub view: u32,
    /// The id of its resource, here and below.
    pub camera: u32,
    pub mode: Mode,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SetCameraFormat")]
pub struct SetFormat {
    pub view: u32,
    pub camera: u32,
    pub format: Format,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ConvertCamera")]
pub struct Convert {
    pub view: u32,
    pub camera: u32,
    /// The frames from one key to the next.
    pub every: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "CameraKeyAt")]
pub struct KeyAt {
    pub view: u32,
    pub camera: u32,
    pub frame: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MoveCameraKey")]
pub struct MoveKey {
    pub view: u32,
    pub camera: u32,
    pub frame: i32,
    pub to: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SetCameraCurve")]
pub struct SetCurve {
    pub view: u32,
    pub camera: u32,
    pub frame: i32,
    pub curve: Curve,
}

/// The camera whose event a view has selected.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutsceneCamera {
    /// The id of its resource.
    pub camera: u32,
    pub name: String,
    /// None when it has no clip in the Havok file, or that isn't read.
    pub clip: Option<CameraMotion>,
    pub mode: Mode,
    pub format: Format,
    pub keys: Vec<CameraKeyRow>,
    /// The frame of the selected key.
    pub key: Option<i32>,
    /// The game has no such cutscene, so keys can only be added to what the project's file has.
    pub lacks_vanilla: bool,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CameraMotion {
    pub is_spline: bool,
    pub frames: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct CameraKeyRow {
    pub frame: i32,
    pub position: (f32, f32, f32),
    /// In degrees, as the field of view.
    pub rotation: (f32, f32, f32),
    pub fov: f32,
    pub curve: Curve,
}

fn camera(project: &Project, args: OfView) -> Result<Option<CutsceneCamera>> {
    let Some((shown, scene)) = Scene::of_view(project, args.view)? else { return Ok(None) };
    let resource = shown.event().and_then(|event| shown.content.resource_of(event));
    let Some(camera) = resource.and_then(|resource| scene.camera(resource.id)) else { return Ok(None) };
    let clip = camera.track.and_then(|track| track.clip.as_ref()).filter(|_| camera.key_id.is_some());
    let row = |key: &CameraKey| CameraKeyRow {
        frame: key.frame,
        position: super::overview::parts(key.values.position),
        rotation: super::overview::parts(key.values.rotation),
        fov: key.values.fov,
        curve: key.interpolation.into(),
    };
    let keys = camera.keys.map(|keys| keys.as_ref().clone()).unwrap_or_default();
    Ok(Some(CutsceneCamera {
        camera: camera.resource.id,
        name: camera.resource.data.name.clone(),
        clip: clip.map(|clip| CameraMotion { is_spline: clip.is_spline(), frames: clip.frame_count }),
        mode: keys.mode.into(),
        format: keys.format.into(),
        keys: keys.keys().iter().map(row).collect(),
        key: shown.key(),
        lacks_vanilla: !shown.cutscene.in_game,
        docs: vec![shown.cutscene.doc],
        version: project.version(),
    }))
}

/// The last frame of a camera's clip.
fn last_frame(camera: &Camera) -> Option<i32> {
    camera.track?.clip.as_ref().map(|clip| i32::try_from(clip.frame_count).unwrap_or(i32::MAX).max(1) - 1)
}

/// Changes the keys of a camera and selects the key at the frame that `change` gives, or none.
fn edit_keys(
    project: &mut Project,
    view: u32,
    camera: u32,
    name: &str,
    change: impl FnOnce(&mut CameraKeys, &Camera, &Scene) -> Result<Option<i32>>,
) -> Result<Option<Changes>> {
    // What is worked out from the camera isn't from a value that a drag only shows
    project.take_back()?;
    let (doc, key, keys, selected) = {
        let (shown, scene) = Scene::of_view(project, view)?.ok_or_else(no_cut)?;
        let camera = scene.camera(camera).ok_or_else(no_camera)?;
        let key = camera.key_id.clone().ok_or_else(no_camera)?;
        let mut keys = camera.keys.map(|keys| keys.as_ref().clone()).unwrap_or_default();
        let selected = change(&mut keys, camera, &scene)?;
        (shown.cutscene.doc, key, keys, selected)
    };
    let edited = bank::edit(project, view, doc, name, |content, _| {
        Arc::make_mut(&mut content.cameras).set(&key, Some(Arc::new(keys)));
        Ok(())
    })?;
    CutsceneViews::change(project, view, sb_contract::event::ViewChange::Selection, |view| view.select_key(selected))?;
    Ok(changes(edited))
}

fn no_camera() -> AppError {
    AppError::not_found("The cut has no such camera any more")
}

fn change_key(keys: &mut CameraKeys, frame: i32, change: impl FnOnce(&mut CameraKey)) -> Result<()> {
    let mut all = keys.keys().to_vec();
    let place = all.iter().position(|key| key.frame == frame);
    let mut key = all.remove(place.ok_or_else(|| AppError::not_found("The key isn't there any more"))?);
    change(&mut key);
    // Last, so that it counts when there is another one at its new frame
    all.push(key);
    keys.set_keys(all);
    Ok(())
}

fn set_mode(project: &mut Project, args: SetMode) -> Result<Option<Changes>> {
    edit_keys(project, args.view, args.camera, "CUTSCENE_Keys_Mode", |keys, _, _| {
        let mode = CameraMode::from(args.mode);
        // The keys of one mode mean nothing in the other
        if keys.mode != mode && keys.applies() && mode != CameraMode::Vanilla {
            keys.set_keys(Vec::new());
        }
        keys.mode = mode;
        Ok(None)
    })
}

/// Makes keys of how the camera moves now.
fn convert(project: &mut Project, args: Convert) -> Result<Option<Changes>> {
    let axes = Axes::from_settings(&project.shared.get());
    edit_keys(project, args.view, args.camera, "CUTSCENE_Keys_Convert", |keys, camera, _| {
        let last = last_frame(camera).ok_or_else(no_camera)?;
        let mut new = CameraKeys::new(CameraMode::Keyed, keys.format, Vec::new());
        let mut list: Vec<CameraKey> = Vec::new();
        let mut frame = 0;
        loop {
            let pose = camera.pose(frame as f32, &axes).ok_or_else(no_camera)?;
            let base = camera.base_pose(frame as f32).unwrap_or(pose);
            list.push(new.key_for(frame, pose, base, list.last(), &axes));
            if frame >= last {
                break;
            }
            frame = frame.saturating_add(args.every.clamp(1, 1000)).min(last);
        }
        new.set_keys(list);
        *keys = new;
        Ok(None)
    })
}

/// A key where the camera is at the frame.
fn add(project: &mut Project, args: KeyAt) -> Result<Option<Changes>> {
    let axes = Axes::from_settings(&project.shared.get());
    edit_keys(project, args.view, args.camera, "CUTSCENE_Keys_Add", |keys, camera, _| {
        if !keys.applies() {
            return Err(AppError::refused("The camera plays the game's motion"));
        }
        let frame = args.frame.clamp(0, last_frame(camera).ok_or_else(no_camera)?);
        let pose = camera.pose(frame as f32, &axes).ok_or_else(no_camera)?;
        let base = camera.base_pose(frame as f32).unwrap_or(pose);
        let key = keys.key_for(frame, pose, base, keys.nearest(frame), &axes);
        let mut all = keys.keys().to_vec();
        all.push(key);
        keys.set_keys(all);
        Ok(Some(frame))
    })
}

fn delete(project: &mut Project, args: KeyAt) -> Result<Option<Changes>> {
    edit_keys(project, args.view, args.camera, "CUTSCENE_Keys_Delete", |keys, _, _| {
        let mut all = keys.keys().to_vec();
        let place = all.iter().position(|key| key.frame == args.frame);
        let place = place.ok_or_else(|| AppError::not_found("The key isn't there any more"))?;
        all.remove(place);
        let next = all.get(place).or(all.last()).map(|key| key.frame);
        keys.set_keys(all);
        Ok(next)
    })
}

/// A key that is already there is replaced.
fn move_key(project: &mut Project, args: MoveKey) -> Result<Option<Changes>> {
    edit_keys(project, args.view, args.camera, "CUTSCENE_Keys_Frame", |keys, camera, _| {
        let to = args.to.clamp(0, last_frame(camera).unwrap_or(i32::MAX));
        change_key(keys, args.frame, |key| key.frame = to)?;
        Ok(Some(to))
    })
}

struct KeyProvider;

const POSITION: &str = "Position";
const ROTATION: &str = "Rotation";
const FOV: &str = "Fov";

/// A key, where its keys are kept, and the mode they are in.
struct FoundKey {
    doc: DocId,
    id: String,
    key: CameraKey,
    mode: CameraMode,
}

fn find_key(project: &Project, target: &Target, frame: Option<i32>) -> Result<FoundKey> {
    let gone = || AppError::not_found("The key isn't there any more");
    let ([camera], Some(view)) = (&target.objects[..], target.view) else { return Err(gone()) };
    let views = project.parts.get::<CutsceneViews>()?;
    for cutscene in project.parts.get::<CutsceneBank>()?.cutscenes() {
        let Some(content) = cutscene.content() else { continue };
        let Some(resource) = content.resource(*camera) else { continue };
        let animation = resource.parent.id().and_then(|animation| content.resource(animation)).ok_or_else(gone)?;
        let id = super::scene::camera_key(animation, &resource.data.name).ok_or_else(gone)?;
        let keys = content.cameras.get(&id).ok_or_else(gone)?;
        // The rows are those of the selected key, and an edit says in its path which one it is for
        let selected = || views.get(view).ok()?.shown(project.parts.get::<CutsceneBank>().ok()?)?.key();
        let frame = frame.or_else(selected).ok_or_else(gone)?;
        let key = keys.keys().iter().find(|key| key.frame == frame).ok_or_else(gone)?;
        return Ok(FoundKey { doc: cutscene.doc, id, key: *key, mode: keys.mode });
    }
    Err(gone())
}

fn numbers(vector: Vector3) -> Vec<Part> {
    [vector.x, vector.y, vector.z].map(number).into()
}

fn component(vector: &mut Vector3, part: usize) -> &mut f32 {
    match part {
        0 => &mut vector.x,
        1 => &mut vector.y,
        _ => &mut vector.z,
    }
}

pub(super) fn vector_row(path: String, label: String, labels: [&str; 3], step: f64, value: Vector3) -> PropertyRow {
    let widget = Widget::Vector { labels: labels.map(str::to_owned).into(), step: Some(step) };
    let mut row = PropertyRow { label, ..PropertyRow::new(path, widget, "") };
    row.cells[0].text = numbers(value).iter().map(|(_, value)| format(value)).collect();
    row
}

/// The parts of a vector that an edit of its row changes.
pub(super) fn edited_vector(value: Vector3, step: f64, edit: &PropertyEdit, words: &Localization) -> Result<Vector3> {
    let mut new = value;
    for (part, value) in edited(&numbers(value), Some(step), edit, words)? {
        if let sb_fields::Value::F32(value) = value {
            *component(&mut new, part) = value;
        }
    }
    Ok(new)
}

impl PropertyProvider for KeyProvider {
    fn rows(&self, project: &Project, target: &Target, _open: &[String]) -> Result<Vec<PropertyRow>> {
        let FoundKey { key, mode, .. } = find_key(project, target, None)?;
        let is_offset = mode == CameraMode::Offset;
        let text = |key: &str| words(project, key, &[]);
        let help = |normal: &str, offset: &str| text(if is_offset { offset } else { normal });
        let path = |name: &str| format!("{}/{name}", key.frame);
        let position =
            vector_row(path(POSITION), text("CUTSCENE_Keys_Position"), ["X", "Y", "Z"], 0.01, key.values.position);
        let rotation =
            vector_row(path(ROTATION), text("CUTSCENE_Keys_Rotation"), ["P", "Y", "R"], 0.1, key.values.rotation);
        let label = if is_offset { "CUTSCENE_Keys_Fov_Offset" } else { "CUTSCENE_Keys_Fov" };
        let fov = format(&sb_fields::Value::F32(key.values.fov));
        let fov = PropertyRow::new(path(FOV), Widget::Number { step: Some(0.1) }, fov);
        Ok(vec![
            PropertyRow { help: help("CUTSCENE_Keys_Position_TT", "CUTSCENE_Keys_Position_Offset_TT"), ..position },
            PropertyRow { help: help("CUTSCENE_Keys_Rotation_TT", "CUTSCENE_Keys_Rotation_Offset_TT"), ..rotation },
            PropertyRow { label: text(label), ..fov },
        ])
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let unknown = || AppError::unsupported("This can't be changed");
        let (frame, field) = edit.path().split_once('/').ok_or_else(unknown)?;
        let found = find_key(project, target, Some(frame.parse().map_err(|_| unknown())?))?;
        let texts = project.shared.get::<Localization>();
        let mut values = found.key.values;
        let name = match field {
            POSITION => {
                values.position = edited_vector(values.position, 0.01, edit, &texts)?;
                "CUTSCENE_Keys_Position"
            }
            ROTATION => {
                values.rotation = edited_vector(values.rotation, 0.1, edit, &texts)?;
                "CUTSCENE_Keys_Rotation"
            }
            FOV => {
                let new = edited(&[number(values.fov)], Some(0.1), edit, &texts)?;
                if let Some((_, sb_fields::Value::F32(fov))) = new.first() {
                    let (least, most) = if found.mode == CameraMode::Offset { (-90.0, 90.0) } else { (1.0, 170.0) };
                    values.fov = fov.clamp(least, most);
                }
                "CUTSCENE_Keys_Fov"
            }
            _ => return Err(unknown()),
        };
        bank::prepare(project, found.doc, words(project, name, &[]), |content| {
            let mut keys = content.cameras.get(&found.id).ok_or_else(no_camera)?.as_ref().clone();
            change_key(&mut keys, found.key.frame, |key| key.values = values)?;
            Arc::make_mut(&mut content.cameras).set(&found.id, Some(Arc::new(keys)));
            Ok(())
        })
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![find_key(project, target, None)?.doc])
    }
}

/// A clip that was recorded with the camera of the Map Editor.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "RecordedCameraClip")]
pub struct RecordedClip {
    /// What `cutscene/camera/clips/apply` calls it.
    pub file: String,
    pub name: String,
    /// The map it was recorded in, if it says so.
    pub map: Option<String>,
    /// In seconds.
    pub duration: f32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ApplyCameraClip")]
pub struct ApplyClip {
    pub view: u32,
    pub camera: u32,
    pub file: String,
    pub start_frame: i32,
    /// Changes the speed so that it ends with the cut.
    pub fit: bool,
    /// The frames from one key to the next. 0 makes about one key for each sample.
    pub key_step: i32,
}

/// What a file has beside the samples.
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct About {
    name: Option<String>,
    map_id: Option<String>,
    created: Option<String>,
}

/// The clips of this app and those that the C# program made beside itself.
fn folders(project: &Project) -> Result<Vec<PathBuf>> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type.to_string();
    let program = std::env::current_exe().ok();
    let program = program.and_then(|program| Some(program.parent()?.join(".smithbox")));
    let folders = std::iter::once(AppData::root().to_owned()).chain(program);
    Ok(folders.map(|folder| folder.join("Camera Clips").join(&game)).collect())
}

/// The files with their content, the newest first.
fn clips(cx: &TaskContext) -> Result<Vec<RecordedClip>> {
    let mut found = Vec::new();
    for folder in cx.read(folders)? {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            cx.check()?;
            let path = entry.path();
            if path.extension().is_none_or(|extension| !extension.eq_ignore_ascii_case("json")) {
                continue;
            }
            let read = std::fs::read(&path).map_err(AppError::from).and_then(|data| {
                let about: About =
                    serde_json::from_slice(strip_mark(&data)).map_err(|error| AppError::invalid(error.to_string()))?;
                Ok((about, CameraClip::parse(&data)?))
            });
            match read {
                Ok((about, clip)) => {
                    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let clip = RecordedClip {
                        file: path.to_string_lossy().into_owned(),
                        name: about.name.filter(|name| !name.is_empty()).unwrap_or(stem),
                        map: about.map_id.filter(|map| !map.is_empty()),
                        duration: clip.duration(),
                    };
                    found.push((about.created.unwrap_or_default(), clip));
                }
                Err(error) => tracing::warn!("Couldn't read the camera clip {}: {error}", path.display()),
            }
        }
    }
    // The dates are written so that their order is that of the texts
    found.sort_by(|(a, _), (b, _)| b.cmp(a));
    Ok(found.into_iter().map(|(_, clip)| clip).collect())
}

fn strip_mark(data: &[u8]) -> &[u8] {
    data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data)
}

/// Makes a recorded clip the motion of a camera. The answer says what was done.
fn apply_clip(cx: &TaskContext, args: ApplyClip) -> Result<String> {
    let path = PathBuf::from(&args.file);
    // Only what the list has
    if !cx.read(folders)?.iter().any(|folder| path.parent() == Some(folder)) {
        return Err(AppError::invalid("This isn't a camera clip"));
    }
    let data = std::fs::read(&path)?;
    let clip = CameraClip::parse(&data)?;
    let about: About =
        serde_json::from_slice(strip_mark(&data)).map_err(|error| AppError::invalid(error.to_string()))?;
    let stem = || path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let name = about.name.filter(|name| !name.is_empty()).unwrap_or_else(stem);
    cx.edit(|project| {
        let settings = project.shared.get::<Settings>();
        let axes = Axes::from_settings(&settings);
        let mut done = None;
        edit_keys(project, args.view, args.camera, "CUTSCENE_Clip_Apply", |keys, camera, scene| {
            let last = last_frame(camera).ok_or_else(no_camera)?;
            let framerate = scene.content.framerate();
            let key_step = match args.key_step {
                step if step > 0 => step.min(300),
                _ => clip.default_key_step(framerate),
            };
            let placing = Placing { start_frame: args.start_frame, fit: args.fit, key_step };
            let animation = camera.resource.parent.id();
            let root = |frame| root_of(&scene.placements, animation, frame);
            let pose = |frame| camera.base_pose(frame).or_else(|| camera.pose(frame, &axes));
            pose(0.0).ok_or_else(no_camera)?;
            let base = |frame| pose(frame).expect("a camera has a pose at each frame, or at none");
            let fov = file_fov(clip.fov_radians(), clip.aspect, &settings);
            let made = import(&clip, placing, (last, framerate), root, base, Some(&*keys), fov, &axes);
            done = Some((made.is_cut_off, made.keys.keys().len(), made.first_frame, made.last_frame));
            *keys = made.keys;
            Ok(None)
        })?;
        let (is_cut_off, count, first, last) = done.ok_or_else(no_camera)?;
        let key = if is_cut_off { "CUTSCENE_Clip_Applied_Truncated" } else { "CUTSCENE_Clip_Applied" };
        Ok(words(project, key, &[&name, &count, &first, &last]))
    })
}
