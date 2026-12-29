//! Rumble cams are short, relative camera moves. The event clock launches
//! them but real time advances them, including while paused.
use crate::playback::{anchors::Posed, Clock, Event, Take};
use crate::tae_data::SimulationRole;
use sb_contract::{Result, TaskContext};
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_project::{
    project_model::{containers_game, read_options, ProjectModel},
    vfs::VfsPath,
};
use sb_resources::animation_data::{AnimationReader, Bone, Clip, GameBinder, QsTransform, Sibcam, SkeletonData};
use sb_settings::Settings;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const FILES: [&str; 3] =
    ["/other/default.rumblebnd.dcx", "/other/rumblehk.rumblehkbnd.dcx", "/other/default.rumblebnd"];

enum Camera {
    Sibcam(Sibcam),
    Havok(Box<Clip>, usize),
}

impl Camera {
    fn duration(&self) -> f32 {
        match self {
            Self::Sibcam(c) => c.duration(),
            Self::Havok(c, _) => c.duration,
        }
    }
    fn sample(&self, time: f32) -> Matrix4x4 {
        match self {
            Self::Sibcam(c) => c.sample(time),
            Self::Havok(c, track) => {
                let frame = if c.frame_duration > 0. {
                    (time / c.frame_duration).min(c.frame_count.saturating_sub(1) as f32)
                } else {
                    0.
                };
                c.sample(*track, frame).matrix()
            }
        }
    }
    fn read(bytes: &[u8], sibcam: bool, reader: Option<&AnimationReader>) -> Option<Self> {
        if sibcam {
            return Sibcam::read(bytes).ok()?.map(Self::Sibcam);
        }
        let skeleton = SkeletonData {
            name: "Camera01".into(),
            bones: vec![Bone { name: "Camera01".into(), parent: None, reference_pose: QsTransform::IDENTITY }],
            float_slots: vec![],
        };
        let clip = reader?.clip(bytes, None, &skeleton).ok()??;
        let track = clip.track_of(0).unwrap_or(0);
        Some(Self::Havok(Box::new(clip), track))
    }
}

fn name(path: &str) -> Option<(i32, bool)> {
    let file = path.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    let sibcam = file.ends_with(".sibcam");
    if !sibcam && !file.ends_with(".hkx") {
        return None;
    }
    let rest = file.strip_prefix("camera_")?;
    let length = rest.bytes().take_while(u8::is_ascii_digit).count();
    Some((rest[..length].parse().ok()?, sibcam))
}

fn id(e: &Event) -> Option<i32> {
    if e.simulation.role != SimulationRole::RumbleCam {
        return None;
    }
    e.float("RumbleCamID").filter(|n| *n >= 0. && n.is_finite()).map(|n| n as i32)
}

struct Active {
    camera: Arc<Camera>,
    source: Option<Vector3>,
    start: f32,
    end: f32,
    elapsed: f32,
}

fn weight(source: Option<Vector3>, eye: Vector3, start: f32, end: f32) -> f32 {
    let Some(source) = source else { return 1. };
    if end <= 0. || end <= start || !start.is_finite() || !end.is_finite() {
        return 1.;
    }
    (1. - (eye.distance(source) - start) / (end - start)).clamp(0., 1.)
}

fn scale(movement: Matrix4x4, weight: f32) -> Matrix4x4 {
    if weight >= 1. {
        return movement;
    }
    let d = movement.decompose();
    let Some(rotation) = d.rotation else { return movement };
    Matrix4x4::from_quaternion(Quaternion::IDENTITY.slerp(rotation, weight))
        * Matrix4x4::from_translation(d.translation * weight)
}

#[derive(Default)]
pub struct Rumble {
    cameras: HashMap<i32, Arc<Camera>>,
    active: Vec<Active>,
    previous: Option<f32>,
}

