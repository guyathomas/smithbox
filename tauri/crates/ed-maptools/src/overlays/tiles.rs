//! Loaded Elden Ring and Nightreign tile footprints, from MapTileOutlineTool.
use super::*;
use ed_map::placement_rules::map_numbers;
use sb_maps::read::map_alias;

pub(super) fn supports(game: ProjectType) -> bool {
    matches!(game, ProjectType::ER | ProjectType::NR)
}

fn scale(name: &str) -> Option<u8> {
    let [area, x, z, block] = map_numbers(name)?;
    let scale = block % 10;
    (matches!(area, 60 | 61) && x != 0 && z != 0 && block != 99 && scale <= 2).then_some(scale)
}

fn outline(root: Matrix4x4, scale: u8, extent: Option<(f32, f32)>, color: [u8; 4], label: String, out: &mut Overlay) {
    let y = root.translation().y;
    let (min, max) = extent.unwrap_or((y, y + 100.));
    let height = (max - min).max(1.);
    let size = (256u32 << scale) as f32;
    let world = Matrix4x4::from_scale(Vector3::new(size, height, size))
        * Matrix4x4::from_translation(Vector3::UNIT_Y * (min - y))
        * root;
    let point = |x, y, z| Vector3::new(x, y, z).transform(&world);
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    for (i, (x, z)) in corners.into_iter().enumerate() {
        let (next_x, next_z) = corners[(i + 1) % 4];
        for h in [0., 1.] {
            out.lines.push((point(x, h, z), point(next_x, h, next_z), color));
        }
        out.lines.push((point(x, 0., z), point(x, 1., z), color));
    }
    out.labels.push((point(0., 1., 0.5), label));
}

pub(super) fn draw(p: &Project, view: u32, out: &mut Overlay) -> Result<()> {
    let project = p.parts.get::<ProjectModel>()?;
    let settings = p.shared.get::<Settings>();
    let cfg = &settings.map_editor;
    let mut bounds = HashMap::new();
    for object in scene::object_models(p, view, &[])? {
        let Some(b) = object.bounds else { continue };
        if !b.min.y.is_finite() || !b.max.y.is_finite() {
            continue;
        }
        let (min, max) = bounds.entry(object.map).or_insert((b.min.y, b.max.y));
        *min = min.min(b.min.y);
        *max = max.max(b.max.y);
    }
    for map in p.parts.get::<MapSession>()?.maps().iter().filter(|m| m.view() == view) {
        let Some(scale) = scale(map.name()) else { continue };
        let c = match scale {
            0 => cfg.MapEditor_Tile_Outline_Small_Color,
            1 => cfg.MapEditor_Tile_Outline_Medium_Color,
            _ => cfg.MapEditor_Tile_Outline_Large_Color,
        };
        let channel = |n: f32| n.clamp(0., 255.) as u8;
        let color = [channel(c.x), channel(c.y), channel(c.z), 255];
        let name = map.name();
        let alias = map_alias(project, name);
        let label = if alias.is_empty() { name.to_owned() } else { format!("{name}: {alias}") };
        let root = Places::of(p, map).local_transform(map.root())?.matrix();
        outline(root, scale, bounds.get(&map.id()).copied(), color, label, out);
    }
    Ok(())
}

#[test]
fn scale_uses_the_last_digit_and_excludes_non_tiles() {
    for name in ["m10_11_11_00", "m61_00_11_10", "m60_11_00_00", "m60_11_02_99", "m60_11_11_03", "m60_11_11"] {
        assert_eq!(scale(name), None, "{name}");
    }
    assert_eq!(scale("m60_44_50_00"), Some(0));
    assert_eq!(scale("m61_11_11_21"), Some(1));
    assert_eq!(scale("m60_11_09_12"), Some(2));
}

#[test]
fn the_label_is_on_the_north_edge_of_a_translated_tile() {
    let root = Matrix4x4::from_translation(Vector3::new(20., 12., -70.));
    for (scale, height, y, z) in
        [(1, None, 112., 186.), (0, Some((-20., -20.)), -19., 58.), (2, Some((1., 8.)), 8., 442.)]
    {
        let mut out = Overlay::default();
        outline(root, scale, height, [255; 4], "label".into(), &mut out);
        assert_eq!(out.lines.len(), 12);
        assert_eq!(out.labels[0].0, Vector3::new(20., y, z));
    }
}
