//! Exercise the map scene through the same sync and viewport owner used by a mounted page.
//! The light tests share the GPU lock and synthetic project setup with these tests.
use ed_preview::edges::markers;
use sb_contract::Description;
use sb_edit::Edit;
use sb_mapfiles::fvb::{Fvb, Volume};
use sb_mapfiles::Edge;
use sb_render::scene_core::SelectableId;
use sb_settings::{GizmosMode, MapEditorSettings, RenderFilter};
use sb_viewport::{Drag, ObjectKind, SelectMode, Transform};
use serde_json::json;

use super::*;
use crate::companion::sekiro::replace_edge;
use crate::havok_banks::{read_files, replace_files, NewContent};
use crate::scene::snapshot::{filters, Snapshot};
use crate::session::{history, FileKind};

const MAP: &str = "m10_00_00_00";
const MIDDLE: Vector3 = Vector3::new(1.0, 1.0, 0.0);

#[path = "camera.rs"]
mod camera;
#[path = "viewport_files.rs"]
mod files;
use files::{edge, shape, with_card, world_with};

fn selection(world: &World) -> Vec<u32> {
    read(world, |project| project.parts.get::<MapViews>().unwrap().get(0).unwrap().objects().to_vec())
}

#[track_caller]
fn close_to(a: Vector3, b: Vector3) {
    assert!(a.distance(b) < 1e-3, "{a:?} is not {b:?}");
}

impl Bench {
    fn sekiro() -> Option<Self> {
        let gpu = gpu()?;
        let (world, map) = with_card(&gpu);
        world.host.shared.update(|settings: &mut Settings| {
            let s = &mut settings.map_editor;
            s.MapEditor_BasicFilter_EdgePoint = false;
            s.MapEditor_BasicFilter_Wall = false;
            s.MapEditor_BasicFilter_Grass = false;
            s.MapEditor_Region_Icons = false;
            s.MapEditor_MapContentList_Show_Hidden_Selection = false;
        });
        let mut bench = Self::of(gpu, world, map);
        bench.advance();
        Some(bench)
    }

    fn set(&mut self, change: impl FnOnce(&mut MapEditorSettings)) {
        self.world.host.shared.update(|settings: &mut Settings| change(&mut settings.map_editor));
        self.advance();
    }

    fn select(&mut self, objects: &[u32]) {
        self.owner.select(SelectMode::Replace, objects);
        self.advance();
    }

    fn see(&mut self, object: u32, visible: bool) {
        let args = json!({ "view": 0, "object": object, "sameType": false, "visible": visible });
        self.world.call("map/contents/set-visible", args).unwrap();
        self.advance();
    }

    fn middle(&self, object: u32) -> Vector3 {
        let drawn = self.scene.drawn.read();
        let held = &drawn.objects[&object];
        match held.marker() {
            Some(look) => look.world.translation(),
            None => held.bounds().expect("loaded mesh").center(),
        }
    }

    fn meshes(&self, object: u32) -> usize {
        self.scene.drawn.read().objects[&object].loaded_meshes()
    }

    fn drag(&mut self, by: Vector3, is_over: bool) {
        let settings = self.world.host.shared.get::<Settings>();
        let from = self.owner.target(&settings.viewport).unwrap().place;
        let to = Transform::new(from.position + by, from.rotation, from.scale);
        self.owner.drag(&Drag { what: None, mode: GizmosMode::Translate, from, to, is_over });
        self.advance();
    }
}

