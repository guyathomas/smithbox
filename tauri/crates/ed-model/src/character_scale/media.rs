//! Fields measured in world units, excluding normals, rotation and scale.
use super::havok::{mul, xyz};
use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, ProjectType, Result};
use sb_scripts::tae::Tae;
use sb_settings::Assets;
use std::collections::BTreeMap;

pub fn model(flver: &mut Flver2, scale: f32) -> usize {
    let change = |v: &mut sb_io::Vector3| *v = xyz(*v, scale);
    change(&mut flver.header.bounding_box_min);
    change(&mut flver.header.bounding_box_max);
    for node in &mut flver.nodes {
        change(&mut node.translation);
        change(&mut node.bounding_box_min);
        change(&mut node.bounding_box_max);
    }
    for dummy in &mut flver.dummies {
        change(&mut dummy.position);
    }
    let oriented = flver.header.version >= 0x2001a;
    let mut count = 0;
    for mesh in &mut flver.meshes {
        if let Some(bb) = &mut mesh.bounding_box {
            change(&mut bb.min);
            if oriented {
                change(&mut bb.unk);
            } else {
                change(&mut bb.max);
            }
        }
        for vertex in &mut mesh.vertices {
            change(&mut vertex.position);
        }
        count += mesh.vertices.len();
    }
    count
}

pub type Distances = BTreeMap<i32, Vec<usize>>;
const FIELDS: [&str; 6] = [
    "ReferenceDist",
    "EnableRangeMin",
    "EnableRangeMax",
    "ArriveDistFromTarget",
    "GroundOffsetAtEventStart",
    "GroundOffsetAtEventEnd",
];

pub fn distances(game: ProjectType) -> Result<Distances> {
    let path = Assets::path("TAE").join(game.folder()).join("Defs/Character.xml");
    if !path.exists() {
        return Ok(Distances::new());
    }
    offsets(&std::fs::read_to_string(path)?)
}

// TimeActDistanceOffsets only needs the layout. Some game templates contain
// symbolic defaults that require the editor's enum bank. Their size is known.
fn offsets(xml: &str) -> Result<Distances> {
    let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}'))
        .map_err(|e| AppError::invalid(format!("Invalid TAE template: {e}")))?;
    let mut found = Distances::new();
    'event: for action in doc.root_element().children().filter(|n| n.has_tag_name("action")) {
        let Some(id) = action.attribute("id").and_then(|id| id.trim().parse().ok()) else { continue };
        let mut at = 0usize;
        let mut fields = Vec::new();
        for p in action.children().filter(roxmltree::Node::is_element) {
            let kind = p.tag_name().name();
            let bytes = match kind {
                "b" | "u8" | "s8" => 1,
                "u16" | "s16" => 2,
                "u32" | "s32" | "f32" => 4,
                "u64" | "s64" | "f64" | "f32grad" => 8,
                "aob" => match p.attribute("length").and_then(|v| v.trim().parse::<usize>().ok()) {
                    Some(v) => v,
                    None => continue 'event,
                },
                _ => continue 'event,
            };
            if kind == "f32" && p.attribute("name").is_some_and(|n| FIELDS.contains(&n)) {
                fields.push(at);
            }
            let Some(next) = at.checked_add(bytes) else { continue 'event };
            at = next;
        }
        if !fields.is_empty() {
            found.insert(id, fields);
        }
    }
    Ok(found)
}

#[test]
fn unknown_fields_skip_the_whole_action() {
    let xml = r#"<action_template>
      <action id="1"><f32 name="ReferenceDist"/><opaque/></action>
      <action id="2"><aob/><f32 name="ReferenceDist"/></action>
      <action id="3"><aob length="12"/><f32grad/><f32 name="ReferenceDist"/></action>
    </action_template>"#;
    assert_eq!(offsets(xml).unwrap(), Distances::from([(3, vec![20])]));
}

pub fn time_act(tae: &mut Tae, distances: &Distances, scale: f32) -> usize {
    let mut count = 0;
    for event in tae.animations.iter_mut().flat_map(|a| &mut a.events) {
        let Some(offsets) = distances.get(&event.event_type) else { continue };
        for &at in offsets {
            let Some(bytes) = event.parameter_bytes.get_mut(at..at.saturating_add(4)) else { continue };
            let Ok(raw) = <[u8; 4]>::try_from(&*bytes) else { continue };
            let value = if tae.big_endian { f32::from_be_bytes(raw) } else { f32::from_le_bytes(raw) };
            let next = mul(value, scale);
            if next.to_bits() == value.to_bits() {
                continue;
            }
            let encoded = if tae.big_endian { next.to_be_bytes() } else { next.to_le_bytes() };
            bytes.copy_from_slice(&encoded);
            count += 1;
        }
    }
    count
}
