//! `tests/fixtures/tae_edit` is made by `parity-app/Generators/ScriptTaeEdit.cs`: searches, mass edits, links and reverts in the
//! projects of `tae_data`, one after another, with what C# finds, plans and has after each.

mod common;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::thread;

use common::*;
use ed_tae::tae_data::{
    self, with_ids, Animation, PendingAnimationFile, TimeAct, TimeActAssets, TimeActBanks, TimeActEditor, TimeActEntry,
};
use ed_tae::tae_edit::actions::*;
use ed_tae::tae_edit::*;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::SelectMode;
use sb_contract::{assert_bindings, Action, Changes, Editor, Event, Project, ProjectType, Registry, Result};
use sb_core::reference_helpers::{self, Found, Link, Resolved, Resolver};
use sb_edit::testing::assert_undo;
use sb_edit::Edit;
use sb_scripts::tae::{self, ParamValue};
use serde_json::{json, Value};

const GAMES: [ProjectType; 6] = {
    use ProjectType::*;
    [DES, DS1, BB, SDT, ER, AC6]
};

const VIEW: u32 = 0;

fn texts(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|text| text.as_str().unwrap()).collect()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn number(value: &Value) -> usize {
    value.as_u64().unwrap() as usize
}

/// All of a few, or else how many there are, a hash of all, and some of them.
fn shorten(all: &[String]) -> Vec<String> {
    if all.len() <= 8 {
        return all.to_vec();
    }
    let first = format!("{} {}", all.len(), hash(all.join("\n").as_bytes()));
    std::iter::once(first).chain(all[..3].iter().cloned()).collect()
}

/// A project that goes through the steps of a fixture.
struct Replay {
    world: World,
    /// The files that the time acts would be saved as, by source and name.
    hashes: BTreeMap<String, String>,
}

type Hashes = BTreeMap<String, String>;

fn hashes(of: &Value) -> Hashes {
    serde_json::from_value(of.clone()).unwrap()
}

impl Replay {
    fn new(game: ProjectType, start: &Value) -> Self {
        let world = World::of(game, &fixture(&format!("tae_data/{}", name_of(game))));
        let mut replay = Self { world, hashes: Hashes::new() };
        replay.hashes = replay.now();
        assert_eq!(replay.hashes, hashes(start), "start");
        replay
    }

    /// A source that was closed has no changes, so it is as it was when it was last looked at.
    fn now(&self) -> Hashes {
        let text = self.world.text();
        let mut hashes = self.hashes.clone();
        self.world.read(|project, banks| {
            for source in banks.all_sources() {
                let def = project.parts.get::<TimeActAssets>().unwrap().def(&source.name);
                for entry in source.entries() {
                    let Some(mut time_act) = entry.time_act.clone() else { continue };
                    let events =
                        time_act.animations.iter_mut().flat_map(|animation| &mut Arc::make_mut(animation).events);
                    for event in events {
                        // A file pads the parameters. C# takes that off when an animation is shown, and Rust doesn't
                        if let Some(layout) = def.and_then(|def| def.fitting(&event.data, entry.big_endian())) {
                            event.data.parameter_bytes.resize(layout.byte_count(), 0);
                        }
                    }
                    let name = format!("{}/{}", source.display_name(&text), entry.file.name);
                    hashes.insert(name, hash(&time_act.to_bytes().unwrap()));
                }
            }
        });
        hashes
    }

    /// What differs from the last time.
    fn changes(&mut self) -> Hashes {
        let now = self.now();
        let before = std::mem::replace(&mut self.hashes, now);
        self.hashes.clone().into_iter().filter(|(name, hash)| before.get(name) != Some(hash)).collect()
    }

    fn select_source(&self, name: &str) {
        let source = self.world.source(name);
        self.world.edit(|project| TimeActViews::select_source(project, VIEW, source));
        read(&self.world.cx(), VIEW).unwrap();
    }

    fn select(&self, scope: &Value) {
        self.select_source(text(&scope["Source"]));
        let source = self.world.source(text(&scope["Source"]));
        let animation = self.world.read(|_, banks| {
            let entry = &banks.source(source).unwrap().entries()[number(&scope["Entry"])];
            entry.time_act.as_ref().unwrap().animations[number(&scope["Animation"])].clone()
        });
        let events = scope["Events"].as_array().unwrap().iter().map(|at| animation.events[number(at)].uid);
        let events: Vec<_> = events.collect();
        self.world.edit(|project| {
            TimeActViews::select_animation(project, VIEW, Some(animation.uid))?;
            TimeActViews::select_events(project, VIEW, &events, SelectMode::Replace)
        });
    }

    fn labels(&self, finder: Finder) -> Vec<String> {
        self.world.read(|project, _| {
            let find = TimeActFinds::get(project, VIEW, finder).unwrap();
            assert!(!find.is_running && !find.is_truncated);
            shorten(&find.matches.iter().map(|found| found.label.clone()).collect::<Vec<_>>())
        })
    }

