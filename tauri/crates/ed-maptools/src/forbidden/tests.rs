use super::*;
use sb_settings::{GizmosMode, MapEditorSettings};
use sb_viewport::Ray;

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/forbidden", super::register);
}

#[test]
fn picking_ignores_containing_and_filtered_boxes_and_transforms_ray_to_each_map() {
    let outer = Entry { half_extents: Vector3::splat(20.), ..Default::default() };
    let close = Entry { center: Vector3::new(0., 0., 3.), r#type: EntryType::MULTIPLAY_LIMIT, ..Default::default() };
    let far = Entry { center: Vector3::new(0., 0., 8.), ..Default::default() };
    let doc = Mfr { entries: vec![outer, close, far], ..Default::default() };
    let id = DocId(2);
    let map = Map {
        id,
        name: "A".into(),
        root: Matrix4x4::from_translation(Vector3::new(90., 0., 0.)),
        data: Some(Arc::new(doc)),
    };
    let mut state = State { maps: vec![map], editing: true, current: Some(id), ..Default::default() };
    let ray = Ray { origin: Vector3::new(90., 0., 0.), direction: Vector3::UNIT_Z };
    let mut config = MapEditorSettings { MapEditor_Display_Forbidden_Regions: true, ..Default::default() };
    let index = |s: &State, c: &MapEditorSettings| s.pick(c, &ray).map(|hit| hit.index);
    assert_eq!(index(&state, &config), Some(1));
    config.MapEditor_Forbidden_Region_Show_Multiplay_Limit = false;
    assert_eq!(index(&state, &config), Some(2));
    config.MapEditor_Display_Forbidden_Regions = false;
    assert_eq!(index(&state, &config), None);
    state.select(id, Some(1));
    assert_eq!(index(&state, &config), Some(1));
}

#[test]
fn gizmo_uses_world_delta_and_preserves_reflections_and_padding() {
    let e = Entry {
        center: Vector3::new(1., 2., 3.),
        axis_z: -Vector3::UNIT_Z,
        padding05: [42, 3, 1],
        half_extents_w: 18.,
        ..Default::default()
    };
    let root = Matrix4x4::from_rotation_y(1.4) * Matrix4x4::from_translation(Vector3::new(450., 5., 900.));
    let from = boxes::gizmo(&e, root, false);
    let mut to = from;
    to.position += Vector3::new(12., 2., 7.);
    let moved = boxes::moved(&e, root, from, to, GizmosMode::Translate).unwrap();
    assert!(moved.center.transform(&root).distance(to.position) < 0.0002);
    to.set_euler(Vector3::new(0.2, 0.7, 0.9));
    let rotated = boxes::moved(&e, root, from, to, GizmosMode::Rotate).unwrap();
    assert!(boxes::mirrored(&rotated));
    assert_eq!(rotated.center, e.center);
    assert!(boxes::gizmo(&rotated, root, false).rotation.dot(to.rotation).abs() > 0.99999);
    to.scale = Vector3::new(0., 6., 0.1);
    let resized = boxes::moved(&e, root, from, to, GizmosMode::Scale).unwrap();
    assert_eq!(resized.half_extents, Vector3::new(0.005, 3., 0.05));
    assert_eq!(resized.half_extents_w, 18.);
    assert_eq!(resized.padding05, [42, 3, 1]);
}
