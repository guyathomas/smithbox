//! Ways to load that the comparison with the C# doesn't take, and what happens around a load

use sb_project::locators::models;
use sb_project::locators::ResourceDescriptor;

use super::*;

#[test]
fn connect_collision_is_marked_and_has_a_pool_of_its_own() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("map/m10/l10.hkxbnd", &[("h1.hkx", "one")]);
    let connect = LoadOptions { connect_collision: true, ..all() };
    let pool = project.resources.connect_collision_pool();
    finish(&Load::all([project.pool().load_container(&path, &all()), pool.load_container(&path, &connect)]));
    let is_connection = |pool: &Pool| pool.find::<Collision>("h1").get().unwrap().is_connection;
    assert!(is_connection(pool) && !is_connection(project.pool()));
}

#[test]
fn assets_are_loaded_from_their_containers_once() {
    let Some(project) = open(ProjectType::ER) else { return };
    let [one, two] = ["c1000", "c2000"].map(|id| models::character(&project.project, id));
    let container = one.container(&project.project).unwrap();
    project.put_binder(container.relative(), &[("c1000.flver", "one"), ("c1000_1.flver", "part")]);
    let nothing = ResourceDescriptor { asset_name: None, archive: None, virtual_path: None };
    // The second character has no file
    finish(&project.pool().load_assets([&one, &two, &one, &nothing], &all(), true));
    assert_eq!(project.model("c1000").as_deref(), Some("one"));
    assert_eq!(project.model("c1000_1"), None, "it wasn't listed");
    assert!(!project.pool().is_container_loaded(&container));
    assert!(project.pool().load_asset::<Model>(&one, &all()).is_finished() || one.virtual_path.is_none());
    finish(&project.pool().load_assets([&one, &two], &all(), false));
    assert_eq!(project.model("c1000_1").as_deref(), Some("part"));
    assert!(project.pool().is_container_loaded(&container));
    assert!(project.pool().load_asset::<Model>(&nothing, &all()).is_finished());
}

#[test]
fn a_listener_sees_a_replacement_and_a_loss_of_access() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "old")]);
    let one = project.pool().find::<Model>("one");
    let heard = [AccessLevel::Drawing, AccessLevel::Full].map(|access| {
        let (send, heard) = mpsc::channel();
        let listener = one.listen(access, move |change| {
            let text = match change {
                Change::Loaded(model) => model.0.clone(),
                Change::Unloaded => "gone".to_owned(),
            };
            send.send(text).unwrap();
        });
        (heard, listener)
    });
    let full = LoadOptions { access: AccessLevel::Full, ..all() };
    finish(&project.pool().load_container(&path, &full));
    project.put_binder("a.chrbnd", &[("one.flver", "new")]);
    finish(&project.pool().load_container(&path, &LoadOptions { reload: true, ..all() }));
    let texts = heard.map(|(heard, listener)| {
        drop(listener);
        heard.try_iter().collect::<Vec<_>>()
    });
    assert_eq!(texts, [["old", "new"], ["old", "gone"]]);
    assert_eq!(one.access(), Some(AccessLevel::Drawing));
    // Someone needs all of it again
    finish(&project.pool().load_container(&path, &full));
    assert_eq!(one.access(), Some(AccessLevel::Full));
}

#[test]
fn the_number_of_readers_can_change_during_a_load() {
    let Some(project) = open(ProjectType::ER) else { return };
    let paths: Vec<_> = (0..60)
        .map(|number| project.put_binder(&format!("{number}.chrbnd"), &[(&format!("m{number}.flver"), "wait")]))
        .collect();
    let load = project.pool().load_containers(&paths, &all());
    for readers in [1, 9, 2, 0, 30, 1] {
        project.resources.set_settings(LoadSettings { readers, ..project.settings.clone() });
        std::thread::sleep(Duration::from_millis(5));
    }
    finish(&load);
    assert_eq!(project.pool().handles::<Model>().len(), 60);
    finish(&project.pool().load_container(&paths[0], &LoadOptions { reload: true, ..all() }));
}

#[test]
fn a_damaged_compendium_leaves_the_collision() {
    let Some(project) = open(ProjectType::ER) else { return };
    let files = [("h1.hkx", "one"), ("m10.compendium", "DCX\0 and nothing that fits")];
    let path = project.put_binder("map/m10/h10.hkxbnd", &files);
    finish(&project.pool().load_container(&path, &all()));
    assert!(project.pool().find::<Collision>("h1").get().unwrap().types.is_none());
}

