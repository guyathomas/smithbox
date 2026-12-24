//! Everything that has a way back, alone and in long random orders with saves in between.

use crate::projects::stored;
use crate::world::*;
use ed_fx::core::binders::EffectTable;
use ed_fx::core::*;
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::Edit;
use sb_fxmodel::fx_model::FxEffect;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// Everything of the bank that an undo has to bring back.
fn snapshot(project: &Project) -> Vec<String> {
    let bank = project.parts.get::<FxBank>().unwrap();
    let line = |entry: &FxEntry| {
        let bytes = bank.source(entry.id()).unwrap().to_bytes().unwrap();
        let (list, record) = (entry.resource_list(), entry.record());
        format!(
            "{:?} {} {} {:?} {:?} {:?} {} {list:?} {record:?} {}",
            entry.id(),
            entry.effect_id(),
            entry.stem(),
            entry.versions(),
            entry.binders(),
            entry.on_disk(),
            entry.alias(),
            hash(&bytes),
        )
    };
    let deleted = bank.deleted().map(|entry| format!("deleted {}", line(entry)));
    bank.all().map(line).chain(deleted).collect()
}

/// Does an action and checks its undo and redo. An undo counts as an edit, so all are unsaved before it.
fn check(world: &World, action: impl Action + 'static) {
    world.edit(|project| {
        let documents: Vec<_> = project.documents().ids().collect();
        documents.into_iter().for_each(|doc| project.mark_unsaved(doc));
        assert_undo(project, HISTORY, Box::new(action), snapshot);
        Ok(())
    });
}

fn check_all(world: &World, id: i32, version: usize, other: &str, places: &[&str]) {
    let doc = world.read(|bank| bank.get(id).unwrap().versions()[version]);
    let main = world.main(id);
    check(world, Presence { main, add: false });
    world.undo();
    let new = world.make(id + 1, &sample(other), places);
    check(world, Presence { main: new, add: true });
    check(world, exchange(main, world.make(id, &sample(other), places)));
    world.undo();
    check(world, exchange(new, main_of_new(world, id + 2, other, places)));
    let binders = |paths: &[&str]| {
        let binders: Vec<_> = paths.iter().map(|path| world.binder(path)).collect();
        world.read(|bank| {
            binders.iter().map(|binder| bank.place_in(binder, bank.entry(doc).unwrap())).collect::<Vec<_>>()
        })
    };
    let moved = match world.read(|bank| bank.entry(doc).unwrap().binders().len()) {
        // A second version may not go where the first one is
        _ if version > 0 => &[DES[2], "/sfx/ds_sfxbnd_commonresources.ffxbnd.dcx"],
        count if count == places.len() => &places[..1],
        _ => places,
    };
    check(world, Move { doc, binders: binders(moved) });
    check(world, Rename { doc, alias: "Sparks".to_owned() });
    check(
        world,
        SetList { doc, list: ResourceList { content: Some(b"a"[..].into()), is_replacing: true, copy_of: Some(3) } },
    );
    check(world, SetRecord { doc, record: RecordState::needed(Some(3)) });
    check(world, Replace { doc, effect: world.effect_for(doc, &sample(other)) });
    check(world, SetId { doc, id: 8 });
    assert_eq!(world.edit(|project| Ok(project.steps(HISTORY).undo.len())), 8);
}

fn main_of_new(world: &World, id: i32, other: &str, places: &[&str]) -> DocId {
    world.make(id, &sample(other), places)
}

const ER: [&str; 3] =
    ["/sfx/sfxbnd_commoneffects.ffxbnd.dcx", "/sfx/sfxbnd_m10.ffxbnd.dcx", "/sfx/sfxbnd_c2040.ffxbnd.dcx"];
const DES: [&str; 3] =
    ["/sfx/ds_sfxbnd_commoneffects.ffxbnd.dcx", "/sfx/ds_sfxbnd_m01.ffxbnd.dcx", "/sfx/ds_sfxbnd_main.ffxbnd.dcx"];
const DS2: [&str; 2] = ["/sfx/sfx9999.ffxbnd.dcx", "/sfx/sfx5035.ffxbnd.dcx"];

#[test]
fn every_change_has_a_way_back() {
    check_all(&World::of("er_change"), 310, 0, "rich_ER.fxr", &ER[..2]);
    check_all(&World::of("ds2_tables"), 30, 0, "ds2_random8.bin", &DS2);
    let world = World::of("des_change");
    check_all(&world, 30, 0, "des_random3.bin", &DES[..1]);
    check_all(&World::of("des_change"), 30, 1, "des_random3.bin", &DES);
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
    result.unwrap_err().code
}