impl Rumble {
    pub fn load(cx: &TaskContext, model: &ProjectModel, take: &Take) -> Result<Self> {
        let mut wanted = take.events.0.iter().filter_map(id).collect::<HashSet<_>>();
        let mut result = Self::default();
        if wanted.is_empty() {
            return Ok(result);
        }
        let game = model.descriptor.project_type;
        let options = read_options(containers_game(game)?, &cx.shared().get::<Settings>());
        let reader = AnimationReader::new(game, options).ok();
        for path in FILES {
            cx.check()?;
            let Some(bytes) = model.files.fs().try_read(&VfsPath::new(path)?)? else { continue };
            let binder = GameBinder::open(game, bytes.to_vec(), &options)?;
            for entry in binder.files() {
                let Some((id, sibcam)) = entry.name.as_deref().and_then(name) else { continue };
                if !wanted.remove(&id) {
                    continue;
                }
                cx.check()?;
                let Ok(data) = binder.read_file(entry) else { continue };
                let Some(camera) = Camera::read(&data, sibcam, reader.as_ref()) else { continue };
                if camera.duration() > 0. && camera.duration().is_finite() {
                    result.cameras.insert(id, Arc::new(camera));
                }
                if wanted.is_empty() {
                    break;
                }
            }
            break;
        }
        Ok(result)
    }

    fn trigger(&mut self, take: &Take, clock: &Clock, states: bool, pose: Option<&Posed<'_>>, from: f32, to: f32) {
        for event in &take.events.0 {
            if event.start <= from || event.start > to || states && !event.enabled(&clock.disabled) {
                continue;
            }
            let Some(camera) = id(event).and_then(|n| self.cameras.get(&n)) else { continue };
            let source = event.float("DummyPolyID").and_then(|n| {
                let pose = pose?;
                pose.at(n as i32, None)
                    .first()
                    .copied()
                    .or_else(|| pose.at(-1, None).first().copied())
                    .map(|m| m.translation())
            });
            self.active.push(Active {
                camera: camera.clone(),
                source,
                start: event.float("FalloffStart").unwrap_or(-1.),
                end: event.float("FalloffEnd").unwrap_or(-1.),
                elapsed: 0.,
            })
        }
    }

    pub fn stop(&mut self) {
        self.previous = None;
        self.active.clear();
    }

    pub fn count(&self) -> usize {
        self.active.len()
    }

    pub fn update(
        &mut self,
        take: &Take,
        clock: &Clock,
        pose: Option<&Posed<'_>>,
        states: bool,
        eye: Vector3,
        dt: f32,
    ) -> Matrix4x4 {
        let time = clock.time;
        if let Some(last) = self.previous.replace(time).filter(|_| clock.playing) {
            if time < last {
                self.trigger(take, clock, states, pose, last, f32::MAX);
                self.trigger(take, clock, states, pose, -1., time);
            } else if time > last {
                self.trigger(take, clock, states, pose, last, time)
            }
        }
        let mut shake = Matrix4x4::IDENTITY;
        for entry in self.active.iter_mut().rev() {
            entry.elapsed += dt;
            if entry.elapsed >= entry.camera.duration() {
                continue;
            }
            let w = weight(entry.source, eye, entry.start, entry.end);
            if w <= 0. {
                continue;
            }
            if let Some(inverse) = entry.camera.sample(0.).invert() {
                let delta = entry.camera.sample(entry.elapsed) * inverse;
                shake = shake * scale(delta, w);
            }
        }
        self.active.retain(|entry| entry.elapsed < entry.camera.duration());
        shake
    }
}

#[test]
fn camera_names_and_local_falloff() {
    assert_eq!(name(r"other\camera_005_win32.sibcam"), Some((5, true)));
    assert_eq!(name("folder/CAMERA_032.HKX"), Some((32, false)));
    assert_eq!(name("camera_.hkx"), None);
    assert_eq!(name("x_camera_5.sibcam"), None);
    let eye = Vector3::new(5., 0., 0.);
    assert_eq!(weight(None, eye, 2., 8.), 1.);
    assert_eq!(weight(Some(Vector3::ZERO), eye, 8., 2.), 1.);
    assert_eq!(weight(Some(Vector3::ZERO), eye, 2., 8.), 0.5);
    assert_eq!(weight(Some(Vector3::ZERO), eye, 2., 4.), 0.);
    let movement = Matrix4x4::from_translation(eye);
    assert_eq!(scale(movement, 0.5).translation(), eye * 0.5);
}
