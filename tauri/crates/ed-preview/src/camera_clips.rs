//! How the camera of a viewport was moved, recorded to be played again or to become the camera of a cutscene. C#: `CameraClip` and
//! `CameraClipStore`. The files are the same for both programs.

use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};

use sb_contract::{AppError, ProjectType, Result};
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_settings::{json, write_file, AppData};
use serde::{Deserialize, Serialize};

/// It is in the space of the map it was recorded in, which is also that of a cutscene in that map.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraClip {
    pub name: String,
    pub game: String,
    /// The map it was recorded in. Empty if there was none.
    pub map: String,
    /// When it was recorded, written so that the order of the dates is that of the texts
    pub created: String,
    /// Samples a second
    pub capture_rate: f32,
    /// The vertical field of view in degrees
    pub fov: f32,
    pub aspect: f32,
    /// How much it was [smoothed](Self::smooth) by. 0 for as it was recorded.
    pub smoothed_seconds: f32,
    /// In the order of their times. The first one is at 0.
    pub samples: Vec<ClipSample>,
}

/// The camera looks along the +Z of its rotation with +Y above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipSample {
    /// In seconds
    pub time: f32,
    pub position: Vector3,
    pub rotation: Quaternion,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ClipJson {
    version: i32,
    name: Option<String>,
    game: Option<String>,
    map_id: Option<String>,
    created: Option<String>,
    capture_rate: f32,
    fov_degrees: f32,
    aspect: f32,
    smoothed_seconds: f32,
    /// The time, the position, and the rotation as x, y, z and w
    samples: Vec<Option<Vec<f32>>>,
}

impl Default for ClipJson {
    fn default() -> Self {
        Self::from(&CameraClip { created: String::new(), ..CameraClip::default() })
    }
}

impl From<&CameraClip> for ClipJson {
    fn from(clip: &CameraClip) -> Self {
        let sample = |ClipSample { time, position: p, rotation: r }: &ClipSample| {
            Some(vec![*time, p.x, p.y, p.z, r.x, r.y, r.z, r.w])
        };
        Self {
            version: 1,
            name: Some(clip.name.clone()),
            game: Some(clip.game.clone()),
            map_id: Some(clip.map.clone()),
            created: Some(clip.created.clone()),
            capture_rate: clip.capture_rate,
            fov_degrees: clip.fov,
            aspect: clip.aspect,
            smoothed_seconds: clip.smoothed_seconds,
            samples: clip.samples.iter().map(sample).collect(),
        }
    }
}

impl Default for CameraClip {
    /// An empty one that is recorded now
    fn default() -> Self {
        Self {
            name: String::new(),
            game: String::new(),
            map: String::new(),
            created: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string(),
            capture_rate: 30.0,
            fov: 60.0,
            aspect: 16.0 / 9.0,
            smoothed_seconds: 0.0,
            samples: Vec::new(),
        }
    }
}

impl CameraClip {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let json: ClipJson = json::from_str(&json::decode(data))?;
        let samples = json.samples.iter().flatten().filter_map(|numbers| match numbers[..] {
            [time, px, py, pz, x, y, z, w, ..] => {
                let rotation = Quaternion::new(x, y, z, w).normalize();
                Some(ClipSample { time, position: Vector3::new(px, py, pz), rotation })
            }
            _ => None,
        });
        let mut samples: Vec<_> = samples.collect();
        samples.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(Self {
            name: json.name.unwrap_or_default(),
            game: json.game.unwrap_or_default(),
            map: json.map_id.unwrap_or_default(),
            created: json.created.unwrap_or_default(),
            capture_rate: json.capture_rate,
            fov: json.fov_degrees,
            aspect: json.aspect,
            smoothed_seconds: json.smoothed_seconds,
            samples,
        })
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&ClipJson::from(self)).expect("it has only texts and numbers")
    }

    /// In seconds
    pub fn duration(&self) -> f32 {
        self.samples.last().map_or(0.0, |sample| sample.time)
    }

    /// The vertical field of view
    pub fn fov_radians(&self) -> f32 {
        self.fov * PI / 180.0
    }

    /// The camera at a time. Before the start and after the end it stands still.
    pub fn sample(&self, time: f32) -> ClipSample {
        let next = self.samples.partition_point(|sample| sample.time <= time);
        match (next.checked_sub(1).and_then(|last| self.samples.get(last)), self.samples.get(next)) {
            (Some(a), Some(b)) => {
                let amount = (time - a.time) / (b.time - a.time);
                ClipSample {
                    time,
                    position: a.position.lerp(b.position, amount),
                    rotation: a.rotation.slerp(b.rotation, amount).normalize(),
                }
            }
            (Some(only), None) | (None, Some(only)) => *only,
            (None, None) => ClipSample { time: 0.0, position: Vector3::ZERO, rotation: Quaternion::IDENTITY },
        }
    }

    /// Takes the shaking of a hand out. Each sample becomes the average of those within so many seconds around it. Near the start and the
    /// end that is less, so that both stay where they are.
    pub fn smooth(&mut self, seconds: f32) {
        if seconds.is_nan() || seconds <= 0.0 || self.samples.len() < 3 {
            return;
        }
        let axis = |sample: &ClipSample, axis: Vector3| axis.rotate(sample.rotation).normalize();
        let source = std::mem::take(&mut self.samples);
        let (start, end) = (source[0].time, source[source.len() - 1].time);
        let smoothed = source.iter().enumerate().map(|(number, sample)| {
            let time = sample.time;
            let reach = (seconds / 2.0).min((time - start).min(end - time));
            // The sample itself comes first, then those before it, then those after it, as their sum depends on the order
            let before = source[..=number].iter().rev().take_while(|other| time - other.time <= reach);
            let after = source[number + 1..].iter().take_while(|other| other.time - time <= reach);
            let (mut position, mut forward, mut up, mut count) = (Vector3::ZERO, Vector3::ZERO, Vector3::ZERO, 0);
            for other in before.chain(after) {
                position += other.position;
                forward += axis(other, Vector3::UNIT_Z);
                up += axis(other, Vector3::UNIT_Y);
                count += 1;
            }
            let rotation = looking(forward, up).unwrap_or(sample.rotation);
            ClipSample { time, position: position / count as f32, rotation }
        });
        self.samples = smoothed.collect();
        self.smoothed_seconds = seconds;
    }
}

