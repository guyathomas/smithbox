use super::*;
use sb_contract::Part;
use sb_render::{
    scene_core::SelectableId,
    scene_pipeline::{face_distance, SnapDepthRequest, MAX_SNAP_GROUPS},
};
use sb_viewport::BoundingBox;
use std::collections::{HashMap, HashSet};

const NAME: &str = "maptools/snap";

#[derive(Deserialize, TS)]
pub(super) struct Snap {
    view: u32,
    preview: bool,
}

#[derive(Serialize, TS)]
pub(super) struct Report {
    total: usize,
    snapped: usize,
    limited: bool,
}

#[derive(Default)]
struct Previews(HashMap<u32, u64>);
impl Part for Previews {}

fn invalidate(p: &mut Project, view: u32) -> u64 {
    let counter = p.parts.get_or_default::<Previews>().0.entry(view).or_default();
    *counter = counter.wrapping_add(1);
    *counter
}

pub(super) fn hide(p: &mut Project, view: u32) -> Result<()> {
    invalidate(p, view);
    if scene::stage(p, view).is_ok() {
        scene::set_overlay(p, view, NAME, scene::Overlay::default())?;
    }
    Ok(())
}

#[derive(PartialEq, Debug, Clone, Copy)]
struct Options {
    direction: Vector3,
    max_distance: f32,
    offset: f32,
    target: i32,
    individually: bool,
}

impl Options {
    fn read(p: &Project) -> Result<Self> {
        let settings = p.shared.get::<Settings>();
        let cfg = &settings.map_editor;
        let directions =
            [-Vector3::UNIT_Y, Vector3::UNIT_Y, -Vector3::UNIT_X, Vector3::UNIT_X, -Vector3::UNIT_Z, Vector3::UNIT_Z];
        let max_distance = cfg.MapEditor_SnapToFloor_MaxDistance;
        let offset = cfg.MapEditor_SnapToFloor_Offset;
        if !max_distance.is_finite() || max_distance <= 0.0 || !offset.is_finite() {
            return Err(AppError::invalid("Enter a positive snap distance and a finite offset"));
        }
        Ok(Self {
            direction: directions[cfg.MapEditor_SnapToFloor_Direction.clamp(0, 5) as usize],
            max_distance,
            offset,
            target: cfg.MapEditor_SnapToFloor_Target.clamp(0, 2),
            individually: cfg.MapEditor_SnapToFloor_Individually,
        })
    }

    fn movement(self, bounds: BoundingBox, plane: f32) -> Result<(Vector3, Vector3)> {
        let v = self.direction;
        let face = bounds.center() + v * face_distance(bounds, v);
        let delta = v * (plane - v.dot(face) + self.offset);
        if !finite(face + delta) {
            return Err(AppError::invalid("Invalid snap position"));
        }
        Ok((face, delta))
    }
}

struct Pick {
    items: Vec<(u32, Transform)>,
    groups: Vec<BoundingBox>,
    excluded: HashSet<SelectableId>,
}

fn valid(b: &BoundingBox) -> bool {
    finite(b.min) && finite(b.max) && b.min != b.max && b.min.x <= b.max.x && b.min.y <= b.max.y && b.min.z <= b.max.z
}

impl Pick {
    fn read(p: &Project, selection: &Selection, options: Options) -> Result<Self> {
        let items = selection.placed(p)?;
        let ids: Vec<_> = items.iter().map(|v| v.0).collect();
        let models = scene::object_models(p, selection.view, &ids)?;
        let drawn: HashMap<_, _> =
            models.into_iter().filter_map(|m| m.bounds.filter(valid).map(|b| (m.object, b))).collect();
        let maps = p.parts.get::<MapSession>()?;
        let mut excluded = HashSet::new();
        let mut bounds = Vec::new();
        for id in ids {
            let map = maps.map_of(id)?;
            let mut children = vec![id];
            while let Some(child) = children.pop() {
                if excluded.insert(SelectableId(u64::from(child))) {
                    children.extend_from_slice(map.entity(child)?.children());
                }
            }
            let b = if let Some(&b) = drawn.get(&id) {
                b
            } else {
                let point = Places::of(p, map).world_matrix(id)?.translation();
                if !finite(point) {
                    return Err(AppError::invalid("Invalid world position"));
                }
                BoundingBox::new(point, point)
            };
            bounds.push(b);
        }
        let groups = if options.individually {
            bounds.truncate(MAX_SNAP_GROUPS);
            bounds
        } else {
            bounds.into_iter().reduce(BoundingBox::combine).into_iter().collect()
        };
        Ok(Self { items, groups, excluded })
    }
}

