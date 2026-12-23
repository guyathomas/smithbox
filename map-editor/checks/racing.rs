
#[test]
fn racing() {
    for seed in 0..std::env::var("SEEDS").map_or(40, |n| n.parse().unwrap()) {
        let names: Vec<String> = (10..18).map(|n| format!("m{n}_00_00_00")).collect();
        let data = small_map();
        let maps: Vec<_> = names.iter().map(|name| (name.as_str(), data.as_slice())).collect();
        let world = World::new(ProjectType::ER, &maps, &[FileKind::AIP]);
        let counts = Mutex::new(BTreeMap::<String, usize>::new());
        std::thread::scope(|scope| {
            for thread in 0..4 {
                let (world, names, counts) = (&world, &names, &counts);
                scope.spawn(move || {
                    let mut random = Random(seed * 10 + thread + 1);
                    for _ in 0..80 {
                        let map = &names[random.below(names.len())];
                        let views: Vec<u32> = world.read(|project| views(project).unwrap().iter().map(|v| v.view).collect());
                        let view = views[random.below(views.len())];
                        let answer = ["Save", "Discard"].get(random.below(3));
                        let (name, args) = match random.below(15) {
                            0..=3 => ("map/load", json!({ "view": view, "map": map, "select": random.below(2) == 0, "atOnce": random.below(4) == 0 })),
                            4 => ("map/load-all", json!({ "view": view, "maps": &names[random.below(8)..], "preferred": map })),
                            5 => ("map/unload", json!({ "maps": [map], "answer": answer })),
                            6 => ("map/unload-all", json!({ "view": view, "answer": answer })),
                            7 => ("map/open-view", json!(null)),
                            8 => ("map/close-view", json!({ "view": view, "answer": answer })),
                            9 => ("map/save", json!({ "maps": [map, &names[0]] })),
                            10 => ("map/pick", json!({ "view": view, "map": map })),
                            11 => {
                                let _ = world.try_edit(|project| navigate(project, &["select", map, "first", "Region"]));
                                continue;
                            }
                            12 => {
                                let _ = world.try_edit(|project| {
                                    let session = project.parts.get::<MapSession>()?;
                                    let Some(map) = session.find(map) else { return Ok(()) };
                                    let (view, object) = (map.view(), map.objects()[random.below(3)]);
                                    MapViews::update(project, view, |view| view.select(&[object], SelectMode::Replace))?;
                                    project.execute(history(view), Set::text(object, "Name", &format!("name {}", random.below(9)))).map(drop)
                                });
                                continue;
                            }
                            13 => {
                                world.edit(|project| project.undo(history(view)));
                                continue;
                            }
                            _ => {
                                let list = world.host.shared.tasks().list();
                                if !list.is_empty() {
                                    let task = list[random.below(list.len())].id;
                                    let _ = world.host.shared.tasks().cancel(task);
                                }
                                continue;
                            }
                        };
                        let result = world.call(name, args);
                        let text = match &result {
                            Ok(value) if name.contains("load") || name.contains("close") => format!("{name} {}", value["Ask"]["title"]),
                            Ok(_) => format!("{name} ok"),
                            Err(error) => format!("{name} {:?} {}", error.code, error.message.replace(|c: char| c.is_ascii_digit(), "#")),
                        };
                        *counts.lock().entry(text).or_default() += 1;
                        world.read(|project| {
                            let session = project.parts.get::<MapSession>().unwrap();
                            let open: Vec<_> = session.maps().iter().map(OpenMap::name).collect();
                            assert_eq!(open.iter().collect::<BTreeSet<_>>().len(), open.len(), "{open:?}");
                            let views = views(project).unwrap();
                            for map in session.maps() {
                                assert!(views.iter().any(|view| view.view == map.view()), "seed {seed}: {} in a closed view", map.name());
                            }
                            for view in &views {
                                for object in &view.objects {
                                    assert_eq!(session.map_of(*object).unwrap().view(), view.view, "seed {seed}");
                                }
                            }
                            for (map, view, _) in project.parts.get::<MapLoads>().unwrap().pending(&project.shared) {
                                assert!(views.iter().any(|v| v.view == view), "seed {seed}: {map} loads in a closed view");
                            }
                        });
                    }
                });
            }
        });
        // A load that is cancelled before it began is noticed at the next request
        world.finish_loads();
        let _ = world.call("map/load", json!({ "view": world.read(|p| p.parts.get::<MapViews>().unwrap().active()), "map": names[0], "select": false, "atOnce": false }));
        world.finish_loads();
        let left = world.read(|project| project.parts.get::<MapLoads>().unwrap().pending(&project.shared).len());
        assert_eq!(left, 0, "seed {seed}");
        if seed == 0 {
            println!("{:#?}", counts.lock());
        }
    }
}
