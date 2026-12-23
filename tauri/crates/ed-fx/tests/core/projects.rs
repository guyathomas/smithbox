//! Small projects of every game, with the same steps as in C#. After each save the index and the binders must be the same.

use crate::world::*;
use ed_fx::core::binders::SfxBinder;
use ed_fx::core::*;
use sb_contract::*;
use sb_edit::Edit;
use sb_project::project_model::FileData;
use sb_project::vfs::VfsPath;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;

macro_rules! cases {
    ($($name:ident)*) => {
        const CASES: &[&str] = &[$(stringify!($name)),*];
        $(#[test]
        fn $name() {
            check(stringify!($name));
        })*
    };
}

cases! {
    des_change des_files des_resources des_missing ds1 ds1r ds2_tables ds2_files ds2s_tables ds2s_files bb ds3 sdt er_change
    er_files er_resources er_missing ac6 nr
}

fn short(path: &VfsPath) -> String {
    path.as_str()["/sfx/".len()..].replace(".ffxbnd", "")
}

fn places<'a>(places: impl IntoIterator<Item = &'a BinderRef>) -> String {
    let mut places: Vec<_> = places.into_iter().collect();
    places.sort_by_key(|place| place.path().as_str().to_uppercase());
    let place = |place: &&BinderRef| format!("{}|{}", short(place.path()), place.name);
    places.iter().map(place).collect::<Vec<_>>().join(", ")
}

fn effect_line(bank: &FxBank, project: &Project, entry: &FxEntry) -> String {
    let hash_of = |source: Option<EffectSource>| source.map_or("-".to_owned(), |file| hash(&file.to_bytes().unwrap()));
    let game = Some(entry.vanilla()).filter(|status| *status == VanillaStatus::Modified);
    let flags = [
        (entry.is_new(), " new"),
        (project.documents().is_unsaved(entry.id()), " unsaved"),
        (entry.record().is_needed, " record"),
    ];
    format!(
        "effect {} {} \"{}\" {:?} {} {} list {}{} in {} on {}",
        entry.effect_id(),
        entry.stem(),
        entry.alias(),
        entry.vanilla(),
        hash_of(bank.saved_source(entry.id()).unwrap()),
        hash_of(game.and_then(|_| bank.vanilla_source(entry.id()).unwrap())),
        entry.resource_list().content.as_deref().map_or("-".to_owned(), hash),
        flags.iter().filter(|(is_set, _)| *is_set).map(|(_, name)| *name).collect::<String>(),
        places(entry.binders()),
        places(entry.on_disk()),
    )
}

const KINDS: [(&str, ResourceKind); 3] =
    [("texture", ResourceKind::Texture), ("model", ResourceKind::Model), ("anibnd", ResourceKind::Animation)];

/// Everything the bank knows, as the generator writes it.
fn dump(world: &World) -> BTreeSet<String> {
    let dump = |project: &Project| {
        let bank = project.parts.get::<FxBank>()?;
        let mut lines: Vec<String> = bank.all().map(|entry| effect_line(bank, project, entry)).collect();
        lines.extend(bank.deleted().map(|entry| format!("deleted {}", entry.effect_id())));
        for (name, kind) in KINDS {
            lines.extend(bank.resources(kind).iter().map(|r| format!("{name} {} {}", r.name, places(&r.places))));
        }
        lines.extend(bank.table_binders().iter().map(|binder| format!("tables in {}", short(&binder.path))));
        lines.extend(bank.pending_resources().map(|resource| {
            let (kind, _) = KINDS.into_iter().find(|(_, kind)| *kind == resource.kind).unwrap();
            let binders: Vec<_> = resource.binders().map(|binder| short(&binder.path)).collect();
            let what = if resource.is_replacing { "replaces" } else { "adds" };
            let id = resource.id.unwrap_or(-1);
            format!("waiting {kind} {id} {} {} {what} {}", resource.name, resource.file_name, binders.join(", "))
        }));
        let naming = if bank.has_typed_textures() { "typed" } else { "plain" };
        lines.push(format!(
            "next {} {} {} {} {naming}",
            bank.free_id(20).unwrap(),
            bank.stem_for(77),
            bank.stem_for(1_234_567_890),
            bank.free_resource_id(),
        ));
        lines.extend(KINDS.iter().map(|(name, kind)| {
            let (short, long) = (bank.resource_stem(*kind, 17, Some("n")), bank.resource_stem(*kind, 1_234_567, None));
            let (extension, digits) = (bank.resource_extension(*kind), bank.resource_digits(*kind));
            format!("names {name} {short} {long}{extension} {digits}")
        }));
        lines.extend(bank.all().flat_map(FxEntry::binders).map(|place| {
            let resources = bank.resource_binder(&place.binder);
            format!("{} has its resources in {}", short(place.path()), short(&resources.path))
        }));
        Ok(lines.into_iter().collect())
    };
    world.host.read_project(world.id, dump).unwrap()
}