    /// Makes an action and executes it, if there is something to do.
    fn act<A: Action + 'static>(&self, make: impl FnOnce(&Project) -> Result<Option<A>>) {
        self.world.edit(|project| match make(project)? {
            Some(action) => project.execute(history(VIEW), Box::new(action)).map(drop),
            None => Ok(()),
        });
    }

    fn undo(&self) -> bool {
        self.world.edit(|project| project.undo(history(VIEW))).is_some()
    }

    /// Of `c0000`, by its place.
    fn entry(&self, at: usize) -> TimeActEntry {
        let source = self.world.source("c0000");
        self.world.read(|_, banks| banks.source(source).unwrap().entries()[at].clone())
    }

    fn step(&mut self, step: &Value, at: &str) {
        let cx = self.world.cx();
        match text(&step["Do"]) {
            "search" => {
                self.select(&step["Scope"]);
                let scope: FindScope = serde_json::from_value(step["Scope"]["Kind"].clone()).unwrap();
                let query: SearchQuery = serde_json::from_value(step["Query"].clone()).unwrap();
                search(&cx, VIEW, scope, &query).unwrap();
                let finder = if scope == FindScope::AllSources { Finder::Global } else { Finder::Local };
                assert_eq!(self.labels(finder), texts(&step["Labels"]), "{at}");
            }
            "massEdit" => self.mass_edit(step, at),
            "filter" => self.filter(step, at),
            "link" => {
                let link: Vec<_> = text(&step["Link"]).split('/').collect();
                self.select_source(&link[1].to_ascii_lowercase());
                let followed =
                    self.world.host.edit_project(self.world.id, |project| TimeActEditor.navigate(project, &link));
                let errors: Vec<_> = followed.err().into_iter().map(|error| error.to_string()).collect();
                let changes = self.changes();
                match &errors[..] {
                    // C# doesn't say so when a part of the link makes no sense
                    [error] if error.ends_with("doesn't belong in this link") => {
                        assert_eq!((&step["Errors"], &step["Changes"]), (&json!([]), &json!({})), "{at}");
                    }
                    _ => assert_eq!(errors, texts(&step["Errors"]), "{at}"),
                }
                assert_eq!(changes, hashes(&step["Changes"]), "{at}");
            }
            what => {
                self.revert(what, number(&step["Entry"]), number(&step["Animation"]));
                assert_eq!(self.changes(), hashes(&step["Changes"]), "{at}");
            }
        }
    }

    fn mass_edit(&mut self, step: &Value, at: &str) {
        let cx = self.world.cx();
        self.select(&step["Scope"]);
        let scope: FindScope = serde_json::from_value(step["Scope"]["Kind"].clone()).unwrap();
        let filter: mass_edit::MassEditFilter = serde_json::from_value(step["Filter"].clone()).unwrap();
        mass_edit::find(&cx, VIEW, scope, &filter).unwrap();
        assert_eq!(self.labels(Finder::MassEdit), texts(&step["Labels"]), "{at}");

        let applied = if step["Edit"].is_null() {
            Some(mass_edit::delete(&cx, VIEW).unwrap())
        } else {
            let edit: mass_edit::MassEdit = serde_json::from_value(step["Edit"].clone()).unwrap();
            mass_edit::plan(&cx, VIEW, &edit).unwrap();
            let plan = self.world.read(|project, _| {
                let find = TimeActFinds::get(project, VIEW, Finder::MassEdit).unwrap();
                find.plan().expect("a plan").clone()
            });
            let rows: Vec<_> = plan.rows.iter().map(|row| format!("{}|{}", row.found, row.text)).collect();
            assert_eq!(shorten(&rows), texts(&step["Rows"]), "{at} rows");
            let skips: Vec<_> = plan.skips.iter().map(|skip| format!("{}|{}", skip.found, skip.reason)).collect();
            assert_eq!(shorten(&skips), texts(&step["Skips"]), "{at} skips");
            assert_eq!(plan.unchanged, number(&step["Unchanged"]), "{at} unchanged");
            assert_eq!(plan.animations, number(&step["Animations"]), "{at} animations");
            (plan.count() > 0).then(|| mass_edit::apply(&cx, VIEW).unwrap())
        };
        let done = applied.map_or((0, 0), |applied| (applied.count, applied.stale));
        assert_eq!(done, (number(&step["Applied"]), number(&step["Stale"])), "{at} applied");
        assert_eq!(self.changes(), hashes(&step["Changes"]), "{at}");
        if step["IsUndone"].as_bool().unwrap() {
            assert!(self.undo(), "{at}");
            self.changes();
        }
    }

    fn filter(&self, step: &Value, at: &str) {
        let source = self.world.source("c0000");
        self.select_source("c0000");
        self.world.read(|project, banks| {
            let def = project.parts.get::<TimeActAssets>().unwrap().def("c0000").map(|def| &**def);
            for line in texts(&step["Texts"]) {
                let filter = EventFilter::new(line.split('|').next().unwrap());
                let mut fits = Vec::new();
                for entry in banks.source(source).unwrap().entries() {
                    for event in entry.time_act.iter().flat_map(|time_act| &time_act.animations).flat_map(|a| &a.events)
                    {
                        let label = event_label(def, event.data.event_type);
                        fits.push(u8::from(filter.matches(def, &event.data, entry.big_endian(), &label)));
                    }
                }
                let count = fits.iter().filter(|fits| **fits == 1).count();
                let expected = line.split_once('|').unwrap().1;
                assert_eq!(format!("{}|{count}", hash(&fits)), expected, "{at} {line}");
            }
        });
    }

    fn revert(&self, what: &str, entry: usize, animation: usize) {
        self.select_source("c0000");
        let entry = self.entry(entry);
        let animation = entry.time_act.as_ref().unwrap().animations[animation].clone();
        match what {
            "revertEvents" => {
                let events: Vec<_> = animation.events.iter().map(|event| event.uid).collect();
                self.act(|project| revert_events(project, VIEW, &events));
            }
            "revertAnimation" => self.act(|project| RevertAnimation::new(project, VIEW, animation.uid)),
            "restore" => self.act(|project| restore_removed(project, VIEW, entry.uid)),
            "disorder" => self.world.edit(|project| {
                project.parts.get_mut::<TimeActBanks>()?.edit_time_act(entry.uid, |edit| {
                    edit.time_act.animations.swap(0, 1);
                    Arc::make_mut(&mut edit.time_act.animations[0])
                        .events
                        .iter_mut()
                        .for_each(|event| event.group = None);
                    Ok(())
                })
            }),
            "group" => self.act(|project| GroupEvents::new(project, VIEW, animation.uid)),
            "sort" => self.act(|project| ReorderAnimations::sorted(project, VIEW, entry.uid)),
            "revertTimeAct" => self.act(|project| RevertTimeAct::new(project, VIEW, entry.uid)),
            "undoAll" => while self.undo() {},
            _ => panic!("{what}"),
        }
    }

    /// What can be done with each field of the event types.
    fn fields(&self) -> Vec<String> {
        self.select_source("c0000");
        self.world.read(|project, _| {
            let types = mass_edit::event_types(project, VIEW).unwrap().into_iter();
            let describe = |field: mass_edit::FormField| {
                let operators = field.operators.iter().map(|operator| format!("{operator:?}"));
                format!("{} {} {:?} {}", field.name, field.value_type.unwrap(), field.kind, join(operators, ","))
            };
            let line = |(event_type, _)| {
                let fields = mass_edit::new_event_fields(project, VIEW, event_type).unwrap().into_iter();
                format!("{event_type}|{}", hash(join(fields.map(describe), "\n").as_bytes()))
            };
            types.map(line).collect()
        })
    }
}

#[test]
fn steps_are_as_in_csharp() {
    thread::scope(|scope| {
        for game in GAMES {
            scope.spawn(move || {
                let name = name_of(game);
                let case = fixture(&format!("tae_edit/{name}"));
                let mut replay = Replay::new(game, &case["Start"]);
                for (at, step) in case["Steps"].as_array().unwrap().iter().enumerate() {
                    replay.step(step, &format!("{name} step {at} {step}"));
                }
                assert_eq!(replay.fields(), texts(&case["Fields"]), "{name}");
            });
        }
    });
}

#[test]
fn bindings_are_current() {
    assert_bindings("ed-tae/tae_edit", ed_tae::tae_edit::register);
}

/// Elden Ring, with all sources open and `c3000` in the view.
fn elden_ring() -> World {
    let world = World::of(ProjectType::ER, &fixture("tae_data/er"));
    world.show("c3000");
    world
}

/// What a save writes of the open sources, with all ids in order.
fn snapshot(project: &Project) -> Vec<String> {
    let banks = project.parts.get::<TimeActBanks>().unwrap();
    let mut lines = Vec::new();
    for source in banks.all_sources().filter(|source| source.open().is_some()) {
        let pending = |file: &Arc<PendingAnimationFile>| format!("{} {} {:?}", source.name, file.id, file.bytes);
        lines.extend(source.pending().values().map(pending));
        for entry in source.entries() {
            let (file, time_act) = (&entry.file, entry.time_act.as_ref().unwrap());
            let hash = hash(&time_act.to_bytes().unwrap());
            lines.push(format!("{} {} {} {} {hash}", source.name, entry.uid, file.name, file.file_id));
            let animation = |animation: &Arc<Animation>| {
                let (events, groups) = (&animation.events, &animation.groups);
                let groups = join(groups.iter().map(|group| group.uid), " ");
                format!("  {}: {} | {groups}", animation.uid, join(events.iter().map(|event| event.uid), " "))
            };
            lines.extend(time_act.animations.iter().map(animation));
        }
    }
    lines
}

/// What the view has selected.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Selected {
    source: Option<u32>,
    entry: Option<u32>,
    animation: Option<u32>,
    events: Vec<u32>,
}

impl World {
    fn show(&self, source: &str) -> u32 {
        let source = self.source(source);
        self.edit(|project| TimeActViews::select_source(project, VIEW, source));
        read(&self.cx(), VIEW).unwrap();
        source
    }

    fn select(&self, animation: u32, events: &[u32]) {
        self.edit(|project| {
            TimeActViews::select_animation(project, VIEW, Some(animation))?;
            TimeActViews::select_events(project, VIEW, events, SelectMode::Replace)
        });
    }

    fn selected(&self, view: u32) -> Selected {
        self.read(|project, _| {
            let view = project.parts.get::<TimeActViews>().unwrap().get(view).unwrap();
            let (source, entry, animation) = (view.source(), view.entry(), view.animation());
            Selected { source, entry, animation, events: view.events().to_vec() }
        })
    }

    fn entries(&self, source: &str) -> Vec<TimeActEntry> {
        let source = self.source(source);
        self.read(|_, banks| banks.source(source).unwrap().entries().to_vec())
    }

    fn names(&self, source: &str) -> Vec<String> {
        self.entries(source).into_iter().map(|entry| entry.file.name).collect()
    }

    /// By its full ID.
    fn animation(&self, source: &str, id: i64) -> Arc<Animation> {
        let source = self.source(source);
        self.read(|_, banks| banks.source(source).unwrap().find_animation(id).unwrap().1.clone())
    }

