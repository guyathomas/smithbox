
// ---- Random edits ----

enum Op {
    Set(u32, &'static str, Value),
    Parent(u32, u32, usize),
    Order(DocId, Vec<u32>),
    Remove(DocId, Vec<u32>),
    Insert(DocId, Vec<Placed>),
}

/// Changes one map or several.
struct Ops(Vec<Op>);

impl Ops {
    /// Does all of them, and keeps what undoes them.
    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let session = project.parts.get_mut::<MapSession>()?;
        let mut changes = Changes::default();
        let mut undo = Vec::new();
        for op in self.0.drain(..) {
            let mut ids = Vec::new();
            let (doc, back) = match op {
                Op::Set(id, field, value) => {
                    let mut map = session.edit_map_of(id)?;
                    ids.push(id);
                    let old = map.set(id, &field.parse()?, value)?;
                    (map.map().id(), Op::Set(id, field, old))
                }
                Op::Parent(id, parent, index) => {
                    let mut map = session.edit_map_of(id)?;
                    changes.docs.push(map.map().doc_of(id)?);
                    ids.push(id);
                    let (parent, index) = map.set_parent(id, parent, index)?;
                    (map.map().id(), Op::Parent(id, parent, index))
                }
                Op::Order(doc, order) => (doc, Op::Order(doc, session.edit(doc)?.reorder(order)?)),
                Op::Remove(doc, objects) => {
                    let mut map = session.edit(doc)?;
                    changes.docs.extend(map.map().changes_of(&objects)?.docs);
                    (doc, Op::Insert(doc, map.remove(&objects)?))
                }
                Op::Insert(doc, objects) => {
                    ids = objects.iter().map(|object| object.id).collect();
                    session.edit(doc)?.insert(objects)?;
                    (doc, Op::Remove(doc, ids.clone()))
                }
            };
            changes.docs.extend(session.map(doc)?.changes_of(&ids)?.docs);
            if ids.is_empty() {
                changes.docs.push(doc);
            }
            undo.push(back);
        }
        undo.reverse();
        self.0 = undo;
        changes.docs.sort();
        changes.docs.dedup();
        Ok(changes)
    }
}

impl Action for Ops {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.swap(project)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }
    fn describe(&self) -> Description {
        Description::new("ops")
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % count.max(1)
    }
}

/// One change of a map, in two parts sometimes.
fn random_op(random: &mut Random, project: &Project, from: DocId, to: DocId) -> Vec<Op> {
    let session = project.parts.get::<MapSession>().unwrap();
    let map = session.map(from).unwrap();
    let count = map.objects().len();
    if count < 3 {
        return Vec::new();
    }
    let id = map.objects()[random.below(count)];
    let kind = map.entity(id).unwrap().kind();
    match random.below(8) {
        0 | 1 => vec![Op::Set(id, "Name", Value::String(format!("name {}", random.below(40))))],
        2 => vec![Op::Set(id, "Position", Value::Vector3(Vector3::new(random.below(9) as f32, 1.0, 2.0)))],
        3 => {
            let mut order = map.objects().to_vec();
            for _ in 0..random.below(5) {
                order.swap(random.below(count), random.below(count));
            }
            vec![Op::Order(from, order)]
        }
        4 => {
            let ids: BTreeSet<_> = (0..1 + random.below(3)).map(|_| map.objects()[random.below(count)]).collect();
            vec![Op::Remove(from, ids.into_iter().collect())]
        }
        5 if kind == EntityKind::Light => {
            let file = &map.files()[random.below(map.files().len())];
            let node = map.entity(file.node.unwrap()).unwrap();
            let is_there = node.children().contains(&id);
            let index = random.below(node.children().len() + 1 - usize::from(is_there));
            vec![Op::Parent(id, file.node.unwrap(), index)]
        }
        n => {
            // A copy, or the object itself in another map
            let is_moved = n == 7 && kind != EntityKind::Light && from != to;
            let target = session.map(if is_moved { to } else { from }).unwrap();
            let entity = map.entity(id).unwrap();
            let parent = if is_moved { target.root() } else { entity.parent().unwrap() };
            let children = target.entity(parent).unwrap().children().len();
            let placed = Placed {
                id: if is_moved { id } else { project.new_id() },
                index: random.below(target.objects().len() + 1),
                parent,
                child_index: random.below(children + 1),
                kind,
                data: entity.data().clone(),
            };
            let insert = Op::Insert(target.id(), vec![placed]);
            if is_moved { vec![Op::Remove(from, vec![id]), insert] } else { vec![insert] }
        }
    }
}

