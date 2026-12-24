//! That the same renderables are drawn as by the C#, in the same order and batches, and that shaders get the same bytes.
//! The files are made by `parity-app/Generators/RendererSceneCore.cs`. No graphics card is needed.

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_settings::RenderFilter;
use sb_viewport::{BoundingBox, DisplayGroups, DisplayMask, DrawGroups, Frustum};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use wgpu::util::DrawIndexedIndirectArgs;
use wgpu::IndexFormat;

use super::draw_list::{Batches, Queue};
use super::render_key::RenderKey;
use super::scene::Traits;
use super::visibility::{queue_depth_casters, queue_shadow_casters, queue_view, signature, Shown};
use super::{DrawOrder, InstanceData, InstancePool, Look, Part, View};

macro_rules! lines {
    ($name:literal) => {
        lines(include_str!(concat!("../../tests/fixtures/scene_core/", $name, ".jsonl")))
    };
}

fn lines<T: DeserializeOwned>(text: &str) -> Vec<T> {
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))).collect()
}

fn floats<const N: usize>(bits: [u32; N]) -> [f32; N] {
    bits.map(f32::from_bits)
}

fn matrix(bits: [u32; 16]) -> Matrix4x4 {
    let v = floats(bits);
    Matrix4x4::from_rows([0, 4, 8, 12].map(|i| Vector4::new(v[i], v[i + 1], v[i + 2], v[i + 3])))
}

#[test]
fn keys_from_back_to_front() {
    let cases: Vec<(u32, u64)> = lines!("back_to_front");
    assert!(cases.len() > 100);
    for (distance, key) in cases {
        let distance = f32::from_bits(distance);
        assert_eq!(RenderKey::back_to_front(distance), RenderKey(key), "{distance}");
    }
}