#[test]
fn what_cant_be_done_changes_nothing() {
    let world = World::of("er_change");
    let [main, other] = [300, 301].map(|id| world.main(id));
    let same_id = world.make(300, &sample("small_ER.fxr"), &ER[..1]);
    let before = world.edit(|project| Ok(snapshot(project)));
    let edit = |edit: &dyn Fn(&mut FxBank) -> Result<()>| {
        code(world.host.edit_project(world.id, |project| edit(project.parts.get_mut::<FxBank>()?)))
    };
    let execute =
        |action: Box<dyn Action>| code(world.host.edit_project(world.id, |project| project.execute(HISTORY, action)));
    assert_eq!(edit(&|bank| bank.add(same_id)), ErrorCode::Refused);
    assert_eq!(execute(Box::new(Presence { main: same_id, add: true })), ErrorCode::Refused);
    assert_eq!(execute(Box::new(exchange(other, same_id))), ErrorCode::Refused, "the first half is undone");
    assert_eq!(edit(&|bank| bank.remove(same_id)), ErrorCode::NotFound);
    world.edit(|project| project.parts.get_mut::<FxBank>()?.add(main));
    assert_eq!(edit(&|bank| bank.set_binders(main, vec![]).map(drop)), ErrorCode::Refused);
    assert_eq!(edit(&|bank| bank.edit(other).map(drop)), ErrorCode::NotLoaded);
    let gone = DocId(99_999);
    assert_eq!(edit(&|bank| bank.add(gone)), ErrorCode::NotFound);
    assert_eq!(edit(&|bank| bank.remove(gone)), ErrorCode::NotFound);
    assert_eq!(edit(&|bank| bank.edit(gone).map(drop)), ErrorCode::NotFound);
    assert_eq!(edit(&|bank| bank.set_alias(gone, String::new()).map(drop)), ErrorCode::NotFound);
    assert_eq!(edit(&|bank| bank.source(gone).map(drop)), ErrorCode::NotFound);

    let of_another_game = World::of("ds2_tables");
    let effect = of_another_game.effect_for(of_another_game.main(30), &sample("ds2_random8.bin"));
    assert_eq!(edit(&|bank| bank.replace_effect(main, effect.clone()).map(drop)), ErrorCode::Invalid);
    let new = |effect: &FxEffect, places: &[&str], effect_id| NewEntry {
        effect_id,
        effect: effect.clone(),
        binders: places.iter().map(|path| BinderRef::new(world.binder(path), "f.fxr")).collect(),
        resource_list: ResourceList::default(),
        record: RecordState::default(),
        alias: String::new(),
    };
    let make = |new: NewEntry| world.host.edit_project(world.id, |project| new_entry(project, new));
    assert_eq!(code(make(new(&effect, &ER[..1], 1))), ErrorCode::Invalid);
    let effect = world.effect_for(main, &sample("small_ER.fxr"));
    assert_eq!(code(make(new(&effect, &[], 1))), ErrorCode::Invalid);
    // The version of an effect that isn't the main one can't be taken alone
    let demons = World::of("des_change");
    let second = demons.read(|bank| bank.get(30).unwrap().versions()[1]);
    let add = demons.host.edit_project(demons.id, |project| project.parts.get_mut::<FxBank>()?.add(second));
    let place = demons.read(|bank| bank.get(30).unwrap().binders()[0].clone());
    let join = demons.host.edit_project(demons.id, |project| {
        project.parts.get_mut::<FxBank>()?.set_binders(second, vec![place]).map(drop)
    });
    assert_eq!(code(join), ErrorCode::Refused);
    assert_eq!(code(add), ErrorCode::Internal);
    assert_eq!(world.edit(|project| Ok(snapshot(project))), before);

    let unread = World::unread(ProjectType::ER, &Files::new());
    let new = new(&effect, &ER[..1], 1);
    assert_eq!(code(unread.host.edit_project(unread.id, |project| new_entry(project, new))), ErrorCode::NotLoaded);
}

