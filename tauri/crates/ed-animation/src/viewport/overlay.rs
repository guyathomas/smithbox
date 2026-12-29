//! AnimationSkeletonOverlay. Keep one line and one sphere geometry and
//! move their instances as the clock runs. Paths, which can include
//! thousands of frames, are sampled on the worker when the clip changes.
use crate::keying::ROOT;
use sb_clip::editable::{model_space, EditableClip, KeyTrack};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::{Matrix4x4, Vector2, Vector3};
use sb_render::{
    debug_primitives::{BufferedLines, Lines, Primitive, PrimitiveLook, PrimitiveProxy, Shape},
    viewport_host::Stage,
};
use sb_resources::animation_data::SkeletonData;
use sb_settings::settings::InterfaceSettings;
use sb_viewport::CameraView;
use std::{collections::BTreeSet, sync::Arc};

type Color = [u8; 4];
const BONE: Color = [80, 200, 255, 255];
const SELECTED: Color = [255, 200, 40, 255];
const PATH: Color = [90, 230, 110, 255];
const TRAIL: Color = [255, 160, 60, 255];
const COMPARE: Color = [210, 120, 255, 255];
const AXES: [Vector3; 3] = [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z];

#[derive(Clone, PartialEq)]
pub(super) struct Style {
    pub skeleton: bool,
    pub travel: bool,
    pub path: bool,
    trail: bool,
    joints: bool,
    size: f32,
    count: i32,
    step: i32,
    main: Option<i32>,
    selected: BTreeSet<i32>,
    hidden: BTreeSet<i32>,
}

impl Style {
    pub fn of(options: &InterfaceSettings, selected: &[i32], hidden: Vec<i32>, preview: bool) -> Self {
        let skeleton = options.Interface_AnimationEditor_Skeleton && !preview;
        let main = selected.first().copied();
        let root = main == Some(ROOT);
        let onion = skeleton && options.Interface_AnimationEditor_Onion_Skin;
        Self {
            skeleton,
            travel: options.Interface_AnimationEditor_Apply_Root_Motion,
            path: !preview && (root || options.Interface_AnimationEditor_Root_Path),
            trail: skeleton && !root && options.Interface_AnimationEditor_Bone_Trail,
            joints: skeleton && options.Interface_AnimationEditor_Skeleton_Joints,
            size: options.Interface_AnimationEditor_Joint_Size.clamp(0.05, 10.),
            count: if onion { options.Interface_AnimationEditor_Onion_Count.clamp(1, 4) } else { 0 },
            step: options.Interface_AnimationEditor_Onion_Step.clamp(1, 100),
            main,
            selected: selected.iter().copied().collect(),
            hidden: hidden.into_iter().collect(),
        }
    }
}

pub(super) fn root(clip: &EditableClip, frame: f32, travel: bool) -> Matrix4x4 {
    if travel && clip.effective_root_motion().is_some() {
        clip.root_matrix(frame)
    } else {
        Matrix4x4::IDENTITY
    }
}

fn side(up: Vector3) -> Vector3 {
    up.cross(if up.x.abs() < 0.9 { Vector3::UNIT_X } else { Vector3::UNIT_Z }).normalize()
}