    /// The full IDs of a time act's animations.
    fn ids(&self, source: &str, entry: usize) -> Vec<i64> {
        let entry = self.entries(source).remove(entry);
        entry.time_act.unwrap().animations.iter().map(|animation| animation.data.id).collect()
    }

    fn act<A: Action + 'static>(&self, make: impl FnOnce(&Project) -> Result<Option<A>>) -> Changes {
        self.edit(|project| {
            let action = make(project)?.expect("something to do");
            project.execute(history(VIEW), Box::new(action))
        })
    }

    fn undo(&self) -> Option<Changes> {
        self.edit(|project| project.undo(history(VIEW)))
    }

    /// Does it, undoes it and does it again, twice, and gives what the view has selected after the last three.
    fn check<A: Action + 'static>(&self, make: impl FnOnce(&Project) -> Result<Option<A>>) -> [Selected; 3] {
        self.edit(|project| {
            let docs: Vec<_> = project.documents().of("tae").map(|(doc, _)| doc).collect();
            docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
            let action = make(project)?.expect("something to do");
            assert_undo(project, history(VIEW), Box::new(action), snapshot);
            Ok(())
        });
        let done = self.selected(VIEW);
        self.undo().unwrap();
        let undone = self.selected(VIEW);
        self.edit(|project| project.redo(history(VIEW))).unwrap();
        [done, undone, self.selected(VIEW)]
    }

    /// What an action says when it can't be made.
    fn refused<A: Action + 'static>(&self, make: impl FnOnce(&Project) -> Result<Option<A>>) -> String {
        self.read(|project, _| make(project).map(|action| action.is_some()).unwrap_err().to_string())
    }

    fn is_open(&self, source: &str) -> bool {
        let source = self.source(source);
        self.read(|_, banks| banks.source(source).unwrap().open().is_some())
    }
}

fn copy_of(event: &tae_data::Event) -> tae::Event {
    tae::Event { group: None, read_index: None, ..event.data.clone() }
}

#[test]
fn edits_of_time_acts_can_be_undone() {
    let world = elden_ring();
    let start = world.read(|project, _| snapshot(project));
    let source = world.source("c3000");
    let entries = world.entries("c3000");
    let [first, second] = [entries[0].uid, entries[1].uid];

    let values = ["7", "00 01 02 03 04 05 06 AF", "-25", "other.hkt", ""];
    for (field, text) in TimeActField::ALL.into_iter().zip(values) {
        world.check(|project| EditTimeAct::new(project, VIEW, first, field, text));
        let data = &world.entries("c3000")[0].time_act.clone().unwrap().data;
        assert_eq!(field.get(data).text(), text);
        assert!(world.read(|project, _| EditTimeAct::new(project, VIEW, first, field, text).unwrap().is_none()));
    }
    for (field, text) in [(TimeActField::Id, "x"), (TimeActField::Flags, "00 01"), (TimeActField::EventBank, "")] {
        world.refused(|project| EditTimeAct::new(project, VIEW, first, field, text));
    }

    // Its place is that of its category
    let [done, undone, _] = world.check(|project| RenameTimeAct::new(project, VIEW, second, "a005", 5).map(Some));
    assert_eq!(world.names("c3000"), ["a000", "a002", "a005"]);
    assert_eq!((done.entry, undone.entry), (Some(second), Some(second)));

    let first_animation = |entry: &TimeActEntry| entry.time_act.as_ref().unwrap().animations[0].uid;
    world.edit(|project| TimeActViews::select_time_act(project, VIEW, Some(first)));
    let [done, undone, _] = world.check(|project| DeleteTimeAct::new(project, VIEW, first).map(Some));
    assert_eq!(world.names("c3000"), ["a002", "a005"]);
    assert_eq!((done.entry, done.animation), (None, None));
    assert_eq!((undone.entry, undone.animation), (Some(first), Some(first_animation(&entries[0]))));

    let copy = |project: &Project, of: &TimeActEntry, name: &str, category: i32| {
        let time_act = of.time_act.as_ref().unwrap();
        let file = of.file.sibling(name, category, of.bytes().unwrap());
        let count = TimeAct::id_count(&time_act.to_file()) + 1;
        with_ids(project, count, |ids| {
            let mut time_act = time_act.clone();
            for animation in &mut time_act.animations {
                *animation = Animation::new(animation.to_file(), ids).into();
            }
            TimeActEntry::added(ids.take(), file, Some(time_act))
        })
    };
    let [done, undone, _] = world.check(|project| {
        let new = copy(project, &entries[2], "a003", 3)?;
        AddTimeAct::new(project, VIEW, source, new).map(Some)
    });
    assert_eq!(world.names("c3000"), ["a002", "a003", "a005"]);
    assert_eq!((done.source, undone.source, undone.entry), (Some(source), Some(source), None));

    let old = world.entries("c3000")[1].uid;
    let [done, undone, redone] = world.check(|project| {
        let new = copy(project, &entries[2], "a003", 3)?;
        ReplaceTimeAct::new(project, VIEW, old, new).map(Some)
    });
    let new = &world.entries("c3000")[1];
    assert_ne!(new.uid, old);
    assert_eq!((done.entry, done.animation), (Some(new.uid), Some(first_animation(new))));
    assert_eq!((undone.entry, redone.entry), (Some(old), Some(new.uid)));

    for bytes in [&b"first"[..], b"second"] {
        let file = PendingAnimationFile { id: 2_003_000, bytes: bytes.to_vec(), binders: Vec::new() };
        world.check(|project| ImportAnimationFile::new(project, VIEW, source, file.into()).map(Some));
    }

    while world.undo().is_some() {}
    assert_eq!(world.read(|project, _| snapshot(project)), start);
}

#[test]
fn edits_of_animations_can_be_undone() {
    use AnimationField::*;
    let world = elden_ring();
    let start = world.read(|project, _| snapshot(project));
    let (first, second) = (world.animation("c3000", 3000).uid, world.animation("c3000", 3001).uid);
    let set =
        |animation, field, text| move |project: &Project| EditAnimations::new(project, VIEW, animation, field, text);

    let [done, ..] = world.check(set(first, Id, "3002"));
    assert_eq!(world.ids("c3000", 0), [3001, 3002, 3005], "it moves to where its ID belongs");
    assert_eq!(done.animation, Some(first));
    assert!(world.refused(set(first, Id, "3005")).contains("3005"), "the ID is taken");
    world.refused(set(first, ImportFrom, "1"));
    world.refused(set(first, LoopByDefault, "1"));
    let loops = world.animation("c3000", 3002);
    let loops = LoopByDefault.get(&loops.data).unwrap().text() == "True";
    let changes = [
        (first, FileName, "a000_003002.hkt"),
        (first, LoopByDefault, if loops { "False" } else { "True" }),
        (first, ImportHkxSource, "-4"),
        (first, MiniHeaderType, "ImportOtherAnim"),
        (first, ImportFrom, "3001"),
        (first, ImportUnknown, "9"),
        (first, MiniHeaderType, "Standard"),
        (first, ImportsHkx, "True"),
        (first, AllowDelayLoad, "True"),
    ];
    for (animation, field, text) in changes {
        world.check(set(animation, field, text));
        assert_eq!(field.get(&world.animation("c3000", 3002).data).unwrap().text(), text, "{field:?}");
        assert!(world.read(|project, _| set(animation, field, text)(project).unwrap().is_none()), "{field:?}");
    }

    let entries = world.entries("c3000");
    let copied = world.animation("c3000", 3001);
    let copy = |id: i64| copied.copy_as(id, "copy.hkt");
    let [done, undone, _] = world
        .check(|project| AddAnimations::new(project, VIEW, entries[0].uid, copy(9), AnimationPlace::At(2)).map(Some));
    assert_eq!(world.ids("c3000", 0), [3001, 3002, 9, 3005]);
    assert_eq!(done.animation, Some(world.animation("c3000", 9).uid));
    assert_eq!(undone.animation, Some(world.animation("c3000", 3005).uid), "the one that took its place");
    world.check(|project| ReorderAnimations::sorted(project, VIEW, entries[0].uid));
    assert_eq!(world.ids("c3000", 0), [9, 3001, 3002, 3005]);
    assert!(world.read(|project, _| ReorderAnimations::sorted(project, VIEW, entries[0].uid).unwrap().is_none()));
    world
        .check(|project| AddAnimations::new(project, VIEW, entries[0].uid, copy(3003), AnimationPlace::ById).map(Some));
    world.select(second, &[]);
    let before = world.selected(VIEW);
    let [done, undone, _] = world.check(|project| {
        let new = vec![(entries[0].uid, vec![copy(1), copy(3004)]), (entries[1].uid, vec![copy(1_002_000)])];
        AddAnimations::mass(project, VIEW, new).map(Some)
    });
    assert_eq!(world.ids("c3000", 0), [1, 9, 3001, 3002, 3003, 3004, 3005]);
    assert_eq!((&done, &undone), (&before, &before), "a mass edit leaves the selection");

    // The next one is selected, and an undo selects it again with its events
    let animation = world.animation("c3000", 3001);
    let events = [animation.events[2].uid, animation.events[0].uid];
    world.select(second, &events);
    let [done, undone, _] = world.check(|project| DeleteAnimations::new(project, VIEW, second).map(Some));
    assert_eq!((done.animation, done.events), (Some(first), Vec::new()));
    assert_eq!((undone.animation, undone.events), (Some(second), events.to_vec()));
    let last = world.animation("c3000", 3005).uid;
    world.select(last, &[]);
    let others = [last, world.animation("c3000", 1).uid, first, world.animation("c3000", 1_002_000).uid];
    let [done, undone, _] = world.check(|project| DeleteAnimations::mass(project, VIEW, &others));
    assert_eq!(world.ids("c3000", 0), [9, 3003, 3004]);
    assert_eq!(done.animation, Some(world.animation("c3000", 3004).uid), "there is none behind it");
    assert_eq!(undone.animation, Some(last));

    while world.undo().is_some() {}
    assert_eq!(world.read(|project, _| snapshot(project)), start);
}

