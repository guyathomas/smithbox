//! Moves a clip from one skeleton to another.
//!
//! Bones are paired by their names. Each bone then turns away from its reference pose in model space as far as its pair does, whatever the
//! axes of the two are. So where the target has fewer bones in a chain, those after it still face the same way. Bones keep the
//! lengths of the target, and only how far the source moves them from its reference pose is added.

use std::collections::HashMap;
use std::sync::LazyLock;

use fancy_regex::Regex;
use sb_anim::QsTransform;
use sb_io::encoding::to_lower_invariant;
use sb_io::{Error, Quaternion, Result, Vector3, Vector4};
use sb_resources::animation_data::{BlendMode, SkeletonData};

use super::pose::{parent, parent_pose, rest_pose, to_parent};
use super::root::top_bones;
use super::timing::check_size;
use super::{divide, ClipFrames, EditableClip};

/// How a bone got its pair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RetargetMatch {
    /// It has none, and stays in its reference pose.
    #[default]
    None,
    /// The same name in any case.
    Exact,
    /// The same [`name_key`].
    Name,
    /// The bone of the other side has a pair, and this one gets the other side of that.
    Mirror,
    /// By hand.
    Manual,
}

/// The pair of each bone of the target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetargetMap {
    /// Bones of the source.
    pub sources: Vec<Option<usize>>,
    pub kinds: Vec<RetargetMatch>,
}

impl RetargetMap {
    /// Without any pairs.
    pub fn new(target_bones: usize) -> Self {
        Self { sources: vec![None; target_bones], kinds: vec![RetargetMatch::None; target_bones] }
    }

    pub fn mapped_count(&self) -> usize {
        self.sources.iter().flatten().count()
    }