/// The lines after a change that the generator noted.
fn change(lines: &mut BTreeSet<String>, changed: &[String]) {
    for line in changed {
        match line.split_at(1) {
            ("-", line) => assert!(lines.remove(line), "{line}"),
            (_, line) => assert!(lines.insert(line.to_owned()), "{line}"),
        }
    }
}

#[track_caller]
fn assert_same(ours: &BTreeSet<String>, theirs: &BTreeSet<String>, what: &str) {
    let missing: Vec<_> = theirs.difference(ours).collect();
    let more: Vec<_> = ours.difference(theirs).collect();
    assert!(missing.is_empty() && more.is_empty(), "{what}\nmissing: {missing:#?}\nmore: {more:#?}");
}

/// A binder as the generator lists it: its compression and a hash of it without that, then its files.
fn listing(data: &[u8]) -> Vec<String> {
    let options = Default::default();
    let Ok((binder, compression)) = SfxBinder::read(data, true, &options) else { return vec![hash(data)] };
    let plain = sb_containers::unwrap_dcx(data, &options).unwrap().0;
    let name = serde_json::to_value(compression).unwrap();
    let mut lines = vec![format!("{} {}", name.as_str().unwrap(), hash(&plain))];
    lines.extend(binder.files().iter().map(|file| {
        let name = file.name.as_deref().unwrap_or_default();
        format!("{} {} {name} {} {}", file.id, file.flags.bits(), file.bytes.len(), hash(&file.bytes))
    }));
    lines
}

fn listings(files: &Files) -> BTreeMap<String, Vec<String>> {
    files.iter().map(|(name, data)| (name.clone(), listing(data))).collect()
}

struct Run {
    world: World,
    lines: BTreeSet<String>,
    written: BTreeMap<String, Vec<String>>,
    gone: HashMap<i32, DocId>,
}

impl Run {
    fn version(&self, step: &Step) -> DocId {
        self.world.read(|bank| bank.get(step.id).unwrap().versions()[step.version])
    }

    /// The bytes of the effect that a step has. Those of `sb-fx` get the id.
    fn effect(step: &Step) -> Vec<u8> {
        step.sample.as_deref().map_or_else(|| from_base64(&step.bytes), sample)
    }

    fn new_effect(&mut self, step: &Step) {
        let binders: Vec<_> = step.binders.iter().map(|path| self.world.binder(path)).collect();
        let doc = self.world.edit(|project| {
            let bank = project.parts.get::<FxBank>()?;
            let stem = bank.stem_for(step.id);
            let some = |id: i32| Some(id).filter(|id| *id != 0);
            let mut record = RecordState::default();
            if !bank.table_binders().is_empty() {
                record = RecordState::needed(some(step.like));
            }
            if let Some(table) = &step.table {
                record.keep(&binders[0].path, table, from_base64(&step.record));
            }
            let like = some(step.like).map(|id| bank.get(id).unwrap().resource_list().content.clone());
            let new = NewEntry {
                effect_id: step.id,
                effect: bank.format().read(&Self::effect(step), false)?,
                binders: binders.iter().map(|binder| bank.new_place_in(binder, &stem)).collect(),
                resource_list: ResourceList {
                    content: like.flatten(),
                    is_replacing: false,
                    copy_of: some(step.list_of),
                },
                record,
                alias: String::new(),
            };
            new_entry(project, new)
        });
        self.world.presence(&[doc], true);
    }