pub(super) struct Paths {
    radius: f32,
    lines: BufferedLines,
}
impl Paths {
    pub fn prepare(
        cx: &TaskContext,
        stage: &Stage,
        style: &Style,
        skeleton: &SkeletonData,
        clip: &EditableClip,
    ) -> Result<Self> {
        let rest = model_space(skeleton, |i| skeleton.bones[i].reference_pose);
        let (low, high) =
            rest.iter().map(|b| b.translation.y).fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
        let height = if rest.is_empty() { 1. } else { high - low };
        let radius = (height * 0.01).clamp(0.004, 0.1) * style.size;
        let mut lines = Lines::default();
        if let Some(motion) = clip.effective_root_motion().filter(|_| style.path) {
            let path = lines.batch(PATH);
            let tick = side(clip.up_axis()) * 0.05;
            let rate = if clip.frame_duration > 0. {
                (1. / clip.frame_duration).round_ties_even().max(1.) as usize
            } else {
                30
            };
            path.extend(motion.windows(2).map(|p| [p[0].xyz(), p[1].xyz()]));
            path.extend(motion.iter().step_by(rate).map(|p| [p.xyz() - tick, p.xyz() + tick]));
        }
        if let Some(bone) = style.main.filter(|&i| style.trail && i >= 0 && (i as usize) < skeleton.bones.len()) {
            let bone = bone as usize;
            let path = lines.batch(TRAIL);
            let mut points = Vec::with_capacity(clip.frame_count());
            for i in 0..clip.frame_count() {
                if i % 64 == 0 {
                    cx.check()?;
                }
                let p = clip.model_pose(skeleton, i as f32)[bone].translation;
                points.push(p.transform(&root(clip, i as f32, style.travel)));
            }
            path.extend(points.windows(2).map(|p| [p[0], p[1]]));
            if let Some(keys) =
                clip.bone_tracks(skeleton.bones.len())[bone].and_then(|t| clip.active().keys.get(&KeyTrack::Bone(t)))
            {
                for key in keys {
                    if let Some(&point) = points.get(key.frame as usize) {
                        path.extend(AXES.map(|a| [point - a * 0.015, point + a * 0.015]));
                    }
                }
            }
        }
        let mut pending = BufferedLines::default();
        pending.show(stage, lines, true)?;
        Ok(Self { radius, lines: pending })
    }
    pub fn update(&mut self) -> bool {
        self.lines.update()
    }
}

/// Uses a nonsingular basis, including for vertical segments.
fn segment(from: Vector3, to: Vector3) -> Option<Matrix4x4> {
    let d = to - from;
    let length = d.length();
    if length <= 1e-6 || !length.is_finite() {
        return None;
    }
    let z = d / length;
    let helper = if z.y.abs() < 0.99 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
    let x = helper.cross(z).normalize();
    let y = z.cross(x);
    Some(Matrix4x4::from_rows([x.extend(0.), y.extend(0.), d.extend(0.), from.extend(1.)]))
}

struct Instances {
    geometry: Arc<Primitive>,
    proxies: Vec<PrimitiveProxy>,
    used: usize,
}
impl Instances {
    fn new(stage: &Stage, shape: Shape) -> Result<Self> {
        let geometry = Primitive::new(&stage.card.resources, &shape).map_err(|e| AppError::refused(e.to_string()))?;
        Ok(Self { geometry, proxies: vec![], used: 0 })
    }
    fn put(&mut self, stage: &Stage, world: Matrix4x4, color: Color) {
        if let Some(proxy) = self.proxies.get(self.used) {
            let old = proxy.look();
            if old.world != world || old.material.color != color || !old.visible {
                proxy.change(|l| {
                    l.world = world;
                    l.visible = true;
                    l.material.color = color;
                    l.highlight = color;
                });
            }
        } else {
            let look = PrimitiveLook { world, can_be_clicked: false, ..PrimitiveLook::new(color) };
            self.proxies.push(PrimitiveProxy::new(&stage.overlay, &self.geometry, look));
        }
        self.used += 1;
    }
    fn line(&mut self, stage: &Stage, a: Vector3, b: Vector3, color: Color) {
        if let Some(matrix) = segment(a, b) {
            self.put(stage, matrix, color)
        }
    }
    fn finish(&mut self) {
        for proxy in &self.proxies[self.used..] {
            if !proxy.look().visible {
                break;
            }
            proxy.change(|l| l.visible = false);
        }
        self.used = 0;
    }
}

pub(super) struct Overlay {
    lines: Instances,
    joints: Instances,
    centers: Vec<(usize, Vector3)>,
    radius: f32,
}

struct Sample<'a> {
    clip: &'a EditableClip,
    frame: f32,
    color: Color,
    radius: f32,
    main: bool,
}