pub(super) fn apply(cx: TaskContext, args: Snap) -> Result<Report> {
    let Snap { view, preview } = args;
    let (selection, options, mut pick, generation) = cx.edit(|p| {
        if !preview {
            p.take_back()?;
        }
        let selection = Selection::read(p, view)?;
        let options = Options::read(p)?;
        let pick = Pick::read(p, &selection, options)?;
        let generation = invalidate(p, view);
        Ok((selection, options, pick, generation))
    })?;
    let planes = scene::snap_depth(
        &cx,
        view,
        SnapDepthRequest {
            direction: options.direction,
            max_distance: options.max_distance,
            groups: pick.groups.clone(),
            excluded: std::mem::take(&mut pick.excluded),
            target_meshes: options.target != 1,
            target_collision: options.target != 0,
        },
    )?;
    cx.edit(|p| {
        if !preview {
            p.take_back()?;
        }
        selection.check(p)?;
        if (preview && p.parts.get::<Previews>()?.0.get(&view) != Some(&generation)) || Options::read(p)? != options {
            return Err(AppError::conflict("The snap request changed. Try again."));
        }
        let now = Pick::read(p, &selection, options)?;
        if now.items != pick.items || now.groups != pick.groups {
            return Err(AppError::conflict("The selected geometry moved. Try again."));
        }
        let total = pick.items.len();
        let maps = p.parts.get::<MapSession>()?;
        let mut positions = Vec::new();
        let mut overlay = scene::Overlay::default();
        let mut snapped = 0;
        for (i, (&bounds, hit)) in pick.groups.iter().zip(planes).enumerate() {
            let Some(plane) = hit else { continue };
            let (face, delta) = options.movement(bounds, plane)?;
            let members = if options.individually { &pick.items[i..=i] } else { &pick.items[..] };
            snapped += members.len();
            if preview {
                arrow(&mut overlay, face, delta, options.direction);
                continue;
            }
            for &(id, mut transform) in members {
                let root = Places::of(p, maps.map_of(id)?).root_transform(id)?;
                transform.position += delta.rotate(root.rotation.inverse());
                if !finite(transform.position) {
                    return Err(AppError::invalid("Invalid local position"));
                }
                positions.push((id, transform));
            }
        }
        if preview {
            scene::set_overlay(p, view, NAME, overlay)?;
        } else {
            let step = actions::set_transforms(p, &positions, false)?;
            run(p, step, "Snap to surface")?;
        }
        Ok(Report { total, snapped, limited: options.individually && total > MAX_SNAP_GROUPS })
    })
}

fn arrow(overlay: &mut scene::Overlay, from: Vector3, delta: Vector3, direction: Vector3) {
    let color = [255, 196, 0, 255];
    let to = from + delta;
    let length = delta.length();
    let v = if length > 0.001 {
        overlay.front_lines.push((from, to, color));
        delta / length
    } else {
        direction
    };
    let size = (length * 0.25).clamp(0.1, 1.0);
    let a = if v.x.abs() > 0.5 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
    let b = v.cross(a);
    for axis in [a, -a, b, -b] {
        overlay.front_lines.push((to, to - v * size + axis * (size * 0.4), color));
    }
}

#[test]
fn positive_and_negative_offsets_use_the_leading_face_in_every_direction() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/transform/geometry.json")).unwrap();
    let bounds = BoundingBox::new(Vector3::new(-8.5, -4., 0.5), Vector3::new(3., 5., 17.25));
    for case in fixture["snaps"].as_array().unwrap() {
        let vector = |k: &str| {
            let [x, y, z]: [f32; 3] = serde_json::from_value(case[k].clone()).unwrap();
            Vector3::new(x, y, z)
        };
        let opt = Options {
            direction: vector("direction"),
            offset: case["offset"].as_f64().unwrap() as f32,
            max_distance: 500.,
            target: 0,
            individually: true,
        };
        let (face, delta) = opt.movement(bounds, case["plane"].as_f64().unwrap() as f32).unwrap();
        assert_eq!(face, vector("face"));
        assert_eq!(delta, vector("delta"));
        let mut overlay = scene::Overlay::default();
        arrow(&mut overlay, face, delta, opt.direction);
        assert_eq!(overlay.front_lines[0].1, face + delta);
        assert!(overlay.front_lines.iter().all(|(a, b, _)| finite(*a) && finite(*b)));
        assert!(opt.movement(bounds, f32::INFINITY).is_err());
    }
}