/// What is saved is on the disk.
fn check_saved(world: &World, note: &str) {
    let open_maps = world.host.shared.service::<dyn OpenMaps>().unwrap().clone();
    let maps = world.read(|project| {
        let session = project.parts.get::<MapSession>().unwrap();
        let docs = project.documents();
        let read = |map: &OpenMap| {
            let saved = !docs.is_unsaved(map.id());
            let files: Vec<_> = map.files().iter().filter(|file| !docs.is_unsaved(file.doc)).map(|file| {
                let node = map.entity(file.node.unwrap()).unwrap();
                (file.path.to_string(), node.children().iter().map(|id| map.name_of(*id).into_owned()).collect::<Vec<_>>())
            }).collect();
            (map.name().to_owned(), saved.then(|| open_maps.read(project, map.name()).unwrap().bytes.clone()), files)
        };
        session.in_file_order(project).unwrap().into_iter().map(read).collect::<Vec<_>>()
    });
    for (name, bytes, files) in maps {
        if let Some(bytes) = bytes {
            assert!(bytes == world.written(ProjectType::ER, &name), "{note}: {name}");
        }
        for (path, lights) in files {
            let data = fs::read(world.folder.join(format!("project{path}"))).unwrap();
            let btl = sb_containers::read_file_with::<sb_assets::Btl>(&data, &ReadOptions::default()).unwrap().0;
            let found: Vec<_> = btl.lights.iter().map(|light| {
                match sb_fields::get(light, "Name") { Ok(Value::String(name)) => name, other => panic!("{other:?}") }
            }).collect();
            assert_eq!(found, lights, "{note}: {path}");
        }
    }
}