impl Overlay {
    pub fn new(stage: &Stage) -> Result<Self> {
        Ok(Self {
            lines: Instances::new(stage, Shape::lines([[Vector3::ZERO, Vector3::UNIT_Z]]))?,
            joints: Instances::new(stage, Shape::solid_sphere(1., 6, 8))?,
            centers: vec![],
            radius: 0.,
        })
    }
    pub fn draw(
        &mut self,
        stage: &Stage,
        style: &Style,
        skeleton: &SkeletonData,
        motion: &super::prepare::Motion,
        frame: f32,
    ) {
        let clip = &motion.edited;
        let ghost = motion.ghost.as_deref();
        let paths = &motion.paths;
        self.centers.clear();
        self.radius = paths.radius;
        if style.path && clip.effective_root_motion().is_some() {
            let root = clip.root_matrix(frame);
            let here = root.translation();
            let facing = (-Vector3::UNIT_Z).transform_normal(&root) * 0.3;
            let side = clip.up_axis().cross(facing) * 0.25;
            let color = if style.main == Some(ROOT) { SELECTED } else { PATH };
            self.lines.line(stage, here, here + facing, color);
            for offset in [side, -side] {
                self.lines.line(stage, here + facing, here + facing * 0.7 + offset, color)
            }
        }
        if style.skeleton {
            let radius = if style.joints { paths.radius } else { 0. };
            if let Some(clip) = ghost {
                let frame = frame.min((clip.frame_count() - 1) as f32);
                self.sample(
                    stage,
                    style,
                    skeleton,
                    Sample { clip, frame, color: COMPARE, radius: radius * 0.7, main: false },
                );
            }
            for k in 1..=style.count {
                let fade = 1. - 0.22 * (k - 1) as f32;
                let step = (style.step * k) as f32;
                for (at, rgb) in [(frame - step, [255., 120., 90.]), (frame + step, [110., 235., 140.])] {
                    if at < 0. || at > (clip.frame_count() - 1) as f32 {
                        continue;
                    }
                    let [r, g, b] = rgb.map(|v| (v * fade) as u8);
                    self.sample(
                        stage,
                        style,
                        skeleton,
                        Sample { clip, frame: at, color: [r, g, b, 255], radius: 0., main: false },
                    );
                }
            }
            self.sample(stage, style, skeleton, Sample { clip, frame, color: BONE, radius, main: true });
        }
        self.lines.finish();
        self.joints.finish();
    }
    fn sample(&mut self, stage: &Stage, style: &Style, skeleton: &SkeletonData, sample: Sample) {
        let root = root(sample.clip, sample.frame, style.travel);
        let mut pose = sample.clip.model_pose(skeleton, sample.frame);
        for bone in &mut pose {
            bone.translation = bone.translation.transform(&root)
        }
        for (i, bone) in pose.iter().enumerate() {
            if style.hidden.contains(&(i as i32)) {
                continue;
            }
            let p = bone.translation;
            let selected = sample.main && style.selected.contains(&(i as i32));
            let color = if selected { SELECTED } else { sample.color };
            if let Some(parent) = skeleton.bones[i].parent.and_then(|index| pose.get(index)) {
                self.lines.line(stage, parent.translation, p, color);
            }
            if sample.radius > 0. {
                let r = if selected { sample.radius * 1.6 } else { sample.radius };
                let world = Matrix4x4::from_scale(Vector3::ONE * r) * Matrix4x4::from_translation(p);
                self.joints.put(stage, world, color)
            }
            if sample.main {
                self.centers.push((i, p));
                if style.main == Some(i as i32) {
                    for axis in AXES {
                        self.lines.line(
                            stage,
                            p,
                            p + axis.rotate(bone.rotation).transform_normal(&root) * 0.08,
                            SELECTED,
                        )
                    }
                }
            }
        }
    }
    pub fn pick(&self, view: &CameraView, right: Vector3, point: Vector2, dpi: f32) -> Option<i32> {
        let mut best = None;
        let mut score = f32::MAX;
        for &(i, p) in &self.centers {
            let (at, visible) = view.world_to_screen(p);
            if !visible || at.x == -100000. {
                continue;
            }
            let (edge, _) = view.world_to_screen(p + right * self.radius);
            let radius = if edge.x == -100000. { 0. } else { (edge - at).length() };
            let distance = (at - point).length();
            if distance > (10. * dpi).max(radius) {
                continue;
            }
            let rank = distance + (view.position - p).length() * 0.01;
            if rank < score {
                score = rank;
                best = Some(i as i32)
            }
        }
        best
    }
}

#[test]
fn segment_maps_endpoints_even_when_vertical() {
    let a = Vector3::new(1., 2., 3.);
    for b in [Vector3::ZERO, a + Vector3::UNIT_Y, a - Vector3::UNIT_Y, a + Vector3::UNIT_X] {
        let matrix = segment(a, b).unwrap();
        assert_eq!(Vector3::ZERO.transform(&matrix), a);
        assert_eq!(Vector3::UNIT_Z.transform(&matrix), b);
        assert!(matrix.invert().is_some());
    }
    assert!(segment(a, a).is_none());
}