#[test]
fn the_maps_of_the_view_are_drawn() {
    let Some(mut bench) = Bench::sekiro() else { return };
    let [piece, first, second, enemy, collision, low, region] =
        ["m000100", "o000100_0000", "o000100_0001", "c9999_0000", "h000100", "h000300", "Place"]
            .map(|name| bench.object(name));
    for (object, at) in [(piece, 10.0), (first, 20.0), (second, 30.0)] {
        assert_eq!(bench.meshes(object), 1, "object {object}");
        close_to(bench.middle(object), x(at) + MIDDLE);
    }
    // A missing character model and a region still show clickable markers.
    {
        let drawn = bench.scene.drawn.read();
        for id in [enemy, region] {
            assert!(drawn.objects[&id].marker().unwrap().visible);
        }
    }
    assert_eq!([collision, low].map(|id| bench.meshes(id)), [1, 1]);
    let object = |bench: &Bench, id: u32| bench.owner.object(SelectableId(u64::from(id)));
    assert_eq!(object(&bench, piece), Some((piece, ObjectKind::MapPiece)));
    assert_eq!(object(&bench, enemy), Some((enemy, ObjectKind::Enemy)));
    assert_eq!(object(&bench, region), Some((region, ObjectKind::Region)));
    assert_eq!(object(&bench, 1_000_000), None);
    bench.see(piece, false);
    assert_eq!(object(&bench, piece), None);
    bench.see(region, false);
    assert!(!bench.scene.drawn.read().objects[&region].marker().unwrap().visible);
    bench.see(region, true);
    assert_eq!(object(&bench, first), Some((first, ObjectKind::Asset)));

    bench.owner.select(SelectMode::Replace, &[first]);
    bench.owner.select(SelectMode::Add, &[region]);
    assert_eq!(selection(&bench.world), [first, region]);
    bench.owner.select(SelectMode::Toggle, &[first]);
    assert_eq!(selection(&bench.world), [region]);
    bench.set(|settings| settings.MapEditor_Display_High_Collision = true);
    assert_eq!([collision, low].map(|id| bench.meshes(id)), [2, 1]);

    let view = edit(&bench.world, MapViews::open);
    assert!(read(&bench.world, |project| Snapshot::of(project, view).unwrap().maps.is_empty()));
    let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
    session::unload_all(&cx, 0, Some(session::UnsavedAnswer::Discard)).unwrap();
    bench.advance();
    assert!(bench.scene.drawn.read().objects.is_empty());
    assert!(bench.owner.target(&ViewportSettings::default()).is_none());
}

#[test]
fn live_colors_keep_the_selected_grouped_proxies_and_hidden_collision_layers() {
    let Some(mut bench) = Bench::sekiro() else { return };
    let [collision, region] = ["h000100", "Place"].map(|name| bench.object(name));
    bench.set(|settings| settings.MapEditor_Display_High_Collision = true);
    let groups = sb_viewport::DrawGroups { groups: Some(vec![3, 4]), ..Default::default() };
    {
        let mut drawn = bench.scene.drawn.write();
        for id in [collision, region] {
            drawn.overrides.insert(id, groups.clone());
        }
        drawn.hidden_layers.insert(collision, 1 << crate::havok_banks::Layer::High as u8);
    }
    bench.select(&[collision, region]);
    let before = bench.scene.drawn.read().objects[&collision].mesh_proxy();
    let position = bench.middle(region);
    bench.world.host.shared.update(|settings: &mut Settings| {
        let view = &mut settings.viewport;
        view.Viewport_Collision_Color_By_Hit_Filter = false;
        view.Viewport_Collision_Color = sb_settings::Vector3::new(31., 71., 201.);
        view.Viewport_High_Collision_Color = sb_settings::Vector3::new(56., 82., 114.);
        view.Viewport_Point_Region_Base_Color = sb_settings::Vector3::new(0., 1., 1.);
        view.Viewport_Point_Region_Highlight_Color = sb_settings::Vector3::new(1., 0., 1.);
        settings.graphics.GFX_Renderable_Default_Wireframe_Alpha = 100.;
    });
    bench.advance();
    let drawn = bench.scene.drawn.read();
    let mesh = drawn.objects[&collision].mesh_proxy();
    assert!(Arc::ptr_eq(&before, &mesh));
    let look = mesh.look();
    assert!(look.selected);
    assert_eq!(look.groups.as_deref(), Some(&groups));
    assert!(look.collision_color.is_none());
    let layers = [0, 1].map(|id| mesh.source_look(id).unwrap());
    assert_eq!(layers.iter().find(|l| l.visible).unwrap().collision_color, Some([31, 71, 201, 255]));
    assert_eq!(layers.iter().find(|l| !l.visible).unwrap().collision_color, Some([56, 82, 114, 255]));
    let marker = drawn.objects[&region].marker().unwrap();
    assert!(marker.selected);
    assert_eq!(marker.world.translation(), position);
    assert_eq!(marker.groups.as_deref(), Some(&groups));
    assert_eq!(marker.material.color, [0, 255, 255, 255]);
    assert_eq!(marker.highlight, [255, 0, 255, 255]);
}

