use super::*;
use ed_map::session::EntityKind;

pub(super) fn supports(game: ProjectType) -> bool {
    !matches!(game, ProjectType::DS2 | ProjectType::DS2S | ProjectType::Undefined)
}

struct Route {
    points: Vec<u32>,
    enemies: Vec<u32>,
    mode: i32,
    old: bool,
}
struct Routes(Vec<Route>);

fn routes(map: &OpenMap, game: ProjectType) -> Routes {
    let mut names = HashMap::new();
    let mut owners = HashMap::<String, Vec<u32>>::new();
    let mut records = Vec::new();
    let old = matches!(game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R | ProjectType::BB);
    for (id, kind, entry) in map.entries() {
        if kind == EntityKind::Region {
            names.entry(entry.name()).or_insert(id);
        } else if Role::of(entry).is_some_and(Role::is_character) {
            if old {
                records.push((id, entry.name()));
            } else if let Some(Value::String(route)) = field(map, id, "WalkRouteName") {
                owners.entry(route).or_default().push(id);
            }
        } else if kind == EntityKind::Event && matches!(entry.kind().name, "PatrolInfo" | "PatrolRoute") {
            records.push((id, entry.name()));
        }
    }
    let mut routes = Vec::new();
    for (id, name) in records {
        let point_field = if old {
            "MovePointNames"
        } else if game == ProjectType::DS3 {
            "WalkPointNames"
        } else {
            "WalkRegionNames"
        };
        let Some(Value::Array(points)) = field(map, id, point_field) else { continue };
        let points = points
            .iter()
            .filter_map(|value| {
                let key = value.as_str()?;
                if key.trim().is_empty() {
                    return None;
                }
                names.get(key).copied()
            })
            .collect::<Vec<_>>();
        let enemies = if old { vec![id] } else { owners.get(name).cloned().unwrap_or_default() };
        if points.is_empty() || points.len() + enemies.len() < 2 {
            continue;
        }
        let mode = if game == ProjectType::BB {
            1
        } else {
            field(map, id, if old { "PointMoveType" } else { "PatrolType" }).and_then(|v| v.as_integer()).unwrap_or(1)
                as i32
        };
        routes.push(Route { points, enemies, mode, old });
    }
    Routes(routes)
}

fn chain(points: &[Vector3], enemies: &[Vector3], mode: i32, out: &mut Overlay) {
    let Some(&first) = points.first() else { return };
    let mut add = |a, b| out.lines.push((a, b, [255, 0, 0, 255]));
    if mode == 2 {
        // The reference issues both directions and self-lines. One edge for
        // each unordered pair has the same coverage.
        for (i, &a) in points.iter().enumerate() {
            for &b in &points[i + 1..] {
                add(a, b);
            }
        }
    } else {
        for pair in points.windows(2) {
            add(pair[0], pair[1]);
        }
        if mode == 0 && points.len() > 2 {
            add(points[points.len() - 1], first);
        }
    }
    for &enemy in enemies {
        add(enemy, first);
    }
}

pub(super) fn draw(p: &Project, map: &OpenMap, game: ProjectType, out: &mut Overlay) -> Result<()> {
    let routes = map.derived(|m| routes(m, game));
    let places = Places::of(p, map);
    let positions = |ids: &[u32], lift: bool| -> Result<Vec<Vector3>> {
        let dy = if lift { 0.8 } else { 0. };
        ids.iter().map(|&id| Ok(places.root_local_transform(id)?.position + Vector3::UNIT_Y * dy)).collect()
    };
    for route in &routes.0 {
        chain(&positions(&route.points, true)?, &positions(&route.enemies, !route.old)?, route.mode, out);
    }
    Ok(())
}

#[test]
fn random_patrol_joins_all_points_and_loose_starts_always_use_the_first() {
    let points = [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z, Vector3::UNIT_X * 2.];
    for (mode, count) in [(0, 4), (1, 3), (2, 6)] {
        let mut out = Overlay::default();
        chain(&points, &[Vector3::ZERO], mode, &mut out);
        assert_eq!(out.lines.len(), count + 1);
        assert_eq!(out.lines[count], (Vector3::ZERO, points[0], [255, 0, 0, 255]));
        if mode == 2 {
            assert!(out.lines.iter().any(|(a, b, _)| (*a, *b) == (points[0], points[2])))
        }
    }
}
