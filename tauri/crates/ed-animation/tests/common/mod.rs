//! What the tests of this crate share.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ed_animation::bank::{opened, AnimationEditor, OpenCharacter};
use sb_clip::editable::{
    BoneOffset, ClipFrames, ClipImportSource, EditableClip, ImportMissingBones, ImportRootMotion, KeyEase, KeyTrack,
    OffsetKey, OffsetLayer,
};
use sb_contract::*;
use sb_edit::Edit;
use sb_fbx::interchange::InterchangeHandedness;
use sb_io::{Quaternion, Vector3, Vector4};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value as Json};

/// A file made by `parity-app/Generators/HavokAnimSession.cs`.
pub fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn from_base64(text: &str) -> Vec<u8> {
    STANDARD.decode(text).unwrap()
}

/// FNV-1a. The NaN of 0 / 0 is negative on x86, where the fixtures were made, and positive on ARM. It gets into the files of
/// Demon's Souls, which are big-endian.
pub fn hash(bytes: &[u8]) -> String {
    let mut bytes = bytes.to_vec();
    if cfg!(target_arch = "aarch64") {
        bytes
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .filter(|word| **word == [0x7f, 0xc0, 0, 0])
            .for_each(|word| word[0] = 0xff);
    }
    let hash = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
    format!("{:016x}", bytes.iter().fold(0xcbf2_9ce4_8422_2325, hash))
}

/// What the C# program did with a character.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Session {
    pub game: ProjectType,
    pub character: String,
    pub files: BTreeMap<String, String>,
    pub characters: Vec<String>,
    pub assets: Vec<String>,
    pub opened: State,
    pub edited: String,
    pub deleted: String,
    pub names: Vec<NameCase>,
    pub free: Vec<Option<String>>,
    pub gravity: Vec<Option<GravityCase>>,
    pub work: State,
    pub saved: BTreeMap<String, String>,
    pub binders: Vec<String>,
    pub exported_work: BTreeMap<String, String>,
    pub exported: BTreeMap<String, Vec<String>>,
    pub again: State,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct State {
    pub name: String,
    pub set_name: String,
    pub binder_paths: Vec<String>,
    pub clips: Vec<String>,
    pub deleted: Vec<String>,
    pub has_unsaved_changes: bool,
    pub has_unexported_changes: bool,
    pub contents: Vec<Option<String>>,
    pub vanilla: Vec<Option<String>>,
    pub behaviors: Option<BTreeSet<i64>>,
    pub events: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NameCase {
    pub name: String,
    pub clip: Option<String>,
    pub problem: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GravityCase {
    pub name: String,
    pub supported: bool,
    pub result: String,
    pub rise: String,
    pub suggested: Option<usize>,
    pub windows: String,
}

pub fn session(name: &str) -> Session {
    fixture(&format!("session_{name}.json"))
}

/// A project in a folder of its own, without an open character.
pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    pub folder: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    pub fn of(session: &Session) -> Self {
        let world = Self::new(session.game);
        for (path, data) in &session.files {
            world.put(path, &from_base64(data));
        }
        world.reload();
        world
    }

    pub fn new(game: ProjectType) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-animation-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        sb_render::register(&mut registry);
        ed_animation::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let id = add(&host, game, &folder);
        Self { host, id, folder }
    }

    /// Opens the project again, with the files that are there now.
    pub fn reload(&self) {
        let game =
            self.host.read_project(self.id, |project| Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type));
        let game = game.unwrap();
        let fill = |project: &mut Project| {
            let (model, files) = model(project, game, &self.folder)?;
            project.parts.insert(files);
            project.parts.insert(model);
            Ok(())
        };
        self.host.edit_project(self.id, fill).unwrap();
        AnimationEditor.load(&self.cx()).unwrap();
    }

    pub fn put(&self, path: &str, data: &[u8]) {
        let path = self.folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    pub fn disk(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    pub fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn save(&self) -> SaveReport {
        AnimationEditor.save(&self.cx(), SaveScope::All).unwrap()
    }

    pub fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        let kind = self.host.registry().commands().find(|(command, _)| *command == name).unwrap().1;
        let answer = match kind {
            CommandKind::Task => self.host.shared.tasks().wait(serde_json::from_str(&answer.into_json()?).unwrap())?,
            _ => answer,
        };
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    /// One that works.
    pub fn get(&self, name: &str, args: Json) -> Json {
        self.call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub fn open(&self, name: &str) {
        self.get("animation/open", json!({ "name": name, "kind": null, "discard": false, "clip": null }));
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    pub fn read<R>(&self, read: impl FnOnce(&Project, &OpenCharacter) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, opened(project)?))).unwrap()
    }

    pub fn clip(&self, name: &str) -> u32 {
        self.read(|_, open| open.find(name).unwrap_or_else(|| panic!("no {name}")).id)
    }

    pub fn names(&self) -> Vec<String> {
        self.read(|_, open| open.clips().iter().map(|clip| clip.name.clone()).collect())
    }

    /// The clip as it plays.
    pub fn content(&self, clip: u32) -> Option<Arc<EditableClip>> {
        ed_animation::bank::clip(&self.cx(), clip).unwrap()
    }

    pub fn is_unsaved(&self) -> bool {
        self.read(|project, open| project.documents().is_unsaved(open.doc))
    }
}