#[test]
fn recoloring_sculpted_collision_and_tool_markers_preserves_painted_faces() {
    use crate::havok_banks::Layer as CollisionLayer;
    use sb_render::debug_primitives::Marker;

    let Some(mut bench) = Bench::sekiro() else { return };
    let triangle = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y];
    let material = [211, 53, 12, 128];
    let overlay = Overlay {
        markers: vec![(Marker::PointRegion, sb_io::Matrix4x4::IDENTITY)],
        triangles: vec![(triangle, material)],
        collision: Some((CollisionLayer::High, vec![triangle])),
        ..Default::default()
    };
    read(&bench.world, |project| set_overlay(project, 0, "sculpt", overlay).unwrap());
    let before = bench.scene.overlays.read()["sculpt"].colors();
    assert_eq!(before[1], material);
    bench.world.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_High_Collision_Color = sb_settings::Vector3::new(17., 31., 127.);
        settings.viewport.Viewport_Point_Region_Base_Color = sb_settings::Vector3::new(0., 1., 1.);
        settings.graphics.GFX_Renderable_Default_Wireframe_Alpha = 100.;
    });
    bench.advance();
    let after = bench.scene.overlays.read()["sculpt"].colors();
    assert_eq!(after, [[0, 255, 255, 255], material, [17, 31, 127, 255]]);
    assert_ne!(before, after);
}

#[test]
fn regions_are_shown_by_their_type() {
    let Some(bench) = Bench::sekiro() else { return };
    let [a, b, c] = ["A", "B", "C"].map(|name| bench.object(name));
    let show = |name: Option<&str>, shown: bool| {
        bench.world.call("map/viewport/region", json!({"viewport":bench.id,"name":name,"shown":shown})).unwrap();
    };
    let visible = || [a, b, c].map(|id| bench.owner.object(SelectableId(id.into())).is_some());
    let picture = || {
        let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
        sync(cx, DrawMap { viewport: bench.id, reload: false }).unwrap()
    };
    assert_eq!(visible(), [true; 3]);
    edit(&bench.world, |p| crate::page::set_objects_visible(p, 0, &[a], Some(false)));
    assert!(picture().regions.iter().any(|ty| ty.name == "SFX" && !ty.shown));
    assert_eq!(visible(), [false, true, true]);
    show(Some("SFX"), true);
    assert_eq!(visible(), [true; 3]);
    assert!(!read(&bench.world, |p| crate::page::is_hidden(p, a)));
    show(Some("SFX"), false);
    assert_eq!(visible(), [false, false, true]);
    assert!(read(&bench.world, |p| crate::page::is_hidden(p, b)));
    let types = picture().regions;
    assert!(types.iter().any(|ty| ty.name == "SFX" && ty.count == 2 && !ty.shown));
    assert!(types.iter().any(|ty| ty.name == "EnvironmentMapEffectBox" && ty.count == 1 && ty.shown));
    let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
    let other = open_capture(&cx, 0).unwrap();
    let filters = || sync(cx.clone(), DrawMap { viewport: other, reload: false }).unwrap().regions;
    assert!(filters().iter().any(|ty| ty.name == "SFX" && !ty.shown));
    bench.world.call("map/viewport/region", json!({"viewport":other,"name":null,"shown":false})).unwrap();
    assert_eq!(visible(), [false; 3]);
    show(None, true);
    assert_eq!(visible(), [true; 3]);
    assert!(!read(&bench.world, |p| crate::page::is_hidden(p, c)));
    assert!(filters().iter().all(|ty| ty.shown));
    edit(&bench.world, |p| editor::release(p, other));
}

#[test]
fn a_selection_is_moved() {
    let Some(mut bench) = Bench::sekiro() else { return };
    let [first, second, region] = ["o000100_0000", "o000100_0001", "Place"].map(|name| bench.object(name));
    bench.select(&[first, region]);
    let by = Vector3::new(1.0, -2.0, 3.0);
    let is_unsaved = |bench: &Bench| read(&bench.world, |project| project.documents().is_unsaved(bench.map));

    // Shown at once, and an edit when it is over
    bench.drag(by, false);
    close_to(bench.middle(first), x(20.0) + MIDDLE + by);
    assert!(!is_unsaved(&bench));
    bench.drag(by, true);
    assert!(is_unsaved(&bench));
    close_to(bench.middle(first), x(20.0) + MIDDLE + by);
    close_to(bench.middle(region), x(50.0) + by);
    close_to(bench.middle(second), x(30.0) + MIDDLE);
    // One step for both
    edit(&bench.world, |project| project.undo(history(0)));
    bench.advance();
    close_to(bench.middle(first), x(20.0) + MIDDLE);
    close_to(bench.middle(region), x(50.0));

    // What is changed elsewhere is seen too
    let path = "Position".parse().unwrap();
    edit(&bench.world, |project| {
        let mut map = project.parts.get_mut::<MapSession>()?.edit(bench.map)?;
        map.set(second, &path, x(-5.0).into()).map(drop)
    });
    bench.advance();
    close_to(bench.middle(second), x(-5.0) + MIDDLE);
}