#[test]
fn edits_of_events_can_be_undone() {
    let world = elden_ring();
    let start = world.read(|project, _| snapshot(project));
    let now = || world.animation("c3000", 3000);
    let (animation, other) = (now(), world.animation("c3000", 3001));
    let [first, second, third] = [0, 1, 2].map(|at| animation.events[at].uid);

    let times = [(second, 0.25, 100.0), (third, 0.5, 1.5)];
    let [done, undone, _] = world.check(|project| EditEvents::times(project, VIEW, &times));
    let time = |event: u32| now().event(event).map(|event| (event.data.start_time, event.data.end_time)).unwrap();
    assert_eq!((time(second), time(third)), ((0.25, 100.0), (0.5, 1.5)));
    assert_eq!((&done.events, &undone.events), (&vec![second, third], &vec![second, third]));
    assert!(world.read(|project, _| EditEvents::times(project, VIEW, &times).unwrap().is_none()));
    world.check(|project| EditEvents::unk04(project, VIEW, &[first, second, other.events[0].uid], 77));
    assert_eq!(world.animation("c3000", 3001).events[0].data.unk04, 77);

    // One with a whole number in its layout
    let events = now().events.clone();
    let (event, layout, key) = world.read(|project, _| {
        let def = project.parts.get::<TimeActAssets>().unwrap().def("c3000").unwrap();
        let number = |event: &tae_data::Event| {
            let (layout, values) = def.parameters(&event.data, false)?;
            let (key, _) = values.iter().find(|(_, value)| matches!(value, ParamValue::S32(_)))?;
            Some((event.uid, layout.clone(), key.clone()))
        };
        events.iter().find_map(number).unwrap()
    });
    let key = &key[..];
    let bytes = || now().event(event).unwrap().data.parameter_bytes.clone();
    let (old, value) = (bytes(), ParamValue::S32(0x0102_0304));
    world.check(|project| EditEvents::parameter(project, VIEW, &[event], key, &value));
    assert_eq!(layout.read_parameters(&bytes(), false).unwrap()[key], value);
    assert_eq!(bytes().iter().zip(&old).filter(|(new, old)| new != old).count(), 4);

    // Without a layout that fits, there are only bytes
    let mut raw = bytes();
    raw.resize(layout.byte_count() + 8, 0xFF);
    world.check(|project| EditEvents::bytes(project, VIEW, &[(event, raw.clone())]));
    assert!(world.read(|project, _| {
        EditEvents::parameter(project, VIEW, &[event], key, &ParamValue::S32(1)).unwrap().is_none()
    }));
    world.check(|project| EditEvents::force_layout(project, VIEW, event));
    assert_eq!(bytes(), raw[..layout.byte_count()]);

    let new = |animation: &Animation, start: f32| {
        let event = tae::Event { start_time: start, ..copy_of(&animation.events[0]) };
        NewEvent { animation: animation.uid, event }
    };
    let count = animation.events.len();
    world.select(animation.uid, &[first]);
    let [done, undone, _] =
        world.check(|project| AddEvents::new(project, VIEW, vec![new(&animation, 8.0), new(&animation, 9.0)]));
    let added: Vec<_> = now().events[count..].iter().map(|event| event.uid).collect();
    assert_eq!((added.len(), &done.events), (2, &added));
    assert_eq!(undone.events, [] as [u32; 0]);
    assert!(now().events[count..].iter().all(|event| now().group_index(event) >= Some(count)), "in new groups");
    world.select(animation.uid, &[first]);
    let [done, undone, _] = world.check(|project| {
        AddEvents::mass(project, VIEW, vec![new(&animation, 8.5), new(&other, 0.0), new(&other, 1.0)])
    });
    assert_eq!((done.events, undone.events), (vec![first], vec![first]), "a mass edit leaves the selection");

    world.select(animation.uid, &[third, first]);
    let [done, undone, _] = world.check(|project| DeleteEvents::new(project, VIEW, &[third, first]));
    assert_eq!((done.animation, done.events), (Some(animation.uid), Vec::new()));
    assert_eq!(undone.events, [third, first], "in the order they were selected");
    world.select(animation.uid, &[second]);
    let [done, undone, _] = world.check(|project| {
        DeleteEvents::mass(project, VIEW, &[added[0], second, other.events[1].uid, other.events[0].uid])
    });
    assert_eq!((done.events, undone.events), (Vec::new(), vec![second]));

    world.edit(|project| {
        project.parts.get_mut::<TimeActBanks>()?.edit_animation(other.uid, |edit| {
            edit.animation.events.iter_mut().for_each(|event| event.group = None);
            Ok(())
        })
    });
    let ungrouped = world.read(|project, _| snapshot(project));
    world.check(|project| GroupEvents::new(project, VIEW, other.uid));
    let grouped = world.animation("c3000", 3001);
    assert!(grouped.events.iter().all(|event| !grouped.is_ungrouped(event)));
    assert!(world.read(|project, _| GroupEvents::new(project, VIEW, other.uid).unwrap().is_none()));
    world.undo();
    assert_eq!(world.read(|project, _| snapshot(project)), ungrouped);
    // As it was before the groups were taken away
    world.edit(|project| {
        project.parts.get_mut::<TimeActBanks>()?.edit_animation(other.uid, |edit| {
            let groups = other.events.iter().map(|event| (event.uid, event.group)).collect::<BTreeMap<_, _>>();
            for event in &mut edit.animation.events {
                event.group = groups.get(&event.uid).copied().flatten().or(edit.animation.groups.last().map(|g| g.uid));
            }
            Ok(())
        })
    });

    while world.undo().is_some() {}
    assert_eq!(world.read(|project, _| snapshot(project)), start);
}

