//! Camera paths are sampled once per cut on the worker. The frustum,
//! marker and placement batches move at most every 50 ms during playback.
use super::{cameras, gizmo::Motion, prepare::Current, snapshot::Script};
use crate::core::placement::Placement;
use sb_contract::{Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_render::{
    debug_primitives::{BufferedLines, Lines},
    viewport_host::Stage,
};
use sb_settings::Settings;
use sb_viewport::Transform;
use std::time::{Duration, Instant};

const PATH: [u8; 4] = [255, 220, 60, 255];
const CAMERA: [u8; 4] = [255, 140, 40, 255];
const MARKER: [u8; 4] = [80, 200, 255, 255];
const ROOT: [u8; 4] = [255; 4];

fn axes(batch: &mut Vec<[Vector3; 2]>, world: Matrix4x4, size: f32) {
    for unit in [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z] {
        batch.push([world.translation(), (unit * size).transform(&world)])
    }
}
fn frustum(batch: &mut Vec<[Vector3; 2]>, view: Transform, vertical: f32, aspect: f32) {
    let eye = view.position;
    let center = eye + Vector3::UNIT_Z.rotate(view.rotation);
    let up = Vector3::UNIT_Y.rotate(view.rotation) * (vertical * 0.5).tan();
    let right = Vector3::UNIT_X.rotate(view.rotation) * (vertical * 0.5).tan() * aspect;
    let corners = [center + up - right, center + up + right, center - up + right, center - up - right];
    for index in 0..4 {
        batch.push([eye, corners[index]]);
        batch.push([corners[index], corners[(index + 1) % 4]]);
    }
    batch.push([center + up, center + up * 1.4]);
}

#[derive(Default)]
pub(super) struct Path {
    lines: BufferedLines,
    saved: Vec<[Vector3; 2]>,
    previewed: bool,
    changed: bool,
    last: Option<Instant>,
}
#[derive(Clone, Copy)]
pub(super) struct Preview<'a> {
    pub motion: Option<&'a Motion>,
    pub placements: &'a [Placement],
}

impl Path {
    pub fn of(cx: &TaskContext, stage: &Stage, script: &Script) -> Result<Self> {
        let options = cx.shared().get::<Settings>();
        let mut path = Self::default();
        if !script.key.paths {
            return Ok(path);
        }
        let preview = Preview { motion: None, placements: &script.placements };
        let mut lines = Self::sample(script, preview, &options, 200_000, || cx.check())?;
        if !lines.batch(PATH).is_empty() {
            path.saved = lines.batch(PATH).clone();
            path.lines.show(stage, lines, false)?;
        }
        Ok(path)
    }
    fn sample(
        script: &Script,
        preview: Preview<'_>,
        options: &Settings,
        limit: usize,
        check: impl Fn() -> Result<()>,
    ) -> Result<Lines> {
        let mut lines = Lines::default();
        let batch = lines.batch(PATH);
        // Keep an accidentally enormous duration from stalling a worker.
        // Real MQBs use one sample per frame. Long paths degrade in resolution.
        let samples = (limit / script.cameras.len().max(1)).max(2);
        let step = (script.frames as usize).div_ceil(samples).max(1);
        for shot in script.cameras.iter().filter(|c| c.has_track()) {
            let shot = Motion::camera(preview.motion, shot);
            let mut last = None;
            for (i, at) in (0..script.frames).step_by(step).enumerate() {
                if i % 256 == 0 {
                    check()?
                }
                if !shot.visible.at(at as f32) {
                    last = None;
                    continue;
                }
                let now = shot.world(preview.placements, at as f32, options).translation();
                if let Some(before) = last {
                    batch.push([before, now]);
                }
                last = Some(now);
            }
            if let Some(keys) = shot.keyed() {
                for key in keys.keys() {
                    axes(batch, shot.world(preview.placements, key.frame as f32, options), 0.4);
                }
            }
        }
        Ok(lines)
    }
    pub fn refresh(&mut self) {
        self.changed = true
    }
    pub fn update(&mut self, stage: &Stage, script: &Script, preview: Preview<'_>, now: Instant) -> Result<bool> {
        let updating = self.lines.update();
        if !script.key.paths {
            return Ok(updating);
        }
        let moving = matches!(preview.motion, Some(Motion::Placement { .. } | Motion::Camera { .. }));
        if !moving && !self.previewed || moving && !self.changed {
            return Ok(updating);
        }
        if updating || self.last.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(50)) {
            return Ok(true);
        }
        self.changed = false;
        self.previewed = moving;
        self.last = Some(now);
        // Bound work during a drag. A cancelled drag restores the full worker sample.
        let lines = if moving {
            Self::sample(script, preview, &stage.host.shared.get::<Settings>(), 4096, || Ok(()))?
        } else {
            let mut lines = Lines::default();
            lines.batch(PATH).clone_from(&self.saved);
            lines
        };
        self.lines.show(stage, lines, false)?;
        Ok(true)
    }
}

#[derive(Default)]
pub(super) struct Moving {
    lines: BufferedLines,
    previous: Option<(i32, i32, bool, bool)>,
    last: Option<Instant>,
}

impl Moving {
    pub fn refresh(&mut self) {
        self.previous = None;
    }
    pub fn update(
        &mut self,
        stage: &Stage,
        scene: (&Current, Preview<'_>),
        frame: f32,
        aspect: f32,
        through: bool,
        now: Instant,
    ) -> Result<bool> {
        let updating = self.lines.update();
        let settings = stage.host.shared.get::<Settings>();
        let draw = &settings.cutscene_editor;
        let camera = draw.CutsceneEditor_Display_Camera && !through;
        let markers = draw.CutsceneEditor_Display_Markers;
        let at = frame.round_ties_even() as i32;
        let key = (at, (aspect * 100.).round() as i32, camera, markers);
        if self.previous == Some(key) {
            return Ok(updating);
        }
        if updating || self.last.is_some_and(|last| now.saturating_duration_since(last) < Duration::from_millis(50)) {
            return Ok(true);
        }
        self.previous = Some(key);
        self.last = Some(now);
        let (current, preview) = scene;
        let script = &current.script;
        let placements = preview.placements;
        let frame = at as f32;
        let mut lines = Lines::default();
        if markers {
            for p in placements {
                axes(lines.batch(ROOT), p.at(frame), 1.)
            }
            for (role, actor) in script.roles.iter().zip(&current.actors) {
                if actor.is_none() && role.visible.at(frame) {
                    axes(
                        lines.batch(MARKER),
                        role.root(frame, Motion::actor(preview.motion, role.id) * role.cut_root(placements, frame)),
                        0.5,
                    )
                }
            }
        }
        if camera {
            if let Some(c) = cameras::active(&script.cameras, frame).filter(|c| c.has_track()) {
                let c = Motion::camera(preview.motion, c);
                frustum(
                    lines.batch(CAMERA),
                    c.transform(placements, frame, &settings),
                    c.fov(frame, aspect, &settings),
                    aspect,
                )
            }
        }
        self.lines.show(stage, lines, false)?;
        Ok(true)
    }
}

#[test]
fn frustum_marks_the_top_at_camera_height_and_respects_aspect() {
    let mut lines = vec![];
    frustum(&mut lines, Transform::default(), std::f32::consts::FRAC_PI_2, 2.);
    assert_eq!(lines.len(), 9);
    assert_eq!(lines[0], [Vector3::ZERO, Vector3::new(-2., 1., 1.)]);
    assert_eq!(lines[8][1], Vector3::new(0., 1.4, 1.));
}
