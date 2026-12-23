//! What is read without the project, and a save that comes in between.

use crate::world::*;
use ed_fx::core::*;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_project::project_model::FileEntry;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use tracing::span::{Attributes, Id, Record};
use tracing::{Metadata, Subscriber};

const COMMON: &str = "/sfx/sfxbnd_commoneffects.ffxbnd.dcx";
const MAP: &str = "/sfx/sfxbnd_m10.ffxbnd.dcx";

/// Runs something at the first error in the log of this thread.
struct AtError<F>(Mutex<Option<F>>);

impl<F: FnOnce() + Send + 'static> Subscriber for AtError<F> {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::ERROR
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &tracing::Event<'_>) {
        let run = self.0.lock().unwrap().take();
        if let Some(run) = run {
            run();
        }
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// Adds a binder, and does something else after it was read and before the bank has it. What is read has a file that can't
/// be read as well, which is told in the log. Before the other thing the binder has only the good files again.
fn index_while(world: &Arc<World>, path: &str, change: impl FnOnce(&World) + Send + 'static) -> Vec<String> {
    let (there, file, good) = (world.clone(), format!("project{path}"), with(&effects_of(path)));
    world.write(&file, &with_damage(&effects_of(path)));
    let subscriber = AtError(Mutex::new(Some(move || {
        there.write(&file, &good);
        change(&there);
    })));
    let left_out = tracing::subscriber::with_default(subscriber, || index_binder(&world.cx(), &world.binder(path)));
    assert_eq!(Arc::strong_count(world), 1, "the change was made");
    left_out.unwrap()
}

fn effects_of(path: &str) -> Vec<(i32, &'static str)> {
    match path {
        COMMON => vec![(300, "small_ER.fxr"), (301, "empty_ER.fxr")],
        _ => vec![(400, "small_ER.fxr")],
    }
}

fn with(effects: &[(i32, &str)]) -> Vec<u8> {
    let files: Vec<_> = effects.iter().map(|(id, name)| (*id, format!("f{id:09}.fxr"), sample(name))).collect();
    bnd4(&files.iter().map(|(id, name, bytes)| (*id, name.as_str(), &**bytes)).collect::<Vec<_>>())
}

/// These effects and a damaged one.
fn with_damage(effects: &[(i32, &str)]) -> Vec<u8> {
    let file =
        |(id, name): &(i32, &str)| BinderFile::new(FileFlags::FLAG1, *id, Some(format!("f{id:09}.fxr")), sample(name));
    let mut files: Vec<_> = effects.iter().map(file).collect();
    let mut damaged = file(&(999, "empty_ER.fxr"));
    damaged.flags = FileFlags::FLAG1 | FileFlags::COMPRESSED;
    damaged.compression_type = DcxType::DcxDflt10000_24_9;
    files.push(damaged);
    let mut binder = sb_containers::write_file(&Bnd4 { files, ..Bnd4::default() }, DcxType::None).unwrap();
    let at = binder.windows(4).position(|part| part == b"DFLT").unwrap();
    binder[at + 8] ^= 0xFF;
    binder
}

fn world() -> Arc<World> {
    let files = [COMMON, MAP].map(|path| (format!("game{path}"), with(&effects_of(path))));
    let world = World::new(ProjectType::ER, &files.into());
    std::fs::create_dir_all(world.folder.join("project/sfx")).unwrap();
    Arc::new(world)
}

fn ids(world: &World) -> Vec<i32> {
    world.read(|bank| bank.effects().map(FxEntry::effect_id).collect())
}

fn on_disk(world: &World, id: i32) -> Vec<String> {
    world.read(|bank| bank.get(id).unwrap().on_disk().iter().map(|place| place.path().to_string()).collect())
}

#[test]
fn an_effect_that_a_save_removed_doesnt_come_back_with_what_was_read_before() {
    let world = world();
    let main = world.main(301);
    let left_out = index_while(&world, COMMON, move |world| {
        world.presence(&[main], false);
        world.save_all();
    });
    assert_eq!((left_out, ids(&world)), (vec![], vec![300, 400]));
    // The id is free, so the deletion can be undone
    world.undo();
    assert_eq!(world.main(301), main);
    world.save_all();
    assert_eq!(world.names_in(&format!("project{COMMON}")), ["f000000300.fxr", "f000000301.fxr"]);
}