    pub fn count(&self, kind: RetargetMatch) -> usize {
        self.kinds.iter().filter(|&&own| own == kind).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetargetSettings {
    /// How large the target is compared to the source: [`auto_scale`].
    pub scale: f32,
    /// Whether the root motion comes along.
    pub root_motion: bool,
    /// Moves the [`master_bones`] and all with them, in model space.
    pub master_offset: Vector3,
    /// Also moves them up or down so that they are at the height of the reference pose in the first frame. A clip that starts in the
    /// air comes down to the ground.
    pub level_first_frame: bool,
}

impl Default for RetargetSettings {
    fn default() -> Self {
        Self { scale: 1.0, root_motion: true, master_offset: Vector3::ZERO, level_first_frame: false }
    }
}

/// What different names for the same bone have in common: `L Thigh`, `L_Thigh` and `Bip01 Thigh_L` are `l:thigh`, `Spine1` is `:spine1`.
pub fn name_key(name: &str) -> String {
    static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^bip0*\d+[ _]?").unwrap());
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(l|r|left|right)[ _\-.](.+)$").unwrap());
    static AFTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(.+)[ _\-.](l|r|left|right)$").unwrap());

    let name = PREFIX.replace(name.trim(), "");
    // No match can fail, as none of them looks back or ahead
    let parts = |regex: &Regex, side: usize, rest: usize| {
        let found = regex.captures(&*name).ok().flatten()?;
        Some((found[side][..1].to_owned(), found[rest].to_owned()))
    };
    let (side, rest) =
        parts(&BEFORE, 1, 2).or_else(|| parts(&AFTER, 2, 1)).unwrap_or_else(|| (String::new(), name.to_string()));
    to_lower_invariant(&format!("{side}:{}", rest.replace([' ', '_', '-', '.'], "")))
}

/// That of the bone on the other side, or the same for one in the middle.
fn mirror_key(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("l:") {
        format!("r:{rest}")
    } else if let Some(rest) = key.strip_prefix("r:") {
        format!("l:{rest}")
    } else {
        key.to_owned()
    }
}

/// Pairs all bones that it can. First those by hand, `manual`, from a name in the target to one in the source or to nothing if
/// the bone is to have no pair. Then by name, by [`name_key`] and by the other side. Only by hand can a bone of the source be
/// the pair of several.
pub fn auto_map(source: &SkeletonData, target: &SkeletonData, manual: &HashMap<String, String>) -> RetargetMap {
    let mut map = RetargetMap::new(target.bones.len());
    let mut used = vec![false; source.bones.len()];
    let mut by_name = HashMap::new();
    let mut by_key = HashMap::new();
    let source_keys: Vec<_> = source.bones.iter().map(|bone| name_key(&bone.name)).collect();
    for (index, bone) in source.bones.iter().enumerate() {
        by_name.entry(to_lower_invariant(&bone.name)).or_insert(index);
        by_key.entry(&*source_keys[index]).or_insert(index);
    }
    let target_keys: Vec<_> = target.bones.iter().map(|bone| name_key(&bone.name)).collect();
    let mut target_by_key = HashMap::new();
    for (index, key) in target_keys.iter().enumerate() {
        target_by_key.entry(&**key).or_insert(index);
    }

    for (index, bone) in target.bones.iter().enumerate() {
        let Some(from) = manual.get(&bone.name) else { continue };
        let from = (!from.is_empty()).then(|| by_name.get(&to_lower_invariant(from)).copied());
        if from == Some(None) {
            continue;
        }
        map.sources[index] = from.flatten();
        map.kinds[index] = RetargetMatch::Manual;
        if let Some(from) = from.flatten() {
            used[from] = true;
        }
    }

    // Pairs by their place in the skeleton were tried in C#, and joined bones that have nothing to do with each other
    for kind in [RetargetMatch::Exact, RetargetMatch::Name, RetargetMatch::Mirror] {
        for (index, bone) in target.bones.iter().enumerate() {
            if map.kinds[index] != RetargetMatch::None {
                continue;
            }
            let key = &target_keys[index];
            let from = match kind {
                RetargetMatch::Exact => by_name.get(&to_lower_invariant(&bone.name)).copied(),
                RetargetMatch::Name => by_key.get(&**key).copied(),
                _ => {
                    let other = target_by_key.get(&*mirror_key(key)).filter(|_| mirror_key(key) != *key);
                    let other = other.and_then(|&other| map.sources[other]);
                    other.and_then(|other| by_key.get(&*mirror_key(&source_keys[other])).copied())
                }
            };
            if let Some(from) = from.filter(|&from| !used[from]) {
                used[from] = true;
                map.sources[index] = Some(from);
                map.kinds[index] = kind;
            }
        }
    }
    map
}

/// How large the target is compared to the source, by the height of the topmost pair that is above the ground in both, usually the
/// pelvis. Without one by the heights of the skeletons, and 1 if they have none.
pub fn auto_scale(source: &SkeletonData, target: &SkeletonData, map: &RetargetMap) -> f32 {
    let height = |rest: &[QsTransform]| rest.iter().map(|bone| bone.translation.y).fold(f32::NEG_INFINITY, f32::max);
    let (source_rest, target_rest) = (rest_pose(source), rest_pose(target));
    let (source_height, target_height) = (height(&source_rest), height(&target_rest));
    let depth = |bone: usize| std::iter::successors(Some(bone), |&bone| parent(target, bone)).take(1000).count();
    let heights = map.sources.iter().enumerate().filter_map(|(bone, from)| {
        let (own, other) = (target_rest[bone].translation.y, source_rest[(*from)?].translation.y);
        (own >= 0.05 * target_height && other >= 0.05 * source_height).then(|| (depth(bone), own / other))
    });
    // The first of several
    match heights.min_by_key(|(depth, _)| *depth) {
        Some((_, scale)) => scale,
        None if source_height > 1e-4 && target_height > 1e-4 => target_height / source_height,
        None => 1.0,
    }
}

/// The bones with a pair that the template has no track for, so that they stay in the reference pose.
pub fn untracked_matches(map: &RetargetMap, template: &EditableClip) -> Vec<usize> {
    let tracks = template.bone_tracks(map.sources.len());
    (0..tracks.len()).filter(|&bone| map.sources[bone].is_some() && tracks[bone].is_none()).collect()
}

/// The bones that [`RetargetSettings::master_offset`] moves: those of the template that have no parent in it.
pub fn master_bones(template: &EditableClip, target: &SkeletonData) -> Vec<usize> {
    top_bones(target, &template.bone_tracks(target.bones.len()))
}

/// A clip with its keys on another skeleton. It gets the tracks of `template`, a clip of the target, so that it can be saved in its
/// place. Bones without a pair stay in their reference pose, and floats have the values of their slots. Without the source's root
/// motion it has none, or one that stands still if the template has one, as saving would keep that.
pub fn retarget(
    clip: &EditableClip,
    source: &SkeletonData,
    target: &SkeletonData,
    map: &RetargetMap,
    template: &EditableClip,
    settings: &RetargetSettings,
) -> Result<EditableClip> {
    if clip.blend_mode != BlendMode::Normal {
        return Err(Error::invalid_operation("An additive clip can't be retargeted."));
    }
    let clip = clip.baked();
    let count = clip.frame_count();
    let shape = [template.track_count(), template.frames.float_tracks];
    check_size(count, shape[0] + shape[1])?;
    let source_tracks = clip.bone_tracks(source.bones.len());
    let target_tracks = template.bone_tracks(target.bones.len());
    let (source_rest, target_rest) = (rest_pose(source), rest_pose(target));

    /// What a bone does with the way that its pair goes.
    struct Follows {
        source: usize,
        turn: Quaternion,
        scale: Vector3,
    }
    let follows = |bone: usize| {
        let source_bone = map.sources[bone].filter(|_| target_tracks[bone].is_some())?;
        let own = parent_pose(target, &target_rest, bone);
        let other = parent_pose(source, &source_rest, source_bone);
        Some(Follows {
            source: source_bone,
            turn: (own.rotation.inverse() * other.rotation).normalize(),
            scale: divide(other.scale, own.scale),
        })
    };
    let follows: Vec<_> = (0..target.bones.len()).map(follows).collect();
    let order = target.order();

    let mut transforms = Vec::with_capacity(count * shape[0]);
    let mut in_model = vec![Quaternion::IDENTITY; target.bones.len()];
    let mut local = vec![QsTransform::IDENTITY; target.bones.len()];
    for frame in 0..count {
        let pose = clip.model_pose(source, frame as f32);
        for &bone in &order {
            let rest = &target.bones[bone].reference_pose;
            let parent = parent(target, bone).map_or(Quaternion::IDENTITY, |parent| in_model[parent]);
            local[bone] = match &follows[bone] {
                None => *rest,
                Some(Follows { source: other, turn, scale }) => {
                    let turned = pose[*other].rotation * source_rest[*other].rotation.inverse();
                    let model = (turned * target_rest[bone].rotation).normalize();
                    let other_rest = &source.bones[*other].reference_pose;
                    let own = source_tracks[*other].map_or(other_rest, |track| &clip.frames.pose(frame)[track]);
                    let moved = (own.translation - other_rest.translation).rotate(*turn) * *scale * settings.scale;
                    QsTransform {
                        translation: rest.translation + moved,
                        rotation: (parent.inverse() * model).normalize(),
                        scale: rest.scale,
                    }
                }
            };
            in_model[bone] = (parent * local[bone].rotation).normalize();
        }
        transforms.extend((0..shape[0]).map(|track| {
            let bone = template.bone_of(track).filter(|&bone| bone < local.len());
            bone.map_or(QsTransform::IDENTITY, |bone| local[bone])
        }));
    }

    let float = |track: usize| {
        let slot = float_slot(&template.float_track_to_slot, track);
        slot.and_then(|slot| target.float_slots.get(slot)).map_or(0.0, |slot| slot.reference)
    };
    let floats = (0..count).flat_map(|_| (0..shape[1]).map(float)).collect();
    let motion = clip.frames.root_motion().filter(|_| settings.root_motion);
    let root_motion = match motion {
        Some(motion) => Some(motion.iter().map(|sample| (sample.xyz() * settings.scale).extend(sample.w)).collect()),
        None => template.frames.root_motion().map(|_| vec![Vector4::ZERO; count]),
    };
    let mut frames = ClipFrames::new(count, shape, transforms, floats, root_motion)?;
    move_master(&mut frames, target, &target_rest, &target_tracks, settings);

    Ok(template.without_keys(None).edited(|new| {
        new.frames = frames.into();
        new.frame_duration = clip.frame_duration;
        new.blend_mode = BlendMode::Normal;
        if motion.is_some() {
            new.up = clip.up;
            new.forward = clip.forward;
        }
    }))
}

/// The slot of a float track.
pub(super) fn float_slot(slots: &[i16], track: usize) -> Option<usize> {
    if slots.is_empty() {
        return Some(track);
    }
    usize::try_from(*slots.get(track)?).ok()
}

/// Nothing moves the parents of the bones, so in every frame it is the same way relative to them.
fn move_master(
    frames: &mut ClipFrames,
    target: &SkeletonData,
    rest: &[QsTransform],
    tracks: &[Option<usize>],
    settings: &RetargetSettings,
) {
    if settings.master_offset == Vector3::ZERO && !settings.level_first_frame {
        return;
    }
    for bone in top_bones(target, tracks) {
        let Some(track) = tracks[bone] else { continue };
        let parent = parent_pose(target, rest, bone);
        let mut offset = settings.master_offset;
        if settings.level_first_frame {
            let first = frames.pose(0)[track].translation;
            let first = parent.translation + (first * parent.scale).rotate(parent.rotation);
            offset.y += rest[bone].translation.y - first.y;
        }
        let offset = to_parent(&QsTransform { translation: Vector3::ZERO, ..parent }, offset);
        for frame in 0..frames.count {
            frames.pose_mut(frame)[track].translation += offset;
        }
    }
}