#[test]
fn edited_collision_is_shown() {
    let Some(mut bench) = Bench::sekiro() else { return };
    let collision = bench.object("h000100");
    let before = bench.scene.drawn.read().objects[&collision].bounds().unwrap();
    let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
    read_files(&cx, bench.map, FileKind::Collision, None).unwrap();
    bench.advance();
    assert_eq!(bench.scene.drawn.read().objects[&collision].bounds().unwrap(), before);

    let document = sb_havok::HavokDocument::read(&shape("sdt_new.hkx"), &sb_havok::profile::SDT, None).unwrap();
    edit(&bench.world, |project| {
        let new = NewContent { name: "l10_00_00_00_000100.hkx.dcx".into(), document: Some(Arc::new(document)) };
        let step = replace_files(project, bench.map, FileKind::Collision, vec![new], Description::new("Edit"))?;
        project.execute(history(0), Box::new(step.unwrap())).map(drop)
    });
    until("the new shape is there", || {
        bench.advance();
        bench.scene.drawn.read().objects[&collision].bounds().unwrap() != before
    });
    edit(&bench.world, |project| project.undo(history(0)));
    until("the old shape is there again", || {
        bench.advance();
        bench.scene.drawn.read().objects[&collision].bounds().unwrap() == before
    });
}

#[test]
fn walls_and_ledges_are_shown() {
    let Some(mut bench) = Bench::sekiro() else { return };
    let [piece, first, collision, low] =
        ["m000100", "o000100_0000", "h000100", "h000300"].map(|name| bench.object(name));
    let edges = |bench: &Bench, id| bench.scene.drawn.read().sekiro.looks(id, RenderFilter::EdgePoint);
    let walls = |bench: &Bench, id| bench.scene.drawn.read().sekiro.looks(id, RenderFilter::Wall);
    let counts = |bench: &Bench, id| (walls(bench, id).len(), edges(bench, id).len());
    assert_eq!(counts(&bench, collision), (0, 0));
    bench.set(|settings| {
        settings.MapEditor_BasicFilter_EdgePoint = true;
        settings.MapEditor_BasicFilter_Wall = true;
        settings.MapEditor_Wall_Display_Cells = true;
        settings.MapEditor_Wall_Display_NoJump = true;
    });
    let count = 2 * markers(&Edge::from_bytes(&edge()).unwrap(), None).len();
    assert_eq!(counts(&bench, collision), (4, count));
    assert_eq!(counts(&bench, first), (0, count));
    assert_eq!([piece, low].map(|object| counts(&bench, object)), [(0, 0); 2]);
    assert!(edges(&bench, first).iter().all(|look| look.visible && look.world.translation() == x(20.0)));
    bench.select(&[first]);
    bench.drag(x(3.0), true);
    assert!(edges(&bench, first).iter().all(|look| look.world.translation() == x(23.0)));
    bench.see(first, false);
    assert!(edges(&bench, first).iter().all(|look| !look.visible));
    bench.see(first, true);
    bench.set(|settings| settings.MapEditor_Wall_Display_Cells = false);
    assert_eq!(counts(&bench, collision), (1, count));
    bench.set(|settings| settings.MapEditor_BasicFilter_Wall = false);
    assert_eq!(counts(&bench, collision), (0, count));
    bench.set(|settings| settings.MapEditor_BasicFilter_Wall = true);
    edit(&bench.world, |project| replace_edge(project, bench.map, "h000100", None, Description::new("Delete edge")));
    bench.advance();
    assert_eq!(counts(&bench, collision), (1, 0));
    edit(&bench.world, |project| project.undo(history(0)));
    bench.advance();
    assert_eq!(counts(&bench, collision), (1, count));
}

