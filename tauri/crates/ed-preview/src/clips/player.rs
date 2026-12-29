use std::sync::Arc;
use std::time::Instant;

use chrono::Local;
use sb_contract::{AppError, Result};
use sb_io::Matrix4x4;
use sb_render::presenter::Change;
use sb_settings::Settings;
use sb_viewport::ViewportCamera;
use serde::Serialize;
use ts_rs::TS;

use super::{CameraClip, Sample};

#[derive(Default)]
pub(super) enum Transport {
    #[default]
    Idle,
    Recording {
        clip: CameraClip,
        start: Instant,
        next: f32,
        inverse: Matrix4x4,
    },
    Playing {
        clip: CameraClip,
        // Playback starts when the renderer can actually show the first pose.
        start: Option<Instant>,
        world: Matrix4x4,
    },
    /// Retain the take on a failed disk write, so Stop can retry.
    Pending {
        clip: Arc<CameraClip>,
        saving: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum CameraMode {
    Idle,
    Recording,
    Playing,
    Saving,
    Unsaved,
}

#[derive(Debug, Serialize, TS)]
pub struct CameraStatus {
    pub mode: CameraMode,
    pub name: String,
    pub seconds: f32,
    pub samples: u32,
}

impl Transport {
    pub fn status(&self, now: Instant) -> CameraStatus {
        let (mode, clip, time) = match self {
            Self::Idle => {
                return CameraStatus { mode: CameraMode::Idle, name: String::new(), seconds: 0.0, samples: 0 }
            }
            Self::Recording { start, clip, .. } => {
                (CameraMode::Recording, clip, now.saturating_duration_since(*start).as_secs_f32())
            }
            Self::Playing { start, clip, .. } => {
                let elapsed = start.map_or(0.0, |time| now.saturating_duration_since(time).as_secs_f32());
                (CameraMode::Playing, clip, elapsed.min(clip.duration()))
            }
            Self::Pending { clip, saving } => {
                (if *saving { CameraMode::Saving } else { CameraMode::Unsaved }, clip.as_ref(), clip.duration())
            }
        };
        CameraStatus { mode, name: clip.name.clone(), seconds: time, samples: clip.samples.len() as u32 }
    }

    fn available(&self) -> Result<()> {
        if matches!(self, Self::Recording { .. } | Self::Pending { .. }) {
            return Err(AppError::conflict("Finish recording before starting another camera clip"));
        }
        Ok(())
    }

    pub fn start(
        &mut self,
        now: Instant,
        camera: &ViewportCamera,
        settings: &Settings,
        map_id: String,
        world: Matrix4x4,
    ) -> Result<()> {
        self.available()?;
        let inverse = world.invert().unwrap_or(Matrix4x4::IDENTITY);
        let prefix = if map_id.is_empty() { "Camera" } else { map_id.as_str() };
        let created = Local::now();
        let clip = CameraClip {
            name: format!("{prefix}_{}", created.format("%Y%m%d_%H%M%S")),
            created: created.to_rfc3339(),
            map_id,
            capture_rate: settings.map_editor.MapEditor_CameraRecord_Capture_Rate.clamp(1.0, 240.0),
            fov_degrees: camera.fov_override.unwrap_or(settings.viewport.Viewport_Camera_FOV),
            aspect: if camera.rect.height > 0 {
                camera.rect.width as f32 / camera.rect.height as f32
            } else {
                16.0 / 9.0
            },
            samples: vec![Sample::from_view(0.0, camera.transform, &inverse)],
            ..Default::default()
        };
        *self = Self::Recording { clip, start: now, next: 0.0, inverse };
        Ok(())
    }

    pub fn play(&mut self, clip: CameraClip, world: Matrix4x4) -> Result<()> {
        self.available()?;
        if clip.samples.is_empty() {
            return Err(AppError::invalid("The camera clip has no samples"));
        }
        *self = Self::Playing { clip, start: None, world };
        Ok(())
    }

    /// One sample at most per displayed frame, advancing to the next rate boundary after a late frame.
    pub fn advance(&mut self, now: Instant, camera: &mut ViewportCamera) -> Change {
        match self {
            Self::Idle | Self::Pending { .. } => Change::None,
            Self::Recording { clip, start, next, inverse } => {
                let elapsed = now.saturating_duration_since(*start).as_secs_f32();
                if elapsed >= *next && elapsed > clip.duration() {
                    clip.samples.push(Sample::from_view(elapsed, camera.transform, inverse));
                    *next = ((elapsed * clip.capture_rate).floor() + 1.0) / clip.capture_rate;
                }
                Change::Moving
            }
            Self::Playing { clip, start, world } => {
                camera.release_input();
                let elapsed = now.saturating_duration_since(*start.get_or_insert(now)).as_secs_f32();
                if let Some(sample) = clip.sample(elapsed).map(|sample| sample.transformed(world)) {
                    camera.transform.position = sample.position;
                    camera.transform.rotation = sample.rotation;
                }
                if elapsed >= clip.duration() {
                    *self = Self::Idle;
                    Change::Still
                } else {
                    Change::Moving
                }
            }
        }
    }

    pub fn finish(
        &mut self,
        now: Instant,
        camera: &ViewportCamera,
        settings: &Settings,
    ) -> Result<Option<Arc<CameraClip>>> {
        if let Self::Pending { clip, saving } = self {
            if *saving {
                return Err(AppError::conflict("The camera clip is being saved"));
            }
            *saving = true;
            return Ok(Some(clip.clone()));
        }
        let Self::Recording { mut clip, start, inverse, .. } = std::mem::take(self) else { return Ok(None) };
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        if clip.duration() < elapsed {
            clip.samples.push(Sample::from_view(elapsed, camera.transform, &inverse));
        }
        if clip.samples.len() < 2 || clip.duration() <= 0.0 {
            return Err(AppError::invalid("The camera recording was too short"));
        }
        if settings.map_editor.MapEditor_CameraRecord_Auto_Smooth {
            clip.smooth(settings.map_editor.MapEditor_CameraRecord_Smooth_Seconds);
        }
        let clip = Arc::new(clip);
        *self = Self::Pending { clip: clip.clone(), saving: true };
        Ok(Some(clip))
    }

    pub fn saved(&mut self, ok: bool) {
        if let Self::Pending { saving, .. } = self {
            if ok {
                *self = Self::Idle
            } else {
                *saving = false
            }
        }
    }
}