#[test]
fn an_effect_isnt_taken_back_to_a_binder_that_it_left_meanwhile() {
    let world = world();
    let main = world.main(301);
    index_while(&world, COMMON, move |world| {
        world.move_to(main, &[MAP]);
        world.save_all();
    });
    assert_eq!(on_disk(&world, 301), [MAP]);
    assert!(world.read(|bank| !bank.entry(main).unwrap().is_moved()));
    world.put(main, &sample("rich_ER.fxr"));
    assert_eq!(world.save_all(), [MAP]);
}

#[test]
fn an_effect_that_was_saved_meanwhile_is_known() {
    let world = world();
    let main = world.main(300);
    let left_out = index_while(&world, COMMON, move |world| {
        world.put(main, &sample("rich_ER.fxr"));
        world.save_all();
    });
    assert!(left_out.is_empty(), "{left_out:?}");
}

/// The bank as it was has gone, and with it the documents.
#[test]
fn a_bank_that_was_loaded_again_meanwhile() {
    let world = world();
    // As many saves as there will be in the new bank
    world.put(world.main(400), &sample("rich_ER.fxr"));
    world.save_all();
    let left_out = index_while(&world, COMMON, |world| {
        load(&world.cx()).unwrap();
        index(&world.cx()).unwrap();
        world.presence(&[world.main(301)], false);
        world.save_all();
    });
    assert_eq!((left_out, ids(&world)), (vec![], vec![300, 400]));
}

/// When the binder is written, but the bank hasn't noted that yet.
#[test]
fn a_binder_that_is_added_during_a_save_waits_for_it() {
    let world = world();
    let new = world.make(5, &sample("small_ER.fxr"), &[COMMON]);
    world.presence(&[new], true);
    let adding = Arc::new(Mutex::new(None));
    let (there, task) = (Arc::downgrade(&world), adding.clone());
    world.during_the_save(move |project| {
        let world = there.upgrade().unwrap();
        let binder = world_binder(project, COMMON);
        *task.lock().unwrap() = Some(std::thread::spawn(move || index_binder(&world.cx(), &binder)));
        // The effect is in the file, but the bank only learns that at the end
        project.undo(HISTORY).map(drop)
    });
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let left_out = adding.lock().unwrap().take().unwrap().join().unwrap().unwrap();
    assert_eq!(left_out, ["f5"], "the bank has it as a deleted one");
    assert_eq!(world.read(|bank| bank.deleted().map(FxEntry::id).collect::<Vec<_>>()), [new]);
    world.save_all();
    assert_eq!(ids(&world), [300, 301, 400]);
}

fn world_binder(project: &Project, path: &str) -> FileEntry {
    let bank = project.parts.get::<FxBank>().unwrap();
    let places = bank.all().flat_map(FxEntry::binders);
    places.map(|place| &place.binder).find(|binder| binder.path.as_str() == path).unwrap().clone()
}

#[test]
fn many_saves_while_binders_are_added() {
    let world = world();
    let main = world.main(301);
    /// Also when the test fails.
    struct Ends(Arc<AtomicU32>);
    impl Drop for Ends {
        fn drop(&mut self) {
            self.0.store(1, Relaxed);
        }
    }
    let is_over = Arc::new(AtomicU32::new(0));
    let ends = Ends(is_over.clone());
    let add = |world: Arc<World>, is_over: Arc<AtomicU32>| {
        move || {
            let binder = world.binder(COMMON);
            let mut count = 0;
            while is_over.load(Relaxed) == 0 {
                index_binder(&world.cx(), &binder).unwrap();
                count += 1;
            }
            count
        }
    };
    let adding = std::thread::spawn(add(world.clone(), is_over.clone()));
    for _ in 0..25 {
        world.presence(&[main], false);
        world.save_all();
        assert_eq!(ids(&world), [300, 400]);
        world.undo();
        assert_eq!(world.main(301), main);
        world.save_all();
    }
    drop(ends);
    assert!(adding.join().unwrap() > 0);
    assert_eq!(on_disk(&world, 301), [COMMON]);
}