#[test]
fn grass_grows_on_a_map_piece_in_separate_layers() {
    let Some(mut bench) = Bench::sekiro() else { return };
    let [piece, first] = ["m000100", "o000100_0000"].map(|name| bench.object(name));
    let grass = |bench: &Bench, object| bench.scene.drawn.read().grass_instances(object);
    bench.set(|settings| {
        settings.MapEditor_BasicFilter_Grass = true;
        settings.MapEditor_Grass_Density = 1.0;
    });
    assert!(grass(&bench, piece).is_empty());
    // The parameter bank can finish loading after the viewport.
    let path = bench.world.folder.join("project/param/gameparam/gameparam.parambnd.dcx");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let kind = |id, model: &str| {
        let mut row = crate::common::row(id, "Grass", &[("baseDensity", 1)]);
        row.values.push(("modelName", model.to_owned()));
        row
    };
    let rows = vec![kind(7, "o000200"), kind(8, "o000201")];
    fs::write(path, crate::common::regulation(ProjectType::SDT, &[("GrassTypeParam", rows)])).unwrap();
    let cx = TaskContext::detached(&bench.world.host, Some(bench.world.id));
    bench.world.host.shared.editor("param").unwrap().clone().load(&cx).unwrap();
    bench.advance();
    assert!(grass(&bench, first).is_empty());
    let instances = |bench: &Bench| {
        let layers = grass(bench, piece);
        assert_eq!(layers.len(), 2);
        layers
            .iter()
            .map(|(look, loaded)| {
                assert!(*loaded);
                assert_eq!((look.world.translation(), look.visible), (x(10.0), true));
                assert_eq!(look.selects, Some(SelectableId(piece.into())));
                look.instances.as_ref().unwrap().len()
            })
            .collect::<Vec<_>>()
    };
    let before = instances(&bench);
    assert!(before[1] > 20 && before[1] > before[0] && before[0] > 0, "{before:?}");
    bench.set(|settings| settings.MapEditor_Grass_Density *= 0.5);
    let reduced = instances(&bench);
    assert!(reduced[0] < before[0] && reduced[1] < before[1]);
    bench.set(|settings| settings.MapEditor_BasicFilter_Grass = false);
    assert!(grass(&bench, piece).is_empty());
}

#[test]
fn fog_is_in_its_box() {
    let Some(gpu) = gpu() else { return };
    let volume = Volume {
        guid: [0; 16],
        name: "Fog".to_owned(),
        unk1c: 1,
        fog_id: 1,
        height_map_name: Some("AET822_009_1m".to_owned()),
        color_map_name: None,
        texture_name3: None,
        position: x(10.0),
        rotation: Vector3::ZERO,
        scale: Vector3::ONE,
        properties: Vec::new(),
    };
    let boxes = Fvb { version: 2, volumes: vec![volume] }.to_bytes().unwrap();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dressing/gparams");
    let gparam = |name: &str| {
        (format!("param/drawparam/{name}.gparam.dcx"), fs::read(folder.join(format!("{name}.gparam"))).unwrap())
    };
    let map = MapFile::new(ProjectType::NR).unwrap();
    let files = [
        msb(MAP, &map),
        (format!("map/m10/{MAP}/{MAP}_0200.fvb.dcx"), boxes),
        gparam("m10_00_0000"),
        gparam("default"),
    ];
    let (world, map) = world_with(&gpu, ProjectType::NR, &files);
    let mut bench = Bench::of(gpu, world, map);
    bench.advance();
    let fog = bench.object("Fog");
    let look = |bench: &Bench| {
        let drawn = bench.scene.drawn.read();
        let held = &drawn.objects[&fog];
        let volume = held.item.fog.as_ref().unwrap();
        let settings = drawn.environment.volume(&held.item).unwrap().as_ref().clone();
        (held.marker().unwrap(), settings, volume.height.clone(), volume.color.clone())
    };
    let (marker, before, height, color) = look(&bench);
    assert_eq!((marker.world.translation(), marker.visible), (x(10.0), true));
    assert_ne!(before, Default::default());
    assert_eq!(height.as_deref(), Some("AET822_009_1m"));
    assert!(color.is_none());

    // Another hour of the day
    bench.world.host.shared.update(|settings: &mut Settings| {
        settings.viewport.Viewport_Map_Lighting_Hours += 7.0;
    });
    bench.advance();
    assert_ne!(look(&bench).1, before);
    edit(&bench.world, |project| {
        let mut map = project.parts.get_mut::<MapSession>()?.edit(bench.map)?;
        map.set(fog, &"HeightMapName".parse().unwrap(), Value::String(String::new())).map(drop)
    });
    bench.see(fog, false);
    let (hidden, _, height, _) = look(&bench);
    assert!(height.as_deref().is_none_or(str::is_empty));
    assert!(!hidden.visible);
}

#[test]
fn only_what_the_filters_show_is_drawn() {
    let all = MapEditorSettings::default();
    let shown = |settings: &MapEditorSettings, kind: RenderFilter| filters(settings).0 & kind.0 != 0;
    assert!(shown(&all, RenderFilter::MapPiece) && shown(&all, RenderFilter::Object));
    assert!(shown(&all, RenderFilter::Navmesh));
    let settings =
        MapEditorSettings { MapEditor_BasicFilter_Object: false, MapEditor_BasicFilter_Navmesh: false, ..all };
    assert!(shown(&settings, RenderFilter::MapPiece) && !shown(&settings, RenderFilter::Object));
    assert!(!shown(&settings, RenderFilter::Navmesh));
}