#[test]
fn textures_are_read_again_from_wherever_they_were() {
    let Some(project) = open(ProjectType::ER) else { return };
    let inner = binder([("bad.tpf", b"no TPF".to_vec()), ("x.tpf", tpf([texture("deep", 8), texture("deeper", 16)]))]);
    let nested = project.put("a.chrbnd", binder([("inner.partsbnd", inner)]));
    let outside = project.folder.0.join("b.tpf");
    std::fs::write(&outside, tpf([texture("outside", 32)])).unwrap();
    let pool = project.pool();
    let memory = pool.load_data("c.tpf", tpf([texture("memory", 8)]), &all());
    finish(&Load::all([pool.load_container(&nested, &all()), pool.load_container(outside.clone(), &all()), memory]));
    let find = |name: &str| pool.find::<TextureResource>(name);
    let read = |name: &str| project.resources.read_texture(&find(name));
    assert_eq!(read("deeper").unwrap().bytes, texture("deeper", 16).bytes);
    assert_eq!(read("outside").unwrap().bytes, texture("outside", 32).bytes);
    assert!(matches!(read("memory"), Err(ReadTextureError::OnlyInMemory)));
    assert!(matches!(read("nothing"), Err(ReadTextureError::NotLoaded)));
    // By its name, wherever it is now
    std::fs::write(&outside, tpf([texture("other", 8), texture("outside", 64)])).unwrap();
    assert_eq!(read("outside").unwrap().bytes, texture("outside", 64).bytes);
    std::fs::write(&outside, tpf([texture("other", 8)])).unwrap();
    assert!(matches!(read("outside"), Err(ReadTextureError::Gone)));
    std::fs::remove_file(&outside).unwrap();
    assert!(matches!(read("outside"), Err(ReadTextureError::Container(ContainerError::Missing))));
}

#[test]
fn loads_end_on_a_card_that_is_lost() {
    let Some(project) = open(ProjectType::ER) else { return };
    let textures: Vec<_> = (0..40).map(|number| texture(&format!("t{number}"), 256)).collect();
    let first = project.put("a.tpf", tpf(textures.iter().take(20).cloned()));
    let second = project.put("b.tpf", tpf(textures.into_iter().skip(20)));
    let models = project.put_binder("c.chrbnd", &[("one.flver", "one")]);
    project.resources.set_settings(LoadSettings { budget: Some(100_000), ..project.settings.clone() });
    let load = project.pool().load_container(&first, &all());
    project._gpu.device.destroy();
    finish(&load);
    finish(&project.pool().load_containers([&second, &models], &all()));
    assert_eq!(project.model("one").as_deref(), Some("one"));
    until("the budget is given back", || project.resources.loading_memory().now == 0);
    let Project { resources, tables, _gpu, folder, .. } = project;
    let start = Instant::now();
    drop(resources);
    assert!(start.elapsed() < Duration::from_secs(4), "a thread was left behind");
    drop((tables, folder));
    _gpu.take_errors();
}

#[test]
fn one_resource_can_be_unloaded_while_it_is_in_use() {
    let Some(project) = open(ProjectType::ER) else { return };
    let path = project.put_binder("a.chrbnd", &[("one.flver", "one"), ("two.flver", "two")]);
    let one = project.pool().find::<Model>("one");
    let (send, heard) = mpsc::channel();
    let _listener = one.listen(AccessLevel::Drawing, move |change| {
        send.send(matches!(change, Change::Loaded(_))).unwrap();
    });
    let _use = one.acquire();
    finish(&project.pool().load_container(&path, &all()));
    assert!(heard.recv_timeout(LONG).unwrap());
    let entry = |name: &str| project.pool().entries().into_iter().find(|entry| entry.name == name).unwrap();
    assert!(entry("one").access.is_some() && entry("one").kind == Kind::Model);
    assert!(entry("one").uses == 1 && entry("two").uses == 0);

    project.pool().unload(Kind::Collision, "one");
    project.pool().unload(Kind::Model, "ONE");
    assert!(!heard.recv_timeout(LONG).unwrap());
    assert!(entry("one").access.is_none() && entry("one").uses == 1);
    assert!(entry("two").access.is_some() && !project.pool().is_container_loaded(&path));
    // The next load brings it back to the one who uses it
    finish(&project.pool().load_container(&path, &all()));
    assert!(heard.recv_timeout(LONG).unwrap());
}