#[test]
fn random() {
    let case = light_cases().into_iter().find(|case| case.name == "er").unwrap();
    let mut all = BTreeMap::<&str, usize>::new();
    for seed in 0..std::env::var("SEEDS").map_or(60, |n| n.parse().unwrap()) {
        let mut random = Random(seed + 1);
        let with_moves = seed % 2 == 0;
        let mut files: Vec<_> = case.files.iter().flat_map(|path| light_file(&case, path, "original")).collect();
        files.push((map_path(case.game, MAP), original(&case.name)));
        for map in [A, B] {
            files.push((map_path(case.game, map), small_map()));
        }
        let world = World::with_files(case.game, &files, &[]);
        let maps = [MAP, A, B];
        world.open_all(&maps);
        // Written once, as the reader and the writer are of a file that wasn't edited
        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = true);
        world.editor().save(&world.cx(), SaveScope::All).unwrap();
        world.settings(|settings| settings.MapEditor_Allow_Unmodified_Save = false);
        check_saved(&world, "at first");
        let states = || maps.map(|name| world.read(|project| {
            project.parts.get::<MapSession>().unwrap().find(name).map(|map| (map.id(), map.state()))
        }));
        // The step's docs, and every map before and after
        let mut steps: Vec<(usize, _, _)> = Vec::new();
        let mut at = 0;
        std::thread::scope(|scope| {
            let mut saving: Option<std::thread::ScopedJoinHandle<_>> = None;
            for turn in 0..60 {
                let note = format!("seed {seed} turn {turn}");
                let open: Vec<usize> = (0..3).filter(|index| world.is_open(maps[*index])).collect();
                let mut count = |what| *all.entry(what).or_default() += 1;
                match random.below(20) {
                    0..=8 => {
                        let which = open[random.below(open.len())];
                        let to = if with_moves { open[random.below(open.len())] } else { which };
                        let ops = world.edit(|project| {
                            let doc = |index: usize| project.parts.get::<MapSession>().unwrap().find(maps[index]).unwrap().id();
                            Ok(random_op(&mut random, project, doc(which), doc(to)))
                        });
                        if ops.is_empty() { continue; }
                        let before = states();
                        match world.try_edit(|project| project.execute(history(0), Box::new(Ops(ops)))) {
                            Ok(_) => {
                                steps.truncate(at);
                                steps.push((which, before, states()));
                                at += 1;
                                count("edit");
                            }
                            // Objects without a position or a name
                            Err(error) => {
                                assert!(error.code != ErrorCode::Internal, "{note}: {error:?}");
                                assert!(before == states(), "{note}");
                                count("refused");
                            }
                        }
                    }
                    9..=12 => {
                        let undone = world.edit(|project| project.undo(history(0)));
                        assert_eq!(undone.is_some(), at > 0, "{note}");
                        if at > 0 {
                            at -= 1;
                            let now = states();
                            let (which, before, _) = &steps[at];
                            for index in 0..3 {
                                if with_moves || index == *which { assert!(now[index] == before[index], "{note}"); }
                            }
                            count("undo");
                        }
                    }
                    13..=15 => {
                        let redone = world.edit(|project| project.redo(history(0)));
                        assert_eq!(redone.is_some(), at < steps.len(), "{note}");
                        if at < steps.len() {
                            let now = states();
                            let (which, _, after) = &steps[at];
                            for index in 0..3 {
                                if with_moves || index == *which { assert!(now[index] == after[index], "{note}"); }
                            }
                            at += 1;
                            count("redo");
                        }
                    }
                    16 => {
                        if let Some(save) = saving.take() {
                            let _: SaveReport = save.join().unwrap();
                        }
                        let world = &world;
                        saving = Some(scope.spawn(move || world.editor().save(&world.cx(), SaveScope::All).unwrap()));
                        count("save beside");
                    }
                    17 => {
                        if let Some(save) = saving.take() {
                            save.join().unwrap();
                        }
                        let report = world.editor().save(&world.cx(), SaveScope::All).unwrap();
                        let unsaved = world.read(|project| world.editor().unsaved(project)).len();
                        assert_eq!(unsaved, report.failed.len(), "{note}: {report:?}");
                        check_saved(&world, &note);
                        count(if unsaved == 0 { "save" } else { "save failed" });
                    }
                    _ if with_moves => {}
                    18 => {
                        if open.len() < 2 { continue; }
                        let gone = open[random.below(open.len())];
                        let touched = steps.iter().filter(|step| step.0 == gone).count();
                        assert_eq!(unload(&world, &[maps[gone]], Some("discard")).unwrap(), done(), "{note}");
                        at -= steps[..at].iter().filter(|step| step.0 == gone).count();
                        steps.retain(|step| step.0 != gone);
                        let left = world.read(|project| project.steps(history(0)));
                        assert_eq!((left.steps.len(), left.done), (steps.len(), at), "{note} {touched}");
                        count("unload");
                    }
                    _ => {
                        let closed: Vec<_> = (0..3).filter(|index| !open.contains(index)).collect();
                        if closed.is_empty() { continue; }
                        world.open(maps[closed[random.below(closed.len())]]);
                        count("load");
                    }
                }
            }
            if let Some(save) = saving.take() {
                save.join().unwrap();
            }
        });
        check_saved(&world, &format!("seed {seed} at the end"));
        while at > 0 {
            world.edit(|project| project.undo(history(0)));
            at -= 1;
            let now = states();
            let (which, before, _) = &steps[at];
            for index in 0..3 {
                if with_moves || index == *which { assert!(now[index] == before[index], "seed {seed}"); }
            }
        }
        check_saved(&world, &format!("seed {seed} undone"));
    }
    println!("{all:?}");
}