    fn renumber(&mut self, step: &Step) {
        let source = self.world.main(step.id);
        self.gone.insert(step.id, source);
        self.world.edit(|project| {
            let effect = open_effect(project, source)?;
            let bank = project.parts.get::<FxBank>()?;
            let entry = bank.entry(source)?;
            let stem = bank.stem_for(step.to);
            let has_tables = !bank.table_binders().is_empty();
            let new = NewEntry {
                effect_id: step.to,
                effect: (*effect).clone(),
                binders: entry.binders().iter().map(|place| bank.new_place_in(&place.binder, &stem)).collect(),
                resource_list: ResourceList { is_replacing: false, copy_of: None, ..entry.resource_list().clone() },
                record: if has_tables { RecordState::needed(Some(step.id)) } else { RecordState::default() },
                alias: entry.alias().to_owned(),
            };
            let new = new_entry(project, new)?;
            // C# leaves the name with the old id. Here it is taken away to compare
            project.execute(HISTORY, Box::new(exchange(source, new)))?;
            project.execute(HISTORY, Box::new(Rename { doc: new, alias: String::new() })).map(drop)
        });
    }

    fn add_file(&self, step: &Step) {
        let path = self.world.folder.join(&step.name);
        fs::write(&path, from_base64(&step.bytes)).unwrap();
        let path = VfsPath::new(step.name.strip_prefix("project").unwrap()).unwrap();
        let name = path.file_name().split('.').next().unwrap().to_owned();
        let binder = FileData { path, name, extension: "ffxbnd".into(), archive: "project".into(), is_added: true };
        assert_eq!(index_binder(&self.world.cx(), &binder.into()).unwrap(), step.left_out);
    }

    fn save(&mut self, step: &Step, what: &str) {
        change(&mut self.lines, &step.waiting);
        assert_same(&dump(&self.world), &self.lines, &format!("{what}, before"));
        let ids = step.ids.clone();
        let report = save(&self.world.cx(), |project| match ids {
            None => Ok(unsaved_entries(project)),
            Some(ids) => {
                let bank = project.parts.get::<FxBank>()?;
                Ok(ids.iter().map(|id| bank.get(*id).unwrap().id()).collect())
            }
        });
        let report = report.unwrap();
        assert_eq!(report.failed.is_empty(), step.is_saved, "{what}: {report:?}");
        let after = listings(&self.world.files());
        let is_written = |(name, listing): &(&String, &Vec<String>)| self.written.get(*name) != Some(*listing);
        let written: BTreeMap<_, _> = after.iter().filter(is_written).map(|(n, l)| (n.clone(), l.clone())).collect();
        assert_eq!(written, step.written, "{what}");
        self.written = after;
        change(&mut self.lines, &step.index);
        assert_same(&dump(&self.world), &self.lines, &format!("{what}, after"));
    }