#[test]
fn a_change_goes_up_in_the_versions() {
    let world = World::of("er_change");
    let main = world.main(300);
    let numbers = || world.read(|bank| (bank.version(), bank.resource_version(), bank.entry(main).unwrap().revision()));
    let first = numbers();
    world.execute(Rename { doc: main, alias: "a".to_owned() });
    let second = numbers();
    assert_eq!((second.0 > first.0, second.1, second.2), (true, first.1, first.2));
    world.put(main, &sample("rich_ER.fxr"));
    let third = numbers();
    assert_eq!((third.0, third.1, third.2 > second.2), (second.0, second.1, true));
    world.stage(main, 9, ResourceKind::Texture, None, vec![1]);
    assert!(numbers().1 > third.1);
    let before = numbers();
    world.edit(|project| reload(project, main));
    assert!(numbers().2 > before.2);
}

type Change = Box<dyn FnOnce(&mut Project) -> Result<()> + Send>;

/// What a user may do in a long session.
struct Session {
    world: World,
    random: u32,
    samples: &'static [&'static str],
    places: &'static [&'static str],
    next_id: i32,
    /// Which of the places can't be written, from 1 up.
    fails: Arc<AtomicUsize>,
    /// Done once, when a save writes its first file.
    meanwhile: Arc<Mutex<Option<Change>>>,
}