#[test]
fn what_the_game_has_can_be_put_back() {
    let world = elden_ring();
    world.show("c0000");
    let entry = world.entries("c0000")[0].uid;
    let [changed, modified] = [3001, 3002].map(|id| world.animation("c0000", id));
    let same = world.animation("c0000", 3000).uid;
    assert!(world.read(|project, _| RevertAnimation::new(project, VIEW, same).unwrap().is_none()));
    let events: Vec<_> = changed.events.iter().map(|event| event.uid).collect();
    world.check(|project| revert_events(project, VIEW, &events));
    assert!(world.read(|project, _| revert_events(project, VIEW, &events).unwrap().is_none()));

    // The one that is shown stays, with new events
    world.select(modified.uid, &[modified.events[0].uid]);
    let [done, undone, _] = world.check(|project| RevertAnimation::new(project, VIEW, modified.uid));
    assert_eq!((done.animation, done.events), (Some(modified.uid), Vec::new()));
    assert_eq!(undone.animation, Some(modified.uid));

    let gone = world.animation("c0000", 20).uid;
    world.act(|project| DeleteAnimations::new(project, VIEW, gone).map(Some));
    let before = world.ids("c0000", 0);
    let [done, ..] = world.check(|project| restore_removed(project, VIEW, entry));
    let mut restored = world.ids("c0000", 0);
    restored.retain(|id| !before.contains(id));
    assert!(restored.contains(&20) && restored.is_sorted(), "{restored:?}");
    assert_eq!(done.animation, Some(world.animation("c0000", *restored.last().unwrap()).uid));
    assert!(world.read(|project, _| restore_removed(project, VIEW, entry).unwrap().is_none()));

    world.select(modified.uid, &[]);
    let [done, undone, _] = world.check(|project| RevertTimeAct::new(project, VIEW, entry));
    assert_eq!(done.animation, Some(world.animation("c0000", 3002).uid), "the one with the same ID is shown");
    assert_ne!(done.animation, Some(modified.uid));
    assert_eq!(undone.animation, Some(modified.uid));
    assert!(world.read(|project, _| RevertTimeAct::new(project, VIEW, entry).unwrap().is_none()));
}

/// Elden Ring with its sources found, but not read.
fn unread() -> World {
    let world = World::new(ProjectType::ER, &files_of(&fixture("tae_data/er")));
    world.load();
    world
}

#[test]
fn a_source_is_open_in_one_view() {
    let world = unread();
    let events = Events::of(&world.host);
    let changes = |events: &Events| {
        let view = |event| match event {
            Event::ViewChanged(ViewChanged { view, change, .. }) => Some((view, change)),
            _ => None,
        };
        events.take().into_iter().filter_map(view).collect::<Vec<_>>()
    };
    let player = world.show("c0000");
    assert_eq!(changes(&events), [(0, ViewChange::Active), (0, ViewChange::Selection), (0, ViewChange::Selection)]);
    let animation = world.animation("c0000", 3000);
    world.select(animation.uid, &[]);
    world.edit(|project| TimeActViews::set_event_filter(project, VIEW, "sound"));
    changes(&events);

    let second = world.edit(TimeActViews::open);
    assert_eq!((second, changes(&events)), (1, vec![(1, ViewChange::Opened)]));
    let enemy = world.source("c3000");
    assert_eq!(world.edit(|project| TimeActViews::select_source(project, second, enemy)), second);
    read(&world.cx(), second).unwrap();
    changes(&events);
    assert_eq!(world.edit(|project| TimeActViews::select_source(project, second, player)), VIEW, "it is open there");
    assert_eq!(changes(&events), [(0, ViewChange::Active)]);
    assert_eq!(world.selected(second).source, Some(enemy));

    // The view doesn't have these
    for (view, animation) in [(second, animation.uid), (7, animation.uid)] {
        let select =
            |project: &mut Project| Ok(TimeActViews::select_animation(project, view, Some(animation)).is_err());
        assert!(world.edit(select), "{view}");
    }
    let event = world.animation("c0000", 3001).events[0].uid;
    assert!(world.edit(|project| Ok(TimeActViews::select_events(project, VIEW, &[event], SelectMode::Add).is_err())));
    let [first, last] = [0, 1].map(|at| animation.events[at].uid);
    for (events, mode, selected) in [
        (vec![first], SelectMode::Toggle, vec![first]),
        (vec![last, first], SelectMode::Toggle, vec![last]),
        (vec![first, last], SelectMode::Add, vec![last, first]),
        (vec![first], SelectMode::Replace, vec![first]),
    ] {
        world.edit(|project| TimeActViews::select_events(project, VIEW, &events, mode));
        assert_eq!(world.selected(VIEW).events, selected, "{mode:?}");
    }

    // One that wasn't changed is closed when no view shows it
    world.show("c3001");
    assert!(!world.is_open("c0000"));
    let filter = world
        .read(|project, _| project.parts.get::<TimeActViews>().unwrap().get(VIEW).unwrap().event_filter().to_owned());
    assert_eq!(filter, "sound", "the filter stays");
    let entry = world.entries("c3000")[0].uid;
    let set = |project: &mut Project| {
        let action = EditTimeAct::new(project, second, entry, TimeActField::Id, "5")?.unwrap();
        project.execute(history(second), Box::new(action))
    };
    world.edit(set);
    changes(&events);
    world.edit(|project| TimeActViews::close(project, second));
    assert!(changes(&events).contains(&(second, ViewChange::Closed)));
    assert!(world.is_open("c3000"), "its change isn't saved");
    assert!(world.edit(|project| project.undo(history(second))).is_none(), "its history is gone");
    assert_eq!(world.read(|project, _| project.parts.get::<TimeActViews>().unwrap().active()), VIEW);
    assert!(world.edit(|project| Ok(TimeActViews::close(project, VIEW).is_err())), "the last one stays");
    assert_eq!(world.edit(TimeActViews::open), second, "a closed view leaves its number");
}

#[test]
fn an_undo_shows_the_source_again() {
    let world = elden_ring();
    let animation = world.animation("c3000", 3001);
    let event = animation.events[1].uid;
    world.select(animation.uid, &[event]);
    world.act(|project| EditEvents::times(project, VIEW, &[(event, 1.0, 2.0)]));
    let shown = world.selected(VIEW);
    world.show("c3001");
    world.undo().unwrap();
    assert_eq!(world.selected(VIEW), shown);
}

#[test]
fn a_link_waits_for_its_source() {
    let world = unread();
    let follow = |link: &str| {
        let link: Vec<_> = link.split('/').collect();
        world.host.edit_project(world.id, |project| TimeActEditor.navigate(project, &link))
    };
    let state = || world.call("tae/view/state", json!({ "view": VIEW })).unwrap();
    assert_eq!(state()["isWaiting"], false, "nothing is selected");
    follow("select/C3000/1003001").unwrap();
    assert_eq!((state()["sourceName"].clone(), state()["isWaiting"].clone()), (json!("c3000"), json!(true)));
    assert!(!world.is_open("c3000"));
    read(&world.cx(), VIEW).unwrap();
    assert_eq!(state()["isWaiting"], false);
    assert_eq!(world.selected(VIEW).animation, Some(world.animation("c3000", 1_003_001).uid));
    follow("select/c3000/3005").unwrap();
    assert_eq!(world.selected(VIEW).animation, Some(world.animation("c3000", 3005).uid));

    // The view of the source follows it, also when another one is active
    let second = world.edit(TimeActViews::open);
    follow("select/c3000/3000").unwrap();
    assert_eq!(world.selected(VIEW).animation, Some(world.animation("c3000", 3000).uid));
    assert_eq!(world.selected(second).source, None);

    // A link that failed is over
    world.edit(|project| TimeActViews::activate(project, second));
    follow("select/c3001/12345").unwrap();
    assert!(read(&world.cx(), second).unwrap_err().to_string().contains("a000_012345"));
    read(&world.cx(), second).unwrap();
    for link in
        ["select/c9999/3000", "select/c3000/x", "select/c3000", "open/c3000/3000", "retime/c3000/3000/0/0/1/1", ""]
    {
        assert!(follow(link).is_err(), "{link}");
    }
}

/// Searches everywhere for the events of the sound types.
fn find_sounds(world: &World) -> usize {
    let filter = json!({ "target": "Events", "event": "sound" });
    let filter = serde_json::from_value(filter).unwrap();
    mass_edit::find(&world.cx(), VIEW, FindScope::AllSources, &filter).unwrap();
    world.read(|project, _| TimeActFinds::get(project, VIEW, Finder::MassEdit).unwrap().matches.len())
}