#[test]
fn tints() {
    let cases: Vec<([u32; 4], [u32; 2])> = lines!("tints");
    assert!(cases.len() >= 100);
    for (tint, packed) in cases {
        assert_eq!(InstanceData::pack_tint(floats(tint)), packed, "{tint:x?}");
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Instance {
    #[serde(rename_all = "PascalCase")]
    Bytes {
        world: [u32; 16],
        rest: [u32; 8],
        bytes: String,
    },
    Constants([u32; 4]),
}

#[test]
fn instance_bytes() {
    let cases: Vec<Instance> = lines!("instances");
    assert_eq!(cases.len(), 9);
    for case in cases {
        match case {
            Instance::Bytes { world, rest, bytes } => {
                let [material, first_bone, skin, entity, lighting_set, fade, tint @ ..] = rest;
                let (world, fade) = (matrix(world), f32::from_bits(fade));
                let data = InstanceData { world, material, first_bone, skin, entity, lighting_set, fade, tint };
                let hex: String = data.to_bytes().iter().map(|byte| format!("{byte:02X}")).collect();
                assert_eq!(hex, bytes);
            }
            Instance::Constants(expected) => {
                let constants = [
                    InstanceData::LIGHTMAP,
                    InstanceData::MISSING_LIGHTMAP,
                    InstanceData::SKIN_KIND,
                    InstanceData::NO_SHADOW_MATERIAL,
                ];
                assert_eq!(constants, expected);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Thing {
    bounds: [f32; 6],
    order: String,
    filter: i32,
    groups: usize,
    visible: bool,
    hidden_in_wireframe: bool,
    glows: bool,
    selects: i32,
    pipeline: i32,
    /// For picking, shadows, depth and wireframe, or -1
    special: [i32; 4],
    grass: bool,
    wide: bool,
    geometry: u32,
    arguments: [u32; 5],
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    kind: String,
    filter: i32,
    display: Display,
    #[serde(default)]
    culling: bool,
    #[serde(default)]
    prepass: bool,
    #[serde(default)]
    look: String,
    #[serde(default)]
    eye: [u32; 3],
    #[serde(default)]
    glows: bool,
    #[serde(default)]
    excluded: Vec<i32>,
    frustums: Vec<[u32; 16]>,
    lists: Vec<List>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Display {
    mask: Option<Vec<u32>>,
    maps: BTreeMap<u32, Vec<u32>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct List {
    slots: Vec<u32>,
    /// Pipeline, whether it is grass, whether it has 32-bit indices, geometry, and how many draws
    batches: Vec<[i32; 5]>,
    /// The batches that the copies come before, or -1
    depth: i32,
    colour: i32,
}

impl Display {
    fn groups(self) -> DisplayGroups {
        let mask = |groups| DisplayMask { groups, ..Default::default() };
        let overrides = self.maps.into_iter().map(|(map, groups)| (map, mask(groups))).collect();
        DisplayGroups { mask: self.mask.map(mask), overrides }
    }
}

/// As `Groups` in the generator
fn draw_groups() -> Vec<Option<Arc<DrawGroups>>> {
    let groups = |words: [u32; 2]| DrawGroups { groups: Some(words.to_vec()), ..Default::default() };
    [
        None,
        Some(DrawGroups::default()),
        Some(groups([1, 0])),
        Some(groups([2, 0])),
        Some(groups([0, 4])),
        Some(groups([0, 0])),
        Some(DrawGroups { zero_groups_hidden: true, ..groups([0, 0]) }),
        Some(DrawGroups { map: Some(0), ..groups([1, 0]) }),
        Some(DrawGroups { map: Some(1), ..groups([0, 4]) }),
        Some(DrawGroups { is_character: true, ..groups([2, 4]) }),
    ]
    .map(|groups| groups.map(Arc::new))
    .to_vec()
}

fn traits(things: &[Thing]) -> Vec<Traits> {
    let groups = draw_groups();
    let traits = things.iter().map(|thing| {
        let [a, b, c, d, e, f] = thing.bounds;
        let order = match thing.order.as_str() {
            "DepthPrepass" => DrawOrder::DepthPrepass,
            "Opaque" => DrawOrder::Opaque,
            "BeforeTransparent" => DrawOrder::BeforeTransparent,
            "Transparent" => DrawOrder::Transparent,
            "ScreenEffect" => DrawOrder::ScreenEffect,
            "OnTop" => DrawOrder::OnTop,
            other => panic!("{other}"),
        };
        let is_prepass = order == DrawOrder::DepthPrepass;
        let key = |pipeline: i32| {
            RenderKey::grouped(is_prepass, thing.pool(), pipeline as u32, thing.format(), thing.geometry)
        };
        Traits {
            bounds: BoundingBox::new(Vector3::new(a, b, c), Vector3::new(d, e, f)),
            key: key(thing.pipeline),
            depth_key: key(thing.special[1].max(thing.special[2])),
            groups: groups[thing.groups].clone(),
            filter: RenderFilter(thing.filter),
            order,
            is_drawn: thing.visible,
            casts_shadow: thing.special[1] >= 0,
            has_depth: thing.special[2] >= 0,
            can_glow: thing.glows,
            hidden_in_wireframe: thing.hidden_in_wireframe,
        }
    });
    traits.collect()
}

impl Thing {
    fn pool(&self) -> InstancePool {
        if self.grass {
            InstancePool::Grass
        } else {
            InstancePool::Meshes
        }
    }

    fn format(&self) -> IndexFormat {
        if self.wide {
            IndexFormat::Uint32
        } else {
            IndexFormat::Uint16
        }
    }

    fn arguments(&self) -> DrawIndexedIndirectArgs {
        let [index_count, instance_count, first_index, base_vertex, first_instance] = self.arguments;
        DrawIndexedIndirectArgs {
            index_count,
            instance_count,
            first_index,
            base_vertex: base_vertex as i32,
            first_instance,
        }
    }
}

/// Compares what is in a queue with a list of the C#. `special` is the pipeline that is used where there is one, which all
/// have in a map of the depth.
fn check(what: &str, things: &[Thing], queue: &mut Queue, special: Option<usize>, is_depth: bool, expected: &List) {
    let keys: BTreeMap<u32, RenderKey> = queue.draws.iter().map(|(key, slot)| (*slot, *key)).collect();
    let mut batches: Batches<[i32; 4]> = Batches::default();
    let draw = |slot: u32| {
        let thing = &things[slot as usize];
        let special = special.map(|special| thing.special[special]).filter(|&pipeline| pipeline >= 0);
        assert!(special.is_some() || !is_depth, "{what}: {slot}");
        let kind =
            [special.unwrap_or(thing.pipeline), i32::from(thing.grass), i32::from(thing.wide), thing.geometry as i32];
        Some((kind, thing.arguments()))
    };
    batches.fill(&mut queue.draws, draw, |a, b| a == b, |kind| kind);
    assert!(queue.draws.is_empty());

    let drawn: Vec<([i32; 4], Vec<u32>)> = batches
        .batches
        .iter()
        .map(|batch| {
            (batch.state, batches.arguments[batch.draws.clone()].iter().map(|draw| draw.first_instance).collect())
        })
        .collect();
    let mut rest = expected.slots.iter().copied();
    let mut in_csharp: Vec<([i32; 4], Vec<u32>)> = expected
        .batches
        .iter()
        .map(|&[pipeline, grass, wide, geometry, count]| {
            ([pipeline, grass, wide, geometry], rest.by_ref().take(count as usize).collect())
        })
        .collect();
    if is_depth {
        // The C# has them in the order of the main pipelines, and in more batches. Here all that are alike are together.
        let mut alike: BTreeMap<[i32; 4], Vec<u32>> = BTreeMap::new();
        in_csharp.into_iter().for_each(|(state, slots)| alike.entry(state).or_default().extend(slots));
        alike.values_mut().for_each(|slots| slots.sort_unstable());
        in_csharp = alike.into_iter().collect();
        in_csharp.sort_by_key(|(_, slots)| keys[&slots[0]]);
    } else if things.len() > 16 {
        // The C# gives no order to draws with the same key if there are many
        for (_, slots) in &mut in_csharp {
            slots.chunk_by_mut(|a, b| keys[a] == keys[b]).for_each(|slots| slots.sort_unstable());
        }
    }
    assert_eq!(drawn, in_csharp, "{what}");
    for draw in &batches.arguments {
        assert_eq!(draw.as_bytes(), things[draw.first_instance as usize].arguments().as_bytes());
    }

    let end = drawn.len();
    let place = |batch: i32| usize::try_from(batch).unwrap_or(end);
    let lengths =
        [Part::All, Part::Opaque, Part::Transparent, Part::ScreenEffects].map(|part| batches.part(part).len());
    let (depth, colour) = (place(expected.depth), place(expected.colour));
    assert_eq!(lengths, [end, depth, colour - depth, end - colour], "{what}");
}

fn check_lists(things: Vec<Thing>, cases: Vec<Case>) {
    let all = traits(&things);
    let mut drawn = 0;
    for (number, case) in cases.into_iter().enumerate() {
        let what = format!("{} {} {}", case.kind, case.look, number + 1);
        let display = case.display.groups();
        let shown = || Shown::new(RenderFilter(case.filter), &display);
        let frustums: Vec<Frustum> = case.frustums.iter().map(|&bits| Frustum::new(&matrix(bits))).collect();
        drawn += case.lists.iter().map(|list| list.slots.len()).sum::<usize>();
        match case.kind.as_str() {
            "View" => {
                let (look, special) = match case.look.as_str() {
                    "Shaded" => (Look::Shaded, None),
                    "Wireframe" => (Look::Wireframe, Some(3)),
                    // The C# draws what has no pipeline for it as ever. The order is the same.
                    "Picking" => (Look::Picking, Some(0)),
                    other => panic!("{other}"),
                };
                let [x, y, z] = floats(case.eye);
                let view = View {
                    frustum: frustums[0],
                    eye: Vector3::new(x, y, z),
                    culling: case.culling,
                    depth_prepass: case.prepass,
                    look,
                };
                let mut queue = Queue::default();
                queue_view(&all, shown(), &view, &mut queue);
                // The C# also counts those that the wireframe view hides afterwards
                if look != Look::Wireframe {
                    assert_eq!(queue.can_glow, case.glows, "{what}");
                }
                check(&what, &things, &mut queue, special, false, &case.lists[0]);
                if let Some(overlay) = case.lists.get(1) {
                    let is_wireframe = look == Look::Wireframe;
                    let view = View { look: if is_wireframe { Look::Shaded } else { look }, ..view };
                    queue_view(&all, shown(), &view, &mut queue);
                    let special = special.filter(|_| !is_wireframe);
                    check(&format!("{what}, overlay"), &things, &mut queue, special, false, overlay);
                }
            }
            "Shadow" => {
                let mut queues: [Queue; 4] = Default::default();
                let mut each: Vec<&mut Queue> = queues.iter_mut().collect();
                queue_shadow_casters(&all, shown(), &frustums, case.culling, &mut each);
                assert!(queues[frustums.len()..].iter().all(|queue| queue.draws.is_empty()));
                for (queue, expected) in queues.iter_mut().zip(&case.lists) {
                    check(&what, &things, queue, Some(1), true, expected);
                }
            }
            "Depth" => {
                let is_excluded = |slot: u32| case.excluded.contains(&things[slot as usize].selects);
                let mut queue = Queue::default();
                queue_depth_casters(&all, shown(), &frustums[0], is_excluded, &mut queue);
                check(&what, &things, &mut queue, Some(2), true, &case.lists[0]);
            }
            other => panic!("{other}"),
        }
    }
    assert!(drawn > 250, "only {drawn}");
}

#[test]
fn lists_of_a_large_scene() {
    check_lists(lines!("large_scene"), lines!("large_lists"));
}

/// Here the order of the C# is known for equal keys too, which pipelines don't share
#[test]
fn lists_of_a_small_scene() {
    check_lists(lines!("small_scene"), lines!("small_lists"));
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    slot: usize,
    visible: bool,
    r#move: f32,
    filter: i32,
    display: Display,
    changed: bool,
}

#[test]
fn shadow_caster_signatures() {
    let mut all = traits(&lines!("small_scene"));
    let steps: Vec<Step> = lines!("signatures");
    let mut last = None;
    for (number, step) in steps.into_iter().enumerate() {
        if number > 0 {
            all[step.slot].is_drawn = step.visible;
            all[step.slot].bounds.max.y += step.r#move;
        }
        let display = step.display.groups();
        let now = signature(&all, Shown::new(RenderFilter(step.filter), &display));
        assert_eq!(last.is_some_and(|last| last != now), step.changed, "step {number}");
        last = Some(now);
    }
}