/// Encodes nothing, but saves while an import is being made.
struct SavingCodec(Arc<World>);

impl TextureCodec for SavingCodec {
    fn encode(&self, _: &[u8], _: &str, _: sb_assets::tpf::DxgiFormat) -> Result<Vec<u8>> {
        self.0.save_all();
        Ok(crate::import::texture(crate::import::BC3).0)
    }
    fn format_byte(&self, _: ProjectType, _: sb_assets::tpf::DxgiFormat) -> u8 {
        5
    }
    fn with_game_names(&self, dds: Vec<u8>) -> Vec<u8> {
        dds
    }
}

#[test]
fn a_sample_from_before_a_save_isnt_kept() {
    let world = Arc::new(World::of("er_files"));
    let kind = ResourceKind::Texture;
    let main = world.main(310);
    let before = world.sample_of(kind, &world.binder(COMMON)).unwrap().bytes.clone();
    let new = crate::import::texture(crate::import::BC3).1;
    assert_ne!(before, new);
    // One that is read before the save, and one that was known when it began
    let path = world.folder.join("a.png");
    std::fs::write(&path, b"image").unwrap();
    for bytes in [new.clone(), before] {
        world.stage(main, 300, kind, None, bytes.clone());
        let import = NewImport { doc: main, kind, id: 9, texture_type: None, path: path.clone() };
        let waiting = import_resource(&world.cx(), &import, &SavingCodec(world.clone())).unwrap();
        assert_eq!(world.sample_of(kind, &world.binder(COMMON)).unwrap().bytes, bytes);
        world.edit(|project| Ok(project.parts.get_mut::<FxBank>()?.remove_pending(&waiting)));
    }
}

/// Says that it was asked, and answers when it is told to.
struct SlowCodec {
    asked: Mutex<Sender<()>>,
    go: Mutex<Receiver<()>>,
}

impl TextureCodec for SlowCodec {
    fn encode(&self, _: &[u8], _: &str, _: sb_assets::tpf::DxgiFormat) -> Result<Vec<u8>> {
        self.asked.lock().unwrap().send(()).unwrap();
        self.go.lock().unwrap().recv().unwrap();
        Ok(crate::import::texture(crate::import::BC3).0)
    }
    fn format_byte(&self, _: ProjectType, _: sb_assets::tpf::DxgiFormat) -> u8 {
        5
    }
    fn with_game_names(&self, dds: Vec<u8>) -> Vec<u8> {
        dds
    }
}

#[test]
fn a_sample_that_was_known_during_a_save_isnt_kept() {
    let world = Arc::new(World::of("er_files"));
    let (kind, main) = (ResourceKind::Texture, world.main(310));
    let path = world.folder.join("a.png");
    std::fs::write(&path, b"image").unwrap();
    let import = NewImport { doc: main, kind, id: 9, texture_type: None, path };
    let ((asked, is_asked), (go, is_told)) = (channel(), channel());
    let codec = Arc::new(SlowCodec { asked: Mutex::new(asked), go: Mutex::new(is_told) });
    let start = {
        let world = Arc::downgrade(&world);
        move || {
            let (world, import, codec) = (world.upgrade().unwrap(), import.clone(), codec.clone());
            std::thread::spawn(move || import_resource(&world.cx(), &import, &*codec).map(drop))
        }
    };
    // Now the bank knows the sample
    let first = start();
    is_asked.recv().unwrap();
    go.send(()).unwrap();
    first.join().unwrap().unwrap();

    let new = crate::import::texture(crate::import::BC3).1;
    world.stage(main, 300, kind, None, new.clone());
    let second = Arc::new(Mutex::new(None));
    let (there, is_asked) = (second.clone(), Mutex::new(is_asked));
    world.before_write(move |_| {
        let mut second = there.lock().unwrap();
        if second.is_none() {
            *second = Some(start());
            is_asked.lock().unwrap().recv().unwrap();
        }
        Ok(())
    });
    world.save_all();
    go.send(()).unwrap();
    second.lock().unwrap().take().unwrap().join().unwrap().unwrap();
    assert_eq!(world.sample_of(kind, &world.binder(COMMON)).unwrap().bytes, new);
}
