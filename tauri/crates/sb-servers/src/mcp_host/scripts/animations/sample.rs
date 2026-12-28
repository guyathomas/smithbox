use super::*;
use sb_io::Vector3;
use sb_resources::animation_data::{Clip, SkeletonData};

fn round(value: f32) -> f32 {
    if value.abs() < 1e8 {
        (value * 10_000.).round_ties_even() / 10_000.
    } else {
        value
    }
}
fn number(value: f32) -> Value {
    serde_json::from_str(&sb_params::format_f32(round(value))).unwrap_or(Value::Null)
}
pub(super) fn position(v: Vector3) -> String {
    vector(&[v.x, v.y, v.z].map(round))
}

fn root_motion(clip: &Clip) -> Option<Value> {
    let root = clip.root_motion.as_ref()?;
    let end = root.sample(clip.duration, Default::default());
    let mut previous = root.sample_raw(0.).xyz();
    let mut travelled = 0.;
    for i in 1..=60 {
        let next = root.sample_raw(clip.duration * i as f32 / 60.).xyz();
        travelled += previous.distance(next);
        previous = next;
    }
    Some(json!({"end":position(end.translation()),"turn":number(end.m13.atan2(end.m33)*180./std::f32::consts::PI),
      "travelled":number(travelled)}))
}

fn samples(c: &ToolCall, name: &str, skeleton: &SkeletonData, clip: &Clip) -> ToolResult<Value> {
    let Some(bones) = c.value("bones").as_array().filter(|v| !v.is_empty()) else { return Ok(Value::Null) };
    let times = if let Some(times) = c.value("times").as_array().filter(|v| !v.is_empty()) {
        times
            .iter()
            .take(32)
            .map(|v| {
                v.as_f64()
                    .map(|x| x as f32)
                    .filter(|x| x.is_finite())
                    .ok_or_else(|| ToolError::new("Animation times must be finite numbers in seconds."))
            })
            .collect::<ToolResult<Vec<_>>>()?
    } else {
        vec![0., clip.duration / 2., clip.duration]
    };
    // Each input name expands to many transforms. Bound that expansion
    // even for a short, repeated bone name in a large loopback request.
    if bones.len().saturating_mul(times.len()) > super::super::super::http::MAX_REQUEST / 300 {
        return Err(ToolError::new("Too many bone samples. Request fewer bones or times."));
    }
    let mut items = Vec::with_capacity(bones.len());
    for bone in bones {
        let bone = bone.as_str().unwrap_or_default();
        let (index, bone) =
            skeleton.bones.iter().enumerate().find(|(_, b)| b.name.eq_ignore_ascii_case(bone.trim())).ok_or_else(
                || ToolError::new(format!("{name}'s skeleton has no bone '{bone}'. Use get_animation_skeleton.")),
            )?;
        let track = clip.track_of(index);
        let at:Vec<_>=times.iter().map(|&t|{
           let frame=if clip.frame_duration>0.{t.max(0.).min(clip.duration)/clip.frame_duration}else{0.};
           let x=track.map_or(bone.reference_pose,|track|clip.sample(track,frame));
           let r=x.rotation;
           json!({"time":number(t),"translation":position(x.translation),"rotation":vector(&[r.x,r.y,r.z,r.w].map(round)),
               "scale":position(x.scale)})
       }).collect();
        items.push(json!({"bone":bone.name,"animated":track.is_some(),"at":at}));
    }
    Ok(Value::Array(items))
}

pub(super) fn get_animation(c: &ToolCall) -> ToolResult<Value> {
    let files = Files::read(c)?;
    let Files { data, .. } = &files;
    let character = &data.character;
    let name = c
        .trimmed("animation")
        .ok_or_else(|| ToolError::new("An animation (name or ID) is required. Use list_animations."))?;
    let source = data
        .clips
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .or_else(|| name.parse::<i64>().ok().and_then(|id| data.clips.iter().find(|s| s.animation_id == id)))
        .ok_or_else(|| ToolError::new(format!("{} has no animation '{name}'. Use list_animations.", character.name)))?;
    let clip = data
        .clip(source)
        .ok_or_else(|| ToolError::new(format!("{} could not be read. Check the Smithbox log.", source.name)))?;
    let skeleton = character.skeleton();
    let rate = if clip.frame_duration > 0. { 1. / clip.frame_duration } else { 0. };
    let events = data.time_acts.events(source.animation_id).map(|events| {
        events
            .iter()
            .take(200)
            .map(|e| {
                json!({
                    "type":e.event_type,"name":data.time_acts.event_name(e.event_type),"start":number(e.start),
                    "end":(!e.is_open_ended).then(||number(e.end))
                })
            })
            .collect::<Vec<_>>()
    });
    let imported = data
        .time_acts
        .imported_from(source.animation_id)
        .map(|id| ed_animation::names::animation_name(character.game(), id));
    let edited = files.edited(&source.name);
    Ok(
        json!({"character":character.name,"animation":source.name,"id":source.animation_id,"binder":source.binder.file_name(),
           "duration":number(clip.duration),"frameRate":number(rate),"frames":clip.frame_count,
           "blend":format!("{:?}",clip.blend_mode),
           "compression":if clip.is_spline(){"spline"}else{"interleaved or quantized"},
           "animatedBones":clip.bone_tracks().flatten().count(),"skeletonBones":skeleton.bones.len(),
           "rootMotion":root_motion(&clip),"behavior":files.used(source.animation_id),"importsEventsFrom":imported,"events":events,
           "edited":edited.then_some(true),
           "note":edited.then_some("The Animation Editor has unsaved or unexported edits to this animation; these values are the files'."),
           "samples":samples(c,&character.name,skeleton,&clip)?}),
    )
}