fn plan(world: &World, edit: Value) {
    mass_edit::plan(&world.cx(), VIEW, &serde_json::from_value(edit).unwrap()).unwrap();
}

/// Each time act as it would be saved, by its name.
fn contents(world: &World) -> BTreeMap<String, String> {
    let entries = ["c0000", "c3000", "c3001"].map(|source| {
        let entries = world.entries(source).into_iter();
        let line = |entry: TimeActEntry| {
            (format!("{source} {}", entry.file.name), hash(&entry.time_act.unwrap().to_bytes().unwrap()))
        };
        entries.map(line).collect::<Vec<_>>()
    });
    entries.into_iter().flatten().collect()
}

#[test]
fn a_mass_edit_opens_what_it_changes() {
    let edit = json!({ "kind": "edit", "steps": [{ "field": "StartTime", "operator": "Set", "value": "0.125" }] });
    let world = unread();
    let count = find_sounds(&world);
    assert!(count > 3);
    assert!(!world.is_open("c0000") && !world.is_open("c3000"), "looking doesn't open them");
    plan(&world, edit.clone());
    let applied = mass_edit::apply(&world.cx(), VIEW).unwrap();
    assert_eq!((applied.count, applied.stale), (count, 0));
    assert!(world.is_open("c0000") && world.is_open("c3000"));
    assert_eq!(world.selected(VIEW).source, None, "the view stays as it was");
    let state = world.call("tae/found/state", json!({ "view": VIEW, "finder": "MassEdit" })).unwrap();
    assert_eq!((state["plan"].clone(), state["applied"]["count"].clone()), (Value::Null, json!(count)));
    assert!(mass_edit::apply(&world.cx(), VIEW).is_err(), "once is enough");

    let opened = World::of(ProjectType::ER, &fixture("tae_data/er"));
    assert_eq!(find_sounds(&opened), count);
    plan(&opened, edit.clone());
    mass_edit::apply(&opened.cx(), VIEW).unwrap();
    world.open_all();
    assert_eq!(contents(&world), contents(&opened));

    // They have the time already now, so there is nothing to open for
    find_sounds(&world);
    plan(&world, edit);
    let find = world.read(|project, _| {
        let find = TimeActFinds::get(project, VIEW, Finder::MassEdit).unwrap();
        (find.plan().unwrap().count(), find.plan().unwrap().unchanged)
    });
    assert_eq!(find, (0, count));
    assert!(mass_edit::apply(&world.cx(), VIEW).is_err());
    world.undo().unwrap();
    assert_eq!(contents(&world), contents(&World::of(ProjectType::ER, &fixture("tae_data/er"))));
}

#[test]
fn what_changed_since_is_left_alone() {
    let world = elden_ring();
    let animation = world.animation("c3000", 3000);
    world.select(animation.uid, &[]);
    let find = || {
        let filter = serde_json::from_value(json!({ "target": "Events" })).unwrap();
        mass_edit::find(&world.cx(), VIEW, FindScope::CurrentAnimation, &filter).unwrap();
    };
    let shift = json!({ "kind": "edit", "steps": [{ "field": "Times", "operator": "Shift", "value": "15", "inFrames": true }] });
    let count = animation.events.len();
    let start = |at: usize| world.animation("c3000", 3000).event(animation.events[at].uid).map(|e| e.data.start_time);
    let before: Vec<_> = (0..count).map(|at| start(at).unwrap()).collect();

    // The plan is made from what is there now
    find();
    let moved = animation.events[0].uid;
    world.act(|project| EditEvents::times(project, VIEW, &[(moved, 50.0, 60.0)]));
    plan(&world, shift.clone());
    world.act(|project| EditEvents::times(project, VIEW, &[(animation.events[1].uid, 70.0, 80.0)]));
    world.act(|project| DeleteEvents::new(project, VIEW, &[animation.events[2].uid]));
    world.select(animation.uid, &[]);
    let applied = mass_edit::apply(&world.cx(), VIEW).unwrap();
    assert_eq!((applied.count, applied.stale), (count - 2, 2));
    assert_eq!((start(0), start(1), start(2)), (Some(50.5), Some(70.0), None));
    assert_eq!(start(3), Some(before[3] + 0.5));

    // Another animation is another scope
    find();
    plan(&world, shift.clone());
    world.select(world.animation("c3000", 3001).uid, &[]);
    assert!(mass_edit::apply(&world.cx(), VIEW).is_err());
    assert!(mass_edit::delete(&world.cx(), VIEW).is_err());
    let state = world.call("tae/found/state", json!({ "view": VIEW, "finder": "MassEdit" })).unwrap();
    assert_eq!(state["isStale"], true);
    world.select(animation.uid, &[]);
    mass_edit::apply(&world.cx(), VIEW).unwrap();

    // IDs that were taken since
    let filter = serde_json::from_value(json!({ "target": "Animations" })).unwrap();
    for (takes_next_free, copies, ids) in [(false, 2, vec![3000, 3001, 3005, 3010, 3011, 3015]), (true, 3, Vec::new())]
    {
        mass_edit::find(&world.cx(), VIEW, FindScope::CurrentTimeAct, &filter).unwrap();
        plan(&world, json!({ "kind": "copy", "offset": "10", "takeNextFree": takes_next_free }));
        let entry = world.entries("c3000")[0].uid;
        let copy = animation.copy_as(3011, "taken");
        world.act(|project| AddAnimations::new(project, VIEW, entry, copy, AnimationPlace::ById).map(Some));
        let applied = mass_edit::apply(&world.cx(), VIEW).unwrap();
        assert_eq!((applied.count, applied.stale), (copies, 3 - copies));
        match takes_next_free {
            false => assert_eq!(world.ids("c3000", 0), ids),
            true => assert_eq!(world.ids("c3000", 0), [3000, 3001, 3005, 3010, 3011, 3012, 3015]),
        }
        world.undo().unwrap();
        world.undo().unwrap();
    }
}

#[test]
fn a_search_keeps_as_many_as_can_be_listed() {
    let world = elden_ring();
    let entry = world.entries("c3000")[0].uid;
    let copied = world.animation("c3000", 3000);
    world.act(|project| {
        let mut copy = copied.copy_as(0, "many.hkt");
        (copy.events, copy.event_groups) = (Vec::new(), Vec::new());
        let copies = (10_000..20_001).map(|id| tae::Animation { id, ..copy.clone() }).collect();
        AddAnimations::mass(project, VIEW, vec![(entry, copies)]).map(Some)
    });
    let find = |finder| {
        world.read(|project, _| {
            let find = TimeActFinds::get(project, VIEW, finder).unwrap();
            (find.matches.len(), find.is_truncated, find.is_running)
        })
    };
    let query = SearchQuery { animation: "many".into(), ..SearchQuery::default() };
    search(&world.cx(), VIEW, FindScope::CurrentSource, &query).unwrap();
    assert_eq!(find(Finder::Local), (MOST_RESULTS, true, false));
    let filter = serde_json::from_value(json!({ "target": "Animations", "animation": "many" })).unwrap();
    mass_edit::find(&world.cx(), VIEW, FindScope::CurrentSource, &filter).unwrap();
    assert_eq!(find(Finder::MassEdit), (10_001, false, false));
    let deleted = mass_edit::delete(&world.cx(), VIEW).unwrap();
    assert_eq!((deleted.count, world.ids("c3000", 0).len()), (10_001, 3));

    search(&world.cx(), VIEW, FindScope::CurrentSource, &SearchQuery::default()).unwrap();
    assert!(world.read(|project, _| TimeActFinds::get(project, VIEW, Finder::Local).is_none()), "nothing is asked for");
    world.edit(|project| TimeActViews::select_time_act(project, VIEW, None));
    let refused = search(&world.cx(), VIEW, FindScope::CurrentTimeAct, &query).unwrap_err();
    assert!(!refused.to_string().is_empty());
}