fn model(project: &Project, game: ProjectType, folder: &Path) -> Result<(ProjectModel, sb_project::vfs::ProjectFiles)> {
    let descriptor = Descriptor {
        project_type: game,
        project_path: folder.join("project").display().to_string(),
        data_path: folder.join("game").display().to_string(),
        ..Descriptor::default()
    };
    let settings = project.shared.get::<Settings>();
    let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
    let files = model.files.clone();
    Ok((model, files))
}

fn add(host: &Arc<Host>, game: ProjectType, folder: &Path) -> ProjectId {
    let fill = |project: &mut Project| {
        let (model, files) = model(project, game, folder)?;
        project.parts.insert(ed_preview::composition::CharacterFiles::default());
        project.parts.insert(files);
        project.parts.insert(model);
        Ok(())
    };
    host.add_project(fill).unwrap()
}

/// The keys that the generator sets, in `Edit`.
pub fn with_keys(clip: &EditableClip) -> EditableClip {
    let last = clip.frame_count() as i32 - 1;
    let (x, y, z, w) = (0.1_f32, -0.2_f32, 0.3_f32, 0.9_f32);
    let length = (x * x + y * y + z * z + w * w).sqrt();
    let turn = Quaternion { x: x / length, y: y / length, z: z / length, w: w / length };
    let back = Quaternion { x: -turn.x, y: -turn.y, z: -turn.z, w: turn.w };
    let vector = |x, y, z| Vector3 { x, y, z };
    let key =
        |frame, rotation, translation, ease| OffsetKey { frame, offset: BoneOffset { rotation, translation }, ease };
    let none = Quaternion::IDENTITY;
    let zero = Vector3::ZERO;
    let one = vector(1.0, 1.0, 1.0);

    let mut base = OffsetLayer::new("Base");
    base.keys.insert(
        KeyTrack::Bone(0),
        vec![
            key(0, turn, vector(0.1, 1e-7, 12_345_678.0), None),
            key(1, none, zero, Some(KeyEase::Hold)),
            key(last, back, vector(1.0, 0.0, 0.0), Some(KeyEase::Linear)),
        ],
    );
    base.keys.insert(KeyTrack::Root, vec![key(0, none, vector(1.0, 0.0, 0.5), None)]);
    let mut masked = OffsetLayer::new("Ünter <\"&'+`> 骨");
    masked.weight = 0.35;
    masked.mask = Some([KeyTrack::Bone(1), KeyTrack::Root].into());
    masked.keys.insert(KeyTrack::Bone(1), vec![key(1, turn, zero, None)]);
    masked.keys.insert(KeyTrack::Bone(0), vec![key(0, turn, one, None)]);
    let mut muted = OffsetLayer::new("Muted");
    muted.mute = true;
    muted.mask = Some(BTreeSet::new());
    muted.keys.insert(KeyTrack::Bone(1), vec![key(1, turn, one, None)]);

    clip.edited(|clip| {
        clip.layers = [base, masked, muted].map(Arc::new).into();
        clip.active_layer = 1;
        clip.ease = KeyEase::Linear;
        clip.imported_from = Some(Arc::new(ClipImportSource {
            path: r"C:\Tänze\walk.fbx".to_owned(),
            take: "Take 1".to_owned(),
            handedness: InterchangeHandedness::FlipX,
            root_motion: ImportRootMotion::FromBone,
            missing_bones: ImportMissingBones::RestPose,
            retarget: true,
            root_node: None,
            root_bone: Some("Hips".to_owned()),
        }));
    })
}

/// The clip lifts the character by 12 cm a frame.
pub fn rising(clip: &EditableClip) -> EditableClip {
    let frames = &clip.frames;
    let vector = |x, y, z, w| Vector4 { x, y, z, w };
    let count = frames.count();
    let poses = (0..count).flat_map(|frame| frames.pose(frame).to_vec()).collect();
    let floats = (0..count).flat_map(|frame| frames.floats(frame).to_vec()).collect();
    let motion = (0..count).map(|f| f as f32).map(|f| vector(f, f * 0.12, 0.0 - f, f * 0.1)).collect();
    let tracks = [frames.track_count(), frames.float_track_count()];
    let risen = ClipFrames::new(count, tracks, poses, floats, Some(motion)).unwrap();
    clip.with_frames(risen).edited(|clip| {
        clip.up = vector(0.0, 2.0, 0.0, 0.0);
        clip.imported_from = None;
    })
}
