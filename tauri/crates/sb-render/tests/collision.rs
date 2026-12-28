//! Synthetic NVM and Havok volumes. The triangle extraction of physics shapes is exercised in sb-hkgeom.
use sb_contract::ProjectType;
use sb_havok::{profile, ObjectGraph, Record};
use sb_io::{Vector3, Vector4};
use sb_nav::{
    nvm::{triangle_flags, Triangle},
    Nvm,
};
use sb_render::collision::*;
use sb_settings::ViewportSettings;

#[test]
fn gates_are_coloured_and_normals_are_flat_in_file_order() {
    let mut nvm = Nvm { vertices: vec![Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Z], ..Default::default() };
    nvm.triangles.push(Triangle { vertex_index2: 1, vertex_index3: 2, ..Default::default() });
    nvm.triangles.push(Triangle { flags: triangle_flags::GATE, ..nvm.triangles[0].clone() });
    let settings = ViewportSettings::default();
    let surface = Surface::nvm(&nvm, &settings).unwrap();
    assert_eq!(surface.indices, [0, 1, 2, 3, 4, 5]);
    assert!(surface.vertices.iter().all(|v| v.normal == [0, 127, 0]));
    assert_eq!(surface.vertices[1].barycentric, [1, 0]);
    assert_eq!(surface.vertices[5].barycentric, [0, 1]);
    assert_eq!(surface.vertices[0].color, [157, 53, 255, 255]);
    assert_eq!(surface.vertices[3].color, [50, 220, 0, 255]);
    assert_eq!(&surface.vertices[3].bytes()[12..], [0, 127, 0, 0, 50, 220, 0, 255, 0, 0, 0, 0]);
    nvm.triangles[0].vertex_index2 = -1;
    assert!(Surface::nvm(&nvm, &settings).is_err());
}

#[test]
fn colours_and_alpha_belong_to_the_game_and_instance() {
    use ProjectType::{DS2S, ER};
    let mut settings = ViewportSettings { Viewport_Collision_Opacity: 1.0, ..Default::default() };
    let baked = |file, container, connect| collision_color(&settings, file, container, connect);
    assert_eq!(baked("h100.hkx", "", false), [255, 160, 40, 255]);
    assert_eq!(baked("F100.hkx", "", false), [70, 210, 90, 255]);
    assert_eq!(baked("h100.hkx", "obj.geomhkxbnd.dcx", false), [53, 157, 255, 255]);
    assert_eq!(baked("h100.hkx", "", true), [146, 57, 158, 255]);
    assert_eq!(hit_filter(&settings, DS2S, 100), hit_filter(&settings, ER, 8));
    assert_ne!(hit_filter(&settings, DS2S, 8), hit_filter(&settings, ER, 8));
    settings
        .Viewport_Collision_Hit_Filter_Colors
        .insert("ER_9".to_owned(), sb_settings::settings::Vector4 { x: 0.5, y: 0.1, z: 0.3, w: 0.8 });
    assert_eq!(hit_filter(&settings, ER, 9), Some([0.5, 0.1, 0.3, 0.8]));
    assert!(transparent(&settings, ER));
    assert!(!transparent(&settings, DS2S));
    settings.Viewport_Collision_Color_By_Hit_Filter = false;
    assert!(!transparent(&settings, ER));
    assert_eq!(hit_filter(&settings, ER, 9), None);
    settings.Viewport_Collision_Opacity = 0.5;
    assert!(transparent(&settings, DS2S));
}

fn volume() -> Record {
    let objects = ObjectGraph::new(profile::AC6.registry());
    let mut volume = objects.new_record("hkaiNavVolume").unwrap();
    let mut cells = vec![];
    let mut edges = vec![];
    for i in 0..2i32 {
        let mut cell = objects.new_record("hkaiNavVolume::Cell").unwrap();
        *cell.list_mut::<u16>("min").unwrap() = vec![i as u16, 0, 0];
        *cell.list_mut::<u16>("max").unwrap() = vec![i as u16 + 1, 1, 1];
        cell.set("startEdgeIndex", i).unwrap();
        cell.set("numEdges", 1i16).unwrap();
        let mut edge = objects.new_record("hkaiNavVolume::Edge").unwrap();
        edge.set("oppositeCell", (1 - i) as u32).unwrap();
        edges.push(edge);
        cells.push(cell);
    }
    *volume.list_mut::<Record>("cells").unwrap() = cells;
    *volume.list_mut::<Record>("edges").unwrap() = edges;
    *volume.list_mut::<i32>("res").unwrap() = vec![2, 1, 3];
    volume.set("quantizationScale", Vector4::new(0.5, 1., 2., 0.)).unwrap();
    volume.set("quantizationOffset", Vector4::new(-2., 2., -3., 0.)).unwrap();
    volume
}

#[test]
fn flying_volumes_hide_shared_faces_and_keep_the_grid_for_slicing() {
    let mut volume = volume();
    let surface = volume_mesh(&volume).unwrap();
    assert_eq!(surface.vertices.len(), 10 * 4);
    assert_eq!(surface.indices.len(), 10 * 6);
    assert_eq!(surface.vertices[0].position, Vector3::new(-2., 2., -3.));
    assert_eq!(surface.vertices[0].normal, [-127, 0, 0]);
    assert_eq!(surface.vertices[0].flags, 3);
    assert_eq!(surface.vertices.iter().filter(|v| v.flags == 1).count(), 8);
    for flag in [16u8, 64] {
        volume.list_mut::<Record>("edges").unwrap()[0].set("flags", flag).unwrap();
        assert_eq!(volume_mesh(&volume).unwrap().vertices.len(), 11 * 4);
    }
    volume.list_mut::<Record>("cells").unwrap()[0].set("startEdgeIndex", 42i32).unwrap();
    assert!(volume_mesh(&volume).is_err());
}