    fn step(&mut self, step: &Step, what: &str) {
        let bytes = || from_base64(&step.bytes);
        let binders = || step.binders.iter().map(String::as_str).collect::<Vec<_>>();
        match step.step.as_str() {
            "put" => {
                let doc = self.version(step);
                self.world.put(doc, &Self::effect(step));
            }
            "new" => self.new_effect(step),
            "delete" => {
                let main = self.world.main(step.id);
                self.gone.insert(step.id, main);
                // An effect that isn't loaded is written as it is, one that is as C# writes it
                self.world.edit(|project| {
                    let versions = project.parts.get::<FxBank>()?.entry(main)?.versions().to_vec();
                    versions.into_iter().try_for_each(|doc| open_effect(project, doc).map(drop))
                });
                self.world.presence(&[main], false);
            }
            "restore" => self.world.presence(&[self.gone[&step.id]], true),
            "renumber" => self.renumber(step),
            "move" => {
                let doc = self.version(step);
                self.world.edit(|project| open_effect(project, doc).map(drop));
                self.world.move_to(doc, &binders());
            }
            "list" => {
                let list = ResourceList { content: Some(bytes().into()), is_replacing: true, copy_of: None };
                self.world.execute(SetList { doc: self.version(step), list });
            }
            "reload" => {
                let doc = self.version(step);
                self.world.edit(|project| reload(project, doc));
            }
            "stage" => {
                let kind = ResourceKind::from_schema(&step.kind).unwrap();
                self.world.stage(self.version(step), step.resource, kind, step.r#type.as_deref(), bytes());
            }
            "stageFile" => {
                let kind = ResourceKind::from_schema(&step.kind).unwrap();
                let binders: Vec<_> = step.binders.iter().map(|path| self.world.binder(path)).collect();
                let sample = self.world.sample_of(kind, &binders[0]);
                self.world.edit(|project| {
                    let bank = project.parts.get_mut::<FxBank>()?;
                    bank.stage_file(kind, &step.name, &step.file, bytes(), &binders, sample.as_deref()).map(drop)
                });
            }
            "unstage" => self.world.edit(|project| {
                let bank = project.parts.get_mut::<FxBank>()?;
                let kind = ResourceKind::from_schema(&step.kind).unwrap();
                let resource = bank.pending_resource(kind, &step.name).unwrap().clone();
                assert!(bank.remove_pending(&resource) && !bank.remove_pending(&resource));
                Ok(())
            }),
            "addFile" => {
                self.add_file(step);
                self.written = listings(&self.world.files());
                change(&mut self.lines, &step.index);
                assert_same(&dump(&self.world), &self.lines, what);
            }
            "save" => self.save(step, what),
            other => panic!("{other}"),
        }
    }
}

/// What the bank has of the files themselves, which must be the same when they are read again.
pub fn stored(world: &World) -> Vec<(i32, String, String, String)> {
    let line = |bank: &FxBank, entry: &FxEntry| {
        let bytes = bank.saved_source(entry.id()).unwrap().unwrap().to_bytes().unwrap();
        (entry.effect_id(), entry.stem().to_owned(), hash(&bytes), places(entry.on_disk()))
    };
    let mut stored: Vec<_> = world.read(|bank| bank.all().map(|entry| line(bank, entry)).collect());
    stored.sort();
    stored
}

fn check(name: &str) {
    let case: Case = fixture(name);
    let world = World::new(case.game(), &case.files());
    let written = listings(&world.files());
    let mut run = Run { world, lines: case.found.iter().cloned().collect(), written, gone: HashMap::new() };
    assert_same(&dump(&run.world), &run.lines, &format!("{name}, at first"));
    assert!(run.world.unsaved().is_empty(), "{name}");
    assert_eq!(run.world.save(), SaveReport::default(), "{name}: there is nothing to save");
    for (index, step) in case.steps.iter().enumerate() {
        run.step(step, &format!("{name}, step {index} {}", step.step));
    }
    assert!(run.world.unsaved().is_empty(), "{name}: {:?}", run.world.unsaved());
    if case.steps.iter().any(|step| step.step == "addFile") {
        // The list of the binders was made before that one was there
        return;
    }
    let kept = stored(&run.world);
    load(&run.world.cx()).unwrap();
    index(&run.world.cx()).unwrap();
    assert_eq!(stored(&run.world), kept, "{name}: read again");
}

#[test]
fn every_case_is_tried() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/core");
    let names = fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
    let mut names: Vec<_> = names.map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned()).collect();
    names.retain(|name| !["binders_ffx", "binders_fxr3", "resources", "imports"].contains(&name.as_str()));
    names.sort();
    let mut cases = CASES.to_vec();
    cases.sort_unstable();
    assert_eq!(names, cases);
}
