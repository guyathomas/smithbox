use super::{
    auto::{compute, Assignment, Settings, Target},
    nearby::suggest,
};
use sb_collision::world::{TriangleTree, Triangles};
use sb_io::Vector3;
use sb_viewport::BoundingBox;
use serde::Deserialize;
use std::sync::Arc;

#[test]
fn logical_noop_never_reencodes_a_display_condition() {
    let display = super::fields::Field {
        name: "DisplayGroups",
        path: sb_fields::FieldPath::default(),
        words: vec![128, 0, 0, 0],
    };
    assert!(display.change(8, vec![128, 0, 0, 0]).is_none());
    assert!(display.change(8, vec![256, 0, 0, 0]).is_some());
}

fn quad(a: Vector3, x: Vector3, y: Vector3) -> Arc<TriangleTree> {
    let mut triangles = Triangles::default();
    triangles.add([a, a + y, a + y + x], 0);
    triangles.add([a, a + y + x, a + x], 0);
    Arc::new(TriangleTree::new(&triangles))
}

fn targets(words: usize) -> (Vec<Target>, Vec<Arc<TriangleTree>>) {
    let (mut targets, mut obstacles) = (Vec::new(), Vec::new());
    let (x, y, z) = (Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z);
    for i in 0..96 {
        let collision = i < 52;
        let min =
            Vector3::new((i % 8 * 5) as f32, if collision { 0. } else { (1 + i % 3) as f32 }, (i / 8 % 7 * 5) as f32);
        let size = if collision { Vector3::new(4., 0., 4.) } else { Vector3::new(2., 1., 1.) };
        let floor = if collision && i % 17 != 0 {
            let f = quad(min, x * 4., z * 4.);
            obstacles.push(f.clone());
            if i % 13 == 0 {
                obstacles.push(quad(min + y * 0.3, x * 4., z * 4.));
            }
            Some(f)
        } else {
            None
        };
        let mut draw = vec![0; words];
        if i % 11 == 0 {
            draw.fill(u32::MAX);
        } else if i % 4 == 0 {
            draw[i % words] = 17u32 << (i % 27);
        }
        let display = collision.then(|| {
            let mut d = vec![0; words];
            if i % 3 == 0 {
                d[i % words] = 1u32 << (i % 32);
            }
            d
        });
        targets.push(Target {
            name: format!("島_{i}"),
            collision,
            scope: i % 8 != 1,
            player: collision && i % 9 != 0,
            draw,
            display,
            bounds: BoundingBox::new(min, min + size),
            floor,
        });
    }
    obstacles.push(quad(Vector3::new(14.5, -1., -1.), y * 11., z * 25.));
    obstacles.push(quad(Vector3::new(24.5, -1., 6.), y * 11., z * 33.));
    obstacles.push(quad(Vector3::new(-1., -1., 19.5), y * 4., x * 20.));
    (targets, obstacles)
}

#[derive(Deserialize)]
struct Golden {
    cases: Vec<Case>,
    nearby: Vec<Nearby>,
}
#[derive(Deserialize)]
struct Case {
    words: usize,
    n: usize,
    counts: [usize; 8],
    assigned: Vec<Assignment>,
}
#[derive(Deserialize)]
struct Nearby {
    words: usize,
    i: usize,
    count: usize,
    near: f32,
    far: f32,
    groups: Vec<u32>,
}
fn cases() -> Golden {
    serde_json::from_slice(include_bytes!("../../tests/fixtures/display/sight.json")).unwrap()
}

#[test]
fn sampled_visibility_cluster_merges_and_ungrouped_fill_match_csharp() {
    let cases = cases().cases;
    assert_eq!(cases.len(), 24);
    for Case { words, n, counts, assigned } in cases {
        let (all, trees) = targets(words);
        let cfg = Settings {
            fill: n % 2 == 1,
            include_neighbours: n & 2 != 0,
            max_distance: if n < 4 { 0. } else { 9. },
            max_samples: 1 + n % 4,
            eye_height: (n % 3) as f32 + 0.7,
            alternate: false,
        };
        assert!(!cfg.alternate);
        let result = compute(&all, trees, words, &cfg, None).unwrap();
        let c = result.counts;
        assert_eq!(
            [c.samplers, c.no_floor, c.groups, c.merged, c.grouped, c.unseen, c.new_collisions, c.borrowed],
            counts,
            "words={words} n={n}"
        );
        assert_eq!(result.assigned.len(), assigned.len());
        for (found, expected) in result.assigned.iter().zip(assigned) {
            assert_eq!(*found, expected, "words={words} n={n}");
        }
    }
}

#[test]
fn weighted_neighbours_and_tied_gaps_match_csharp() {
    let cases = cases().nearby;
    assert_eq!(cases.len(), 63);
    for Nearby { words, i, count, near, far, groups } in cases {
        let (all, _) = targets(words);
        let rows = all[..45].iter().map(|t| (t.bounds, t.draw.as_slice()));
        let g = suggest(all[i].bounds, rows, i % 14, (i % 5) as f32 / 4., words).unwrap();
        assert_eq!(g.count, count);
        assert_eq!(g.groups, groups, "words={words} i={i}");
        assert!((g.near - near).abs() < 1e-5 && (g.far - far).abs() < 1e-5);
    }
}

#[test]
fn msbe_struct_and_alternate_modes_match_the_reference_loader() {
    use super::fields::{EditSet, Mode, Part};
    use ed_map::entities::Role;
    use sb_msb::er::parts::Collision;
    #[derive(Deserialize)]
    struct Input {
        n: u32,
        draw: Vec<u32>,
        display: Vec<u32>,
        hidden: bool,
        ground: Vec<u32>,
    }
    let fixtures: Vec<Input> =
        serde_json::from_slice(include_bytes!("../../tests/fixtures/display/fields.json")).unwrap();
    assert_eq!(fixtures.len(), 24);
    for Input { n, draw, display, hidden, ground } in fixtures {
        let mut part = Collision::default();
        let data = &mut part.display_data_struct;
        data.use_alt_groups = (n % 3) as u8;
        data.no_alt_group_merge = (n / 3 % 2) as u8;
        part.display_group_struct.condition = ((n * 13) % 256) as i32;
        for i in 0..8 {
            data.display_groups[i] = 0x12345678 ^ (n + i as u32);
            data.draw_groups[i] = 0xaaaa;
            data.alt_display_groups[i] = 0xfedcba98 ^ (n * i as u32);
            data.alt_display_groups_mask[i] = 0xf0f00f0f;
            part.display_group_struct.disp_groups[i] = 1 << i;
        }
        let part = Part { object: &part, role: Some(Role::Collision) };
        let mode = [Mode::Stored, Mode::Merged, Mode::Replaced, Mode::NoAlternate][n as usize / 6];
        let loaded = part.resolve(&part.pair(EditSet::Main), mode).unwrap();
        assert_eq!(loaded.draw, draw, "draw {n}");
        assert_eq!(loaded.display, display, "display {n}");
        assert_eq!(loaded.zero_hidden, hidden, "hidden {n}");
        assert_eq!(loaded.ground(), ground, "ground {n}");
    }
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/display", super::register);
}