impl Session {
    fn new(name: &str, seed: u32, samples: &'static [&'static str], places: &'static [&'static str]) -> Self {
        let world = World::of(name);
        let fails = Arc::new(AtomicUsize::new(0));
        let switch = fails.clone();
        let meanwhile = Arc::new(Mutex::new(None::<Change>));
        let (change, host, id) = (meanwhile.clone(), Arc::downgrade(&world.host), world.id);
        world.before_write(move |path| {
            if let Some(change) = change.lock().unwrap().take() {
                host.upgrade().unwrap().edit_project(id, change)?;
            }
            match places.get(switch.load(Relaxed).wrapping_sub(1)) {
                Some(place) if *place == path => Err(AppError::internal("The disk is full")),
                _ => Ok(()),
            }
        });
        Self { world, random: seed, samples, places, next_id: 1000, fails, meanwhile }
    }

    fn next(&mut self, limit: usize) -> usize {
        self.random = self.random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.random >> 8) as usize % limit
    }

    fn one_of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.next(items.len())]
    }

    /// Any binders, but at least one.
    fn some_places(&mut self) -> Vec<&'static str> {
        let count = 1 + self.next(self.places.len());
        let first = self.next(self.places.len());
        (0..count).map(|index| self.places[(first + index) % self.places.len()]).collect()
    }

    fn step(&mut self) {
        let mains = self.world.read(|bank| bank.effects().map(FxEntry::id).collect::<Vec<_>>());
        if mains.len() < 3 {
            return self.make_one();
        }
        let main = self.one_of(&mains);
        let name = self.one_of(self.samples);
        let bytes = sample(name);
        match self.next(18) {
            0..=2 => self.world.put(main, &bytes),
            3 => self.world.presence(&[main], false),
            4 | 5 => self.make_one(),
            // The list doesn't offer it for effects with versions
            6 | 7 if self.world.read(|bank| bank.entry(main).unwrap().versions().len() == 1) => {
                let places = self.some_places();
                self.world.move_to(main, &places);
            }
            8..=10 => _ = self.world.edit(|project| project.undo(HISTORY)),
            11 | 12 => _ = self.world.edit(|project| project.redo(HISTORY)),
            13 => {
                let id = 100 + self.next(3) as i32;
                self.world.stage(main, id, ResourceKind::Texture, None, bytes);
            }
            14 => _ = self.world.edit(close_unused),
            15 => {
                let fails = self.next(2 * self.places.len() + 1);
                self.fails.store(fails, Relaxed);
                let is_alone = self.next(2) == 0;
                if !is_alone {
                    let change = self.change(main, &bytes);
                    *self.meanwhile.lock().unwrap() = Some(change);
                }
                let report = self.world.save();
                let is_saved = self.world.unsaved().is_empty();
                // What failed can be dropped meanwhile, and then it is as in the files
                let is_right = !is_alone || report.failed.is_empty() == is_saved;
                assert!(is_right, "{report:?} {:?}", self.world.unsaved());
                *self.meanwhile.lock().unwrap() = None;
                self.fails.store(0, Relaxed);
            }
            16 => self.world.edit(|project| reload(project, main)),
            17 => {
                let binder = self.one_of(self.places);
                let state = || {
                    let unsaved = self.world.unsaved();
                    self.world.read(|bank| (bank.effects().map(FxEntry::id).collect::<Vec<_>>(), unsaved))
                };
                let before = state();
                index_binder(&self.world.cx(), &self.world.binder(binder)).unwrap();
                assert_eq!(state(), before, "the bank knew the binder");
            }
            _ => {}
        }
    }

    /// What the user does while a save runs.
    fn change(&mut self, main: DocId, bytes: &[u8]) -> Change {
        let effect = self.world.effect_for(main, bytes);
        match self.next(6) {
            0 | 1 => Box::new(|project| project.undo(HISTORY).map(drop)),
            2 => Box::new(|project| project.redo(HISTORY).map(drop)),
            3 => Box::new(move |project| {
                project.execute(HISTORY, Box::new(Presence { main, add: false }))?;
                close_unused(project).map(drop)
            }),
            4 => Box::new(move |project| project.execute(HISTORY, Box::new(Replace { doc: main, effect })).map(drop)),
            _ => Box::new(move |project| reload(project, main)),
        }
    }

    fn make_one(&mut self) {
        let (places, name, id) = (self.some_places(), self.one_of(self.samples), self.new_id());
        let new = self.world.make(id, &sample(name), &places);
        self.world.execute(SetRecord { doc: new, record: RecordState::needed(Some(30)) });
        self.world.presence(&[new], true);
    }

    fn new_id(&mut self) -> i32 {
        let deleted = self.world.read(|bank| bank.deleted().map(FxEntry::effect_id).collect::<Vec<_>>());
        let free: Vec<_> = deleted.into_iter().filter(|id| self.world.read(|bank| bank.get(*id).is_none())).collect();
        if self.next(2) == 0 && !free.is_empty() {
            return self.one_of(&free);
        }
        self.next_id += 1;
        self.next_id
    }

    /// The files have what the bank says, however it came to that.
    fn finish(self, what: &str) {
        let world = &self.world;
        world.save_all();
        assert_eq!(world.save(), SaveReport::default(), "{what}: there is nothing left to save");
        let kept = stored(world);
        let contents: Vec<_> = world.read(|bank| {
            bank.all()
                .map(|entry| (hash(&bank.source(entry.id()).unwrap().to_bytes().unwrap()), entry.is_moved()))
                .collect()
        });
        let textures = world.read(|bank| bank.resources(ResourceKind::Texture).len());
        load(&world.cx()).unwrap();
        index(&world.cx()).unwrap();
        assert_eq!(stored(world), kept, "{what}");
        assert_eq!(world.read(|bank| bank.resources(ResourceKind::Texture).len()), textures, "{what}");
        assert!(contents.iter().all(|(_, is_moved)| !is_moved), "{what}");
        self.check_tables(what);
    }

    /// All that had a record before or asked for one have it, and no others do.
    fn check_tables(&self, what: &str) {
        if self.places[0] != DS2[0] {
            return;
        }
        let ids = self.world.read(|bank| bank.effects().map(FxEntry::effect_id).collect::<Vec<_>>());
        let path = format!("project{}", DS2[0]);
        if !self.world.folder.join(&path).exists() {
            return;
        }
        for name in ["sfxParameter.sfxparam", "sfxDebugParameter.sfxparam"] {
            let table = EffectTable::read(&self.world.bytes_in(&path, name)).unwrap();
            // Effect 20 has none in the second table, and gets one when a save removed it before an undo, as in C#
            let is_known = |id: &i32| *id != 20 || name == "sfxParameter.sfxparam";
            let expected: Vec<_> = ids.iter().copied().filter(is_known).collect();
            let found: Vec<_> = table.records().keys().copied().filter(is_known).collect();
            assert_eq!(found, expected, "{what}: {name}");
        }
    }
}

#[test]
fn long_sessions_end_with_the_files_as_they_should_be() {
    let er: &[&str] = &["small_ER.fxr", "rich_ER.fxr", "empty_ER.fxr", "mixed_ER.fxr", "modifiers_ER.fxr"];
    let ds2: &[&str] = &["ds2_random8.bin", "ds2_random9.bin", "ds2_random10.bin", "ds2_random3.bin"];
    let des: &[&str] = &["des_random3.bin", "des_random5.bin", "des_random6.bin", "des_v3.bin"];
    let seeds = std::env::var("ED_FX_SEEDS").ok().and_then(|seeds| seeds.parse().ok()).unwrap_or(5);
    for seed in 0..seeds {
        for (name, samples, places) in
            [("er_files", er, &ER[..]), ("ds2_tables", ds2, &DS2[..]), ("des_files", des, &DES[..])]
        {
            let mut session = Session::new(name, seed * 7919 + 1, samples, places);
            for _ in 0..70 {
                session.step();
            }
            session.finish(&format!("{name}, {seed}"));
        }
    }
}