#[test]
fn a_result_is_gone_to() {
    let world = unread();
    let query = SearchQuery { animation: "a001_003001".into(), event: "[".into(), ..SearchQuery::default() };
    search(&world.cx(), VIEW, FindScope::AllSources, &query).unwrap();
    let shown = show(&world.cx(), VIEW, Finder::Global, 1).unwrap();
    let animation = world.animation("c3000", 1_003_001);
    let event = &animation.events[1];
    assert_eq!(shown, Shown { view: VIEW, time: Some(event.data.start_time) });
    let selected = world.selected(VIEW);
    assert_eq!((selected.animation, selected.events), (Some(animation.uid), vec![event.uid]));
    world.act(|project| DeleteEvents::new(project, VIEW, &[event.uid]));
    world.act(|project| DeleteAnimations::new(project, VIEW, animation.uid).map(Some));
    assert!(show(&world.cx(), VIEW, Finder::Global, 1).is_err(), "it was deleted");
    assert!(show(&world.cx(), VIEW, Finder::Global, 99).is_err());
}

#[test]
fn animations_are_found_for_other_editors() {
    let world = unread();
    let events = Events::of(&world.host);
    let link = |character: &str| Link::Animation { character: Some(character.to_owned()), is_short: false };
    let resolve = |link: &Link, id| world.read(|project, _| reference_helpers::resolve(project, link, id));
    let resolver = world.host.shared.service::<dyn Resolver>().unwrap();
    let search = |link: &Link, id| resolver.search(&world.cx(), link, id).map(Result::unwrap);

    assert_eq!(resolve(&link("c3000"), 3000), Some(Resolved::Unread));
    assert_eq!(resolve(&link("c9999"), 3000), Some(Resolved::Found(Vec::new())));
    assert_eq!(resolve(&Link::Effect, 3000), None);
    assert_eq!(resolve(&Link::Animation { character: None, is_short: false }, 3000), None);
    assert_eq!(search(&link("C3000"), 1_003_001), Some(Some("tae/select/c3000/1003001".to_owned())));
    assert_eq!(search(&link("c3000"), 1), Some(None));
    assert!(!world.is_open("c3000"), "a search only looks");

    events.take();
    world.show("c3000");
    assert!(events.take().iter().any(|event| matches!(event, Event::DocChanged(_))), "links are looked at again");
    let found =
        Found { text: "a001_003001".to_owned(), command: "tae/select/c3000/1003001".to_owned(), ..Found::default() };
    assert_eq!(resolve(&link("c3000"), 1_003_001), Some(Resolved::Found(vec![found])));
    assert_eq!(resolve(&link("c3000"), 5), Some(Resolved::Found(Vec::new())));
    assert_eq!(search(&link("c3000"), 3000), Some(Some("tae/select/c3000/3000".to_owned())));
    assert_eq!(search(&link("c3000"), 5), Some(None));
}

#[test]
fn problems_are_fixed_before_a_save() {
    let world = elden_ring();
    let entry = world.entries("c3000")[0].uid;
    let animation = world.animation("c3000", 3001).uid;
    let copy = world.animation("c3000", 3000).copy_as(1, "first");
    world.act(|project| AddAnimations::new(project, VIEW, entry, copy, AnimationPlace::At(3)).map(Some));
    world.edit(|project| {
        project.parts.get_mut::<TimeActBanks>()?.edit_animation(animation, |edit| {
            edit.animation.events[0].group = None;
            Ok(())
        })
    });
    let problems = |args: Value| world.call("tae/save-check", args).unwrap();
    let found = problems(json!({ "view": VIEW }));
    assert_eq!((found["count"].clone(), found["fixable"].clone()), (json!(2), json!(2)), "{found}");
    assert_eq!(found["lines"].as_array().unwrap().len(), 2);
    assert_eq!(problems(json!({})), found);
    let before = world.read(|project, _| snapshot(project));
    assert!(!world.call("tae/save-check/fix", json!({ "view": VIEW })).unwrap().is_null());
    assert_eq!(problems(json!({}))["count"], 0);
    assert_eq!(world.ids("c3000", 0), [1, 3000, 3001, 3005]);
    assert!(world.call("tae/save-check/fix", json!({})).unwrap().is_null(), "nothing is left to fix");
    world.undo().unwrap();
    assert_eq!(world.read(|project, _| snapshot(project)), before, "one step");
}

/// Calls commands as the page does, and notes which.
struct Page<'a> {
    world: &'a World,
    called: RefCell<BTreeSet<&'static str>>,
}