/// The rotation of a camera that looks along `forward` with `up` above it. `None` if they don't say which way.
pub fn looking(forward: Vector3, up: Vector3) -> Option<Quaternion> {
    const NOTHING: f32 = 1e-8;
    if forward.length_squared() < NOTHING {
        return None;
    }
    let z = forward.normalize();
    let x = up.cross(z);
    if x.length_squared() < NOTHING {
        return None;
    }
    let x = x.normalize();
    let y = z.cross(x);
    let row = |v: Vector3| sb_io::Vector4::new(v.x, v.y, v.z, 0.0);
    let last = sb_io::Vector4::new(0.0, 0.0, 0.0, 1.0);
    Some(Quaternion::from_rotation_matrix(&Matrix4x4::from_rows([row(x), row(y), row(z), last])).normalize())
}

/// The clips that were recorded for a game
pub struct ClipStore {
    /// The first is that of this program
    folders: Vec<PathBuf>,
    game: ProjectType,
}

impl ClipStore {
    pub fn new(game: ProjectType) -> Self {
        // The C# program keeps them beside itself
        let program = std::env::current_exe().ok();
        let program = program.and_then(|program| Some(program.parent()?.join(".smithbox")));
        Self::with([AppData::root().to_owned()].into_iter().chain(program), game)
    }

    /// In other folders, for tests
    pub fn with(roots: impl IntoIterator<Item = PathBuf>, game: ProjectType) -> Self {
        let folder = |root: PathBuf| root.join("Camera Clips").join(game.to_string());
        Self { folders: roots.into_iter().map(folder).collect(), game }
    }

    /// The newest first. What can't be read is left out, and goes to the log.
    pub fn list(&self) -> Vec<(PathBuf, CameraClip)> {
        let files = self.folders.iter().flat_map(fs::read_dir).flatten().flatten().map(|entry| entry.path());
        let clips =
            files.filter(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")));
        let read = |path: PathBuf| match self.read(&path) {
            Ok(clip) => Some((path, clip)),
            Err(error) => {
                tracing::warn!("Couldn't read the camera clip {}: {error}", path.display());
                None
            }
        };
        let mut clips: Vec<_> = clips.filter_map(read).collect();
        clips.sort_by(|(_, a), (_, b)| b.created.cmp(&a.created));
        clips
    }

    /// One of the [list](Self::list). Fails for any other file.
    pub fn read(&self, path: &Path) -> Result<CameraClip> {
        self.check(path)?;
        let mut clip = CameraClip::parse(&fs::read(path)?)?;
        if clip.name.is_empty() {
            clip.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        }
        Ok(clip)
    }

    fn check(&self, path: &Path) -> Result<()> {
        let is_clip = self.folders.iter().any(|folder| path.parent() == Some(folder));
        is_clip.then_some(()).ok_or_else(|| AppError::invalid("This isn't a camera clip"))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folders[0].join(format!("{name}.json"))
    }

    /// A name that no clip has yet, made of the wanted one
    pub fn unique_name(&self, wanted: &str) -> String {
        let name = safe_name(wanted);
        let others = (2..).map(|number| format!("{name}_{number}"));
        let mut names = std::iter::once(name.clone()).chain(others);
        names.find(|name| !self.path(name).exists()).expect("there is always another number")
    }

    /// Writes a clip under its name, in place of one that has it already. The name is changed if a file can't have it.
    pub fn save(&self, clip: &mut CameraClip) -> Result<PathBuf> {
        clip.game = self.game.to_string();
        clip.name = safe_name(&clip.name);
        let path = self.path(&clip.name);
        write_file(&path, clip.to_json().as_bytes())?;
        Ok(path)
    }

    /// Gives a clip another name, unless a clip has it already
    pub fn rename(&self, path: &Path, name: &str) -> Result<PathBuf> {
        let mut clip = self.read(path)?;
        let name = safe_name(name);
        if name == clip.name {
            return Ok(path.to_owned());
        }
        let target = self.path(&name);
        // On Windows a name that differs only in its case is the same file
        let is_itself =
            fs::canonicalize(&target).is_ok_and(|target| fs::canonicalize(path).is_ok_and(|path| path == target));
        if target.exists() && !is_itself {
            return Err(AppError::invalid(format!("A camera clip named {name} already exists.")));
        }
        clip.name = name;
        if is_itself {
            fs::rename(path, &target)?;
        }
        let target = self.save(&mut clip)?;
        if !is_itself {
            fs::remove_file(path)?;
        }
        Ok(target)
    }

    pub fn delete(&self, path: &Path) -> Result<()> {
        self.check(path)?;
        Ok(fs::remove_file(path)?)
    }
}

/// What Windows doesn't allow in the name of a file, so that the clip can be taken there
fn safe_name(name: &str) -> String {
    let is_bad = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    let name: String = name.trim().chars().map(|c| if is_bad(c) { '_' } else { c }).collect();
    if name.is_empty() {
        "Clip".to_owned()
    } else {
        name
    }
}