impl Page<'_> {
    fn call(&self, name: &'static str, args: Value) -> Value {
        self.called.borrow_mut().insert(name);
        self.world.call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn task(&self, name: &'static str, args: Value) -> Value {
        self.called.borrow_mut().insert(name);
        self.world.task(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn state(&self) -> Value {
        self.call("tae/view/state", json!({ "view": VIEW }))
    }

    /// The first rows of a list, with whether each is selected.
    fn rows(&self, source: &str, args: Value) -> Vec<(u64, String, bool)> {
        let list = self.world.call("list/open", json!({ "source": source, "args": args })).unwrap();
        let window = json!({ "list": list["list"], "first": 0, "count": 1000 });
        let window = self.world.call("list/window", window).unwrap();
        let row = |row: &Value| {
            (row["id"].as_u64().unwrap(), text(&row["cells"][0]).to_owned(), row["selected"] == json!(true))
        };
        window["rows"].as_array().unwrap().iter().map(row).collect()
    }
}

#[test]
fn the_page_can_do_all_of_it() {
    let world = unread();
    let page = Page { world: &world, called: RefCell::default() };
    let source = world.source("c0000");
    let view = |more: Value| {
        let mut args = json!({ "view": VIEW });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };

    assert_eq!(page.call("tae/views", Value::Null), json!([{ "view": 0, "active": true, "shown": null }]));
    assert_eq!(page.call("tae/view/select-source", view(json!({ "source": source }))), json!(VIEW));
    assert_eq!(page.state()["isWaiting"], true);
    page.task("tae/view/read", view(json!({})));
    let state = page.state();
    assert_eq!((&state["sourceName"], &state["isWaiting"]), (&json!("c0000"), &json!(false)));
    assert_eq!(state["docs"].as_array().unwrap().len(), 1);
    assert_eq!(page.call("tae/view/open", Value::Null), 1);
    page.call("tae/view/activate", view(json!({})));
    assert_eq!(page.call("tae/views", Value::Null)[0]["shown"], "c0000");
    page.call("tae/view/close", json!({ "view": 1 }));

    let entries = world.entries("c0000");
    let animation = world.animation("c0000", 3001);
    let (time_act, other) = (json!({ "timeAct": entries[0].uid }), json!({ "timeAct": entries[1].uid }));
    let of_animation = json!({ "animation": animation.uid });
    let events: Vec<_> = animation.events.iter().map(|event| event.uid).collect();
    page.call("tae/view/select-time-act", view(time_act.clone()));
    assert_eq!(page.state()["animation"], entries[0].time_act.as_ref().unwrap().animations[0].uid);
    page.call("tae/view/select-animation", view(of_animation.clone()));
    page.call("tae/view/select-events", view(json!({ "events": [events[1], events[0]], "mode": "Replace" })));
    page.call("tae/view/filter-events", view(json!({ "text": "[1" })));
    let state = page.state();
    assert_eq!((&state["events"], &state["eventFilter"]), (&json!([events[1], events[0]]), &json!("[1")));

    // The search
    let query = json!({ "animation": "3001", "event": "[" });
    page.task("tae/search", view(json!({ "scope": "CurrentSource", "query": query })));
    let local = json!({ "finder": "Local" });
    let found = page.call("tae/found/state", view(local.clone()));
    let count = found["count"].as_u64().unwrap() as usize;
    assert_eq!(
        (&found["isRunning"], &found["isAboutEvents"], &found["sources"]),
        (&json!(false), &json!(true), &json!(1))
    );
    let rows = page.rows("tae/found", view(local.clone()));
    assert_eq!(rows.len(), count);
    let selected: Vec<_> = rows.iter().filter(|row| row.2).map(|row| row.0).collect();
    assert_eq!(selected, [0, 1], "those that the view has selected: {rows:?}");
    let name = rows[2].1.rsplit(' ').next().unwrap();
    let filtered = page.rows("tae/found", view(json!({ "finder": "Local", "filter": name })));
    assert_eq!(filtered, rows.iter().filter(|row| row.1.contains(name)).cloned().collect::<Vec<_>>());
    let shown = page.task("tae/found/show", view(json!({ "finder": "Local", "found": 2 })));
    assert_eq!(shown["view"], VIEW);
    assert_eq!(page.state()["events"].as_array().unwrap().len(), 1);
    page.call("tae/found/clear", view(local.clone()));
    assert_eq!(page.call("tae/found/state", view(local.clone())), Value::Null);
    assert_eq!(page.rows("tae/found", view(local)), []);

    // The mass edit
    let types = page.call("tae/mass-edit/event-types", view(json!({})));
    let event_type = types[0]["eventType"].clone();
    assert!(text(&types[0]["label"]).starts_with(&format!("[{event_type}] ")));
    let names = |fields: Value| {
        let name = |field: &Value| text(&field["name"]).to_owned();
        fields.as_array().unwrap().iter().map(name).collect::<Vec<_>>()
    };
    let conditions = |target: &str, event_type: Value| {
        let args = view(json!({ "target": target, "eventType": event_type }));
        names(page.call("tae/mass-edit/condition-fields", args))
    };
    assert_eq!(conditions("Events", Value::Null), ["StartTime", "EndTime"]);
    assert!(conditions("Events", event_type.clone()).len() > 2);
    assert_eq!(conditions("Animations", Value::Null)[..2], ["ID", "AnimFileName"]);
    let new_fields = page.call("tae/mass-edit/new-event-fields", view(json!({ "eventType": event_type })));
    assert_eq!(names(new_fields).len() + 2, conditions("Events", event_type.clone()).len());

    let mass_edit = json!({ "finder": "MassEdit" });
    let find = |target: &str| {
        let args = view(json!({ "scope": "CurrentTimeAct", "filter": { "target": target, "animation": "3001" } }));
        page.task("tae/mass-edit/find", args);
        page.call("tae/found/state", view(mass_edit.clone()))
    };
    assert_eq!(find("Animations")["eventsInAnimations"], events.len());
    let fields = names(page.call("tae/mass-edit/step-fields", view(json!({}))));
    assert_eq!(fields[..2], ["AnimFileName", "IsLoopByDefault"], "IDs aren't set for many at once");
    assert_eq!(find("Events")["count"], events.len());
    let fields = page.call("tae/mass-edit/step-fields", view(json!({})));
    assert_eq!(names(fields.clone())[..3], ["Times", "StartTime", "EndTime"]);
    assert_eq!(fields[0]["count"], events.len());
    let some = fields.as_array().unwrap().iter().skip(3).find(|field| field["count"] != json!(events.len())).unwrap();
    let edit = json!({ "kind": "edit", "steps": [{ "field": some["name"], "operator": "Set", "value": "x" }] });
    page.task("tae/mass-edit/plan", view(json!({ "edit": edit })));
    let skips = page.call("tae/mass-edit/skips", view(json!({})));
    let skipped: usize = skips.as_array().unwrap().iter().map(|group| number(&group["count"])).sum();
    assert_eq!((skips.as_array().unwrap().len(), skipped), (2, events.len()), "{skips}");
    assert!(text(&skips[0]["first"][0]["label"]).starts_with("a000_003001"));
    let edit = json!({ "kind": "edit", "steps": [{ "field": "Times", "operator": "Shift", "value": "3" }] });
    page.task("tae/mass-edit/plan", view(json!({ "edit": edit })));
    let planned = page.call("tae/found/state", view(mass_edit.clone()))["plan"].clone();
    assert_eq!((number(&planned["count"]), number(&planned["skipped"])), (events.len(), 0));
    assert_eq!(page.rows("tae/mass-edit/plan", view(json!({}))).len(), number(&planned["lines"]));
    let applied = page.task("tae/mass-edit/apply", view(json!({})));
    assert_eq!((&applied["action"], &applied["count"]), (&json!("Edited"), &json!(events.len())));
    assert_eq!(page.rows("tae/mass-edit/plan", view(json!({}))), [], "it is done");
    world.undo().unwrap();
    find("Events");
    assert_eq!(page.task("tae/mass-edit/delete", view(json!({})))["action"], "DeletedEvents");
    assert_eq!(world.animation("c0000", 3001).events.len(), 0);
    world.undo().unwrap();

    // The edits
    let unchanged = world.read(|project, _| snapshot(project));
    let edit = |name: &'static str, args: Value| {
        let changes = page.call(name, view(args.clone()));
        assert_eq!(changes["docs"].as_array().unwrap().len(), 1, "{name}: {changes}");
        assert!(world.read(|project, _| snapshot(project)) != unchanged, "{name} {args}");
    };
    let undoing = |name, args| {
        edit(name, args);
        world.undo().unwrap();
        assert!(world.read(|project, _| snapshot(project)) == unchanged, "{name}");
    };
    let with = |of: &Value, field: &str, text: &str| json!({ "timeAct": of["timeAct"], "animation": of["animation"], "field": field, "text": text });
    undoing("tae/time-act/set", with(&time_act, "Id", "77"));
    undoing("tae/time-act/rename", json!({ "timeAct": other["timeAct"], "name": " a040 " }));
    undoing("tae/time-act/delete", other.clone());
    undoing("tae/time-act/revert", time_act.clone());
    undoing("tae/time-act/restore-animations", time_act.clone());
    undoing("tae/animation/set", with(&of_animation, "FileName", "b.hkt"));
    undoing("tae/animation/delete", of_animation.clone());
    undoing("tae/animation/revert", of_animation.clone());
    page.call("tae/view/select-animation", view(of_animation.clone()));
    page.call("tae/view/select-events", view(json!({ "events": events, "mode": "Replace" })));
    undoing("tae/event/revert", json!({}));
    undoing("tae/event/revert", json!({ "events": events }));
    page.call("tae/view/select-events", view(json!({ "events": [events[1]], "mode": "Replace" })));
    undoing("tae/event/delete", json!({}));
    undoing("tae/event/delete", json!({ "events": [events[0], events[2]] }));
    assert!(world.call("tae/time-act/rename", view(json!({ "timeAct": other["timeAct"], "name": "a000" }))).is_err());
    let same = view(json!({ "timeAct": other["timeAct"], "name": "a033" }));
    assert_eq!(world.call("tae/time-act/rename", same).unwrap(), Value::Null, "it is called that");

    // Those that need something to be wrong
    world.edit(|project| {
        project.parts.get_mut::<TimeActBanks>()?.edit_time_act(entries[0].uid, |edit| {
            edit.time_act.animations.swap(0, 1);
            Ok(())
        })?;
        project.parts.get_mut::<TimeActBanks>()?.edit_animation(animation.uid, |edit| {
            edit.animation.events[0].group = None;
            edit.animation.events[1].data.parameter_bytes = vec![0xFF; 1000];
            Ok(())
        })
    });
    assert_eq!(page.call("tae/save-check", view(json!({})))["fixable"], 2);
    let before = world.read(|project, _| snapshot(project));
    let changes = [
        ("tae/time-act/sort-animations", time_act),
        ("tae/animation/group-events", of_animation),
        ("tae/event/force-layout", json!({ "event": events[1] })),
        ("tae/save-check/fix", json!({})),
    ];
    for (name, args) in changes {
        assert!(!page.call(name, view(args)).is_null(), "{name}");
        world.undo().unwrap();
        assert!(world.read(|project, _| snapshot(project)) == before, "{name}");
    }

    let mut registry = Registry::default();
    registry.module("ed-tae/tae_edit", ed_tae::tae_edit::register);
    let all: BTreeSet<_> = registry.commands().map(|(name, _)| name).collect();
    assert_eq!(page.called.into_inner(), all);
}
