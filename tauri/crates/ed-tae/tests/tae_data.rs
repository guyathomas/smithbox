//! `tests/fixtures/tae_data` is made by `parity-app/Generators/ScriptTaeData.cs`: small projects of ten games, what C# lists
//! and compares in them, and the files it saves after the edits that [`World::edit_as_csharp`] makes too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{fs, thread};

use ed_tae::tae_data::*;
use sb_contract::*;
use sb_edit::Edit;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_project::vfs::{english, Text, VfsPath};
use sb_scripts::tae;
use sb_settings::{Localization, Settings};
use serde_json::{json, Value};

const GAMES: [ProjectType; 10] = {
    use ProjectType::*;
    [DES, DS1, DS1R, BB, DS3, SDT, ER, NR, AC6, DB_NT]
};

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tae_data").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn name_of(game: ProjectType) -> String {
    format!("{game:?}").to_ascii_lowercase()
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn from_hex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap()).collect()
}

fn hash(data: &[u8]) -> String {
    let hash =
        data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// `True` and `False` of C#.
fn cs(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

fn status(status: VanillaStatus) -> &'static str {
    match status {
        VanillaStatus::Unchanged => "Same",
        VanillaStatus::Modified => "Modified",
        VanillaStatus::Added => "Added",
        _ => "Unknown",
    }
}

fn join(items: impl IntoIterator<Item = impl ToString>, separator: &str) -> String {
    items.into_iter().map(|item| item.to_string()).collect::<Vec<_>>().join(separator)
}

/// The first difference is easier to read than two whole values.
#[track_caller]
fn assert_same(found: &Value, expected: &Value, at: &str) {
    match (found, expected) {
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>(), "{at}");
            for (key, value) in a {
                assert_same(value, &b[key], &format!("{at}/{key}"));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (a, b)) in a.iter().zip(b).enumerate() {
                assert_same(a, b, &format!("{at}/{index}"));
            }
        }
        _ => assert_eq!(found, expected, "{at}"),
    }
}

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("tae-data-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_tae::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_time_act_editor: true,
            enable_havok_editor: true,
            enable_behavior_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        Self { host, id, folder }
    }

    /// The project of a fixture with all of its sources open.
    fn of(game: ProjectType, case: &Value) -> Self {
        let files = case["Files"].as_object().unwrap().iter();
        let world =
            Self::new(game, &files.map(|(path, data)| (path.clone(), from_base64(data.as_str().unwrap()))).collect());
        world.load();
        world.open_all();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn load(&self) {
        TimeActEditor.load(&self.cx()).unwrap();
        let start = Instant::now();
        while self.read(|_, banks| banks.is_scanning()) {
            assert!(start.elapsed() < Duration::from_secs(60), "the scan doesn't end");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn open_all(&self) {
        for source in self.read(|_, banks| banks.all_sources().map(|source| source.uid).collect::<Vec<_>>()) {
            open_source(&self.cx(), source).unwrap();
        }
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &TimeActBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<TimeActBanks>()?))).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn text(&self) -> Text {
        text_of(self.host.shared.get::<Localization>())
    }

    fn source(&self, name: &str) -> u32 {
        self.read(|_, banks| banks.model_sources().find(|source| source.name == name).unwrap().uid)
    }

    fn animation_files(&self, source: u32, with_shared_sets: bool) -> AnimationFiles {
        let (of, files, format) = self.read(|project, banks| {
            let files = project.parts.get::<ProjectModel>().unwrap().files.clone();
            let format = Reading::of(project).unwrap().format;
            (AnimationFilesOf::new(banks.source(source).unwrap()), files, format)
        });
        of.open(files.fs(), &format, with_shared_sets).unwrap()
    }

    /// As `ScriptTaeData.Dump`.
    fn dump(&self) -> Value {
        let text = self.text();
        self.read(|_, banks| banks.all_sources().map(|source| dump_source(source, &text)).collect())
    }

    /// What `ScriptTaeData.Edit` does.
    fn edit_as_csharp(&self) -> Value {
        let (player, enemy) = (self.source("c0000"), self.source("c3000"));
        let reading = self.read(|project, _| Reading::of(project).unwrap());

        // Moves an event and two animations
        let first = self.read(|_, banks| banks.source(player).unwrap().entries()[0].uid);
        self.edit(|project| {
            project.parts.get_mut::<TimeActBanks>()?.edit_time_act(first, |time_act| {
                Arc::make_mut(&mut time_act.animations[1]).events[0].data.start_time = 0.75;
                time_act.animations.swap(0, 1);
                Ok(())
            })
        });

        // Duplicates a033 with its files
        let (original, index, rules, bytes) = self.read(|_, banks| {
            let source = banks.source(player).unwrap();
            let original = source.entries().iter().find(|entry| entry.file.category == 33).unwrap();
            (original.file.clone(), source.free_category(original), source.rules, original.bytes().unwrap())
        });
        let file = original.sibling(&rules.time_act_name(index), index, bytes);
        let mut parsed = reading.parse(&file).unwrap();
        let moved = MovedFiles::retarget(&mut parsed.data, rules, original.category, index);
        let duplicated = prepare_files(&moved, &self.animation_files(player, false)).unwrap();
        let copy = self.read(|project, _| {
            with_ids(project, TimeActEntry::id_count(Some(&parsed)), |ids| {
                TimeActEntry::added(ids.take(), file, Some(TimeAct::new(parsed, ids)))
            })
            .unwrap()
        });
        self.edit(|project| {
            let banks = project.parts.get_mut::<TimeActBanks>()?;
            banks.own_entry(player, &copy);
            banks.insert_entry(player, copy.clone(), None)?;
            for file in &duplicated.files {
                banks.set_pending(player, file.id, Some(file.clone()))?;
            }
            Ok(())
        });

        self.import(player, 3000, b"imported");
        let size = rules.category_size();
        self.import(enemy, size + 3005, b"new in 1");
        self.import(enemy, 7 * size + 1, b"new category");
        self.edit(|project| {
            let banks = project.parts.get_mut::<TimeActBanks>()?;
            let entries: Vec<_> = banks.source(enemy)?.entries().iter().map(|entry| entry.uid).collect();
            banks.edit_time_act(entries[1], |time_act| {
                let id = time_act.animations[0].data.id;
                Arc::make_mut(&mut time_act.animations[1]).data.id = id;
                Arc::make_mut(&mut time_act.animations[0]).events[0].group = None;
                Ok(())
            })?;
            banks.rename_entry(entries[1], "a999", 999)?;
            banks.remove_entry(entries[2]).map(drop)
        });
        let asset = self.edit(|project| {
            let banks = project.parts.get_mut::<TimeActBanks>()?;
            let source = banks.sources(SourceKind::Asset).next().unwrap();
            let (asset, animation) = (source.uid, source.entries()[0].time_act.as_ref().unwrap().animations[0].uid);
            banks.edit_animation(animation, |animation| {
                animation.events.remove(0);
                Ok(())
            })?;
            Ok(asset)
        });
        self.edit(|project| {
            for source in [player, enemy, asset] {
                let doc = project.parts.get::<TimeActBanks>()?.source(source)?.open().unwrap().doc;
                project.mark_unsaved(doc);
            }
            Ok(())
        });

        let pending = |source: &TimeActSource| {
            let line = |file: &Arc<PendingAnimationFile>| {
                let bytes = String::from_utf8_lossy(&file.bytes).into_owned();
                format!("{} {bytes} {}", file.id, join(file.binders.iter().map(VfsPath::as_str), ","))
            };
            (source.name.clone(), source.pending().values().map(line).collect::<Value>())
        };
        json!({
            "Index": index,
            "Copied": duplicated.files.len(),
            "Kept": duplicated.kept,
            "Missing": duplicated.missing,
            "Retargeted": moved.retargeted,
            "Pending": self.read(|_, banks| banks.model_sources().map(pending).collect::<serde_json::Map<_, _>>()),
        })
    }

    fn import(&self, source: u32, id: i64, bytes: &[u8]) {
        let binders = self.animation_files(source, false).import_binders(id);
        let file = Arc::new(PendingAnimationFile { id, bytes: bytes.to_vec(), binders });
        self.edit(|project| project.parts.get_mut::<TimeActBanks>()?.set_pending(source, id, Some(file.clone())));
    }

    fn save(&self, scope: SaveScope) -> SaveReport {
        TimeActEditor.save(&self.cx(), scope).unwrap()
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| TimeActEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn add(folder: &Path, root: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, root, files);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                    files.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        let mut files = BTreeMap::new();
        add(&self.folder, &self.folder, &mut files);
        files
    }
}

fn dump_source(source: &TimeActSource, text: &Text) -> Value {
    let entries = source.entries().iter().map(|entry| {
        let diff = source.entry_diff(entry, true).unwrap();
        let vanilla = source.open().unwrap().vanilla().unwrap().entry(entry);
        let removed = diff.removed_animations.iter().map(|at| vanilla.unwrap().time_act().unwrap().data.animations[*at].id);
        let animations = entry.time_act.as_ref().unwrap().animations.iter().map(|animation| {
            let name = source.animation_name(entry, animation);
            format!("{} {name} {}", animation.data.id, dump_diff(source, entry, animation))
        });
        json!({
            "Name": entry.file.name,
            "BinderID": entry.file.file_id,
            "BindIndex": entry.file.category,
            "BinderFileName": entry.file.path,
            "IsDirty": entry.is_unsaved(),
            "Free": source.free_category(entry),
            "Status": status(source.entry_status(entry)),
            "Diff": format!(
                "{} {} {} {} {}",
                status(diff.status), cs(diff.header_changed), diff.modified_animations, diff.added_animations, join(removed, ",")
            ),
            "Animations": animations.collect::<Value>(),
        })
    });
    json!({
        "Name": source.name,
        "SourcePath": source.path.as_str(),
        "Model": source.model.as_ref().map(VfsPath::as_str),
        "Kind": format!("{:?}", source.rules.kind),
        "DisplayName": source.display_name(text),
        "IsUnsaved": source.is_unsaved(),
        "GameHasSource": source.open().unwrap().vanilla().unwrap().is_there,
        "Entries": entries.collect::<Value>(),
    })
}

fn dump_diff(source: &TimeActSource, entry: &TimeActEntry, animation: &Arc<Animation>) -> String {
    let diff = source.animation_diff(entry, animation).unwrap();
    if diff.status != VanillaStatus::Modified {
        return status(diff.status).to_owned();
    }
    let events = diff.events(animation, source.vanilla_animation(entry, animation));
    let events = if diff.events_changed { dump_match(events) } else { String::new() };
    let changes = [diff.mini_header_changed, diff.file_name_changed, diff.events_changed, diff.groups_changed];
    format!("Modified {} {events}", join(changes.map(cs), " "))
}

fn dump_match(events: &EventMatch) -> String {
    let pair = |pair: &Option<EventPair>| match pair {
        Some(pair) => format!("{}{}", pair.other, if pair.is_same { "=" } else { "" }),
        None => "+".to_owned(),
    };
    format!("{}|{}", join(events.pairs.iter().map(pair), ","), join(&events.removed, ","))
}

/// As `ScriptTaeData.Lookups`.
fn lookups(world: &World) -> Value {
    let mut result = serde_json::Map::new();
    let text = world.text();
    let sources = world.read(|_, banks| {
        banks.all_sources().map(|source| (source.uid, source.display_name(&text), source.rules)).collect::<Vec<_>>()
    });
    for (uid, name, rules) in sources {
        let size = rules.category_size();
        let ids = [0, 1, 20, 3000, 3001, 3002, 3005, 33 * size + 3000, 33 * size + 3001, 5 * size];
        let ids = ids.into_iter().chain([3000, 3001, 9000].map(|id| size + id));
        for is_shared in [false, true] {
            let files = world.animation_files(uid, is_shared);
            let line = |id: i64| {
                let contents = files.read(id).unwrap().map_or("-".to_owned(), |bytes| hash(&bytes));
                let binders = files.import_binders(id);
                let binders = join(binders.iter().map(VfsPath::as_str), ",");
                format!("{id} {} {} {contents} {binders}", cs(files.is_stored(id)), files.file_name(id))
            };
            let mut stored: Vec<_> = files.stored_ids().collect();
            stored.sort_unstable();
            let (source_name, path) = world.read(|_, banks| {
                let source = banks.source(uid).unwrap();
                (source.name.clone(), source.path.clone())
            });
            let lacks = [77, 5].map(|id| files.lacks_types(&tagfile(id), std::slice::from_ref(&path)).unwrap());
            result.insert(
                format!("{name}{}", if is_shared { " shared" } else { "" }),
                json!({
                    "SetName": files.set_name,
                    "HasAnimationFiles": (!files.is_empty()),
                    "Stored": join(stored, ","),
                    "Files": ids.clone().map(line).collect::<Value>(),
                    "Binder": files.binder_named(&format!("{source_name}.ANIBND.dcx")).map(VfsPath::as_str),
                    "Lacks": lacks,
                }),
            );
        }
        let links = world.read(|_, banks| dump_links(banks.source(uid).unwrap()));
        result.insert(format!("{name} links"), links);
    }
    result.into()
}

fn dump_links(source: &TimeActSource) -> Value {
    let entries = || source.entries().iter().map(|entry| (entry, entry.time_act.as_ref().unwrap()));
    let all = || entries().flat_map(|(entry, time_act)| time_act.animations.iter().map(move |other| (entry, other)));
    let name = |animation: u32| {
        let (entry, animation) = all().find(|(_, other)| other.uid == animation).unwrap();
        source.animation_name(entry, animation)
    };
    let importers = all().map(|(_, animation)| {
        let links = importers(source, animation.uid);
        let links = links.iter().map(|link| format!("{} {}", name(link.animation), cs(link.with_events)));
        format!("{}: {}", name(animation.uid), join(links, ", "))
    });
    let identical = [false, true].map(|same_times| {
        let events = all().flat_map(|(_, animation)| &animation.events);
        events.map(|event| identical_events(source, event.uid, same_times).len()).sum::<usize>()
    });
    let copied = all().map(|(entry, animation)| {
        let copied = CopiedAnimation::new(source, entry, animation);
        let import = copied.imported_id().map(|id| id.to_string()).unwrap_or_default();
        format!("{} {} {import}", copied.name, copied.file_name("NEW"))
    });
    json!({ "Importers": importers.collect::<Value>(), "Identical": identical, "Copied": copied.collect::<Value>() })
}

/// A Havok file that takes its types from this compendium.
fn tagfile(compendium: u64) -> Vec<u8> {
    let section = |name: &str, flag: u32, data: &[u8]| {
        [&((data.len() as u32 + 8) | flag).to_be_bytes(), name.as_bytes(), data].concat()
    };
    let children = [section("SDKV", 1 << 30, b"20160200"), section("TCRF", 1 << 30, &compendium.to_le_bytes())];
    section("TAG0", 0, &children.concat())
}

#[test]
fn projects_are_as_in_csharp() {
    thread::scope(|scope| {
        for game in GAMES {
            scope.spawn(move || {
                let name = name_of(game);
                let case = fixture(&name);
                let world = World::of(game, &case);
                assert_same(&world.dump(), &case["Loaded"], &format!("{name} loaded"));
                assert_same(&lookups(&world), &case["Lookups"], &format!("{name} lookups"));
                assert!(world.unsaved().is_empty());

                assert_same(&world.edit_as_csharp(), &case["Edits"], &format!("{name} edits"));
                assert_same(&world.dump(), &case["Edited"], &format!("{name} edited"));
                assert_eq!(world.unsaved().len(), 3, "{name}");
                let issues = world.read(|project, banks| {
                    let groups = &project.parts.get::<TimeActAssets>().unwrap().groups;
                    let check = |source| check_before_save(source, groups, &world.text());
                    let line = |issue: SaveIssue| {
                        let fix = match issue.fix {
                            Some(SaveFix::SortAnimations) => "TimeActSortAnimationsAction",
                            Some(SaveFix::GroupEvents { .. }) => "TimeActGroupEventsAction",
                            None => "",
                        };
                        format!("{}|{fix}", issue.message)
                    };
                    banks.all_sources().flat_map(check).map(line).collect::<Value>()
                });
                assert_same(&issues, &case["Issues"], &format!("{name} issues"));

                let report = world.save(SaveScope::All);
                assert_eq!((report.saved.len(), report.failed), (3, Vec::new()), "{name}");
                assert!(world.unsaved().is_empty());
                assert_same(&world.dump(), &case["Saved"], &format!("{name} saved"));
                assert_files(&world, &case, &name);

                // What was written reads the same
                let again = World::new(game, &world.files());
                again.load();
                again.open_all();
                assert_same(&again.dump(), &case["Saved"], &format!("{name} again"));
            });
        }
    });
}

/// Compressed files are the same when their contents and the type of the compression are.
fn assert_files(world: &World, case: &Value, name: &str) {
    let files = world.files();
    let before = case["Files"].as_object().unwrap();
    let saved = case["SavedFiles"].as_object().unwrap();
    let is_new = |(path, data): &(&String, &Vec<u8>)| {
        let old = before.get(*path).map(|old| from_base64(old.as_str().unwrap()));
        !path.ends_with(".prev") && !path.starts_with("settings") && old.as_ref() != Some(*data)
    };
    let changed: Vec<_> = files.iter().filter(is_new).map(|(path, _)| path.clone()).collect();
    assert_eq!(changed, saved.keys().cloned().collect::<Vec<_>>(), "{name}");
    for (path, expected) in saved {
        let found = sb_containers::decompress(&files[path]).unwrap();
        let expected = sb_containers::decompress(&from_base64(expected.as_str().unwrap())).unwrap();
        assert_eq!(found.1, expected.1, "{name} {path}");
        assert!(found.0 == expected.0, "{name} {path} differs");
    }
}

#[test]
fn rules_are_as_in_csharp() {
    let rules = fixture("rules");
    let texts = World::new(ProjectType::ER, &BTreeMap::new());
    let text = texts.text();
    for game in GAMES {
        let name = name_of(game);
        let expected = rules[&name].as_object().unwrap();
        let paths = [
            ("character", "/chr/c0000.anibnd.dcx"),
            ("asset", "/obj/o0100.objbnd.dcx"),
            ("behavior", "/chr/c0000.behbnd.dcx"),
        ];
        for (kind, path) in paths {
            let rules = SourceRules::new(game, &VfsPath::new(path).unwrap());
            let ids = [0, 7, 3000, 9999, 10000, 123_456, 999_999, 1_000_000, 33_003_000, 999_003_000, 1_000_000_000];
            let files = [
                (-1, "a.hkx"),
                (5, "a.HKX.dcx"),
                (5, "a.tae"),
                (999_999, "a.hkx"),
                (1_000_000, "a.hkx"),
                (1_000_000_000, "a.hkx"),
                (1_033_003_000, "a.hkx"),
            ];
            let names = ["a000", "a123", "a299", "a300", "a600", "a998", "a999", "a00", "a0000", "b000", "", "A000"];
            let found = json!({
                "Kind": format!("{:?}", rules.kind),
                "Names": ids.map(|id| format!("{} {}", rules.animation_name(id), rules.animation_file_id(id))),
                "Ids": files.map(|(id, name)| rules.animation_of_file(id, name).unwrap_or(-1)),
                "Checks": names.map(|name| rules.check_name(name, std::iter::empty(), &text).err()),
            });
            assert_same(&found, &expected[kind], &format!("{name} {kind}"));
        }

        let settings = texts.host.shared.get::<Settings>();
        let (assets, warnings) = TimeActAssets::load(game, &settings, &text);
        assert!(warnings.is_empty(), "{name}: {warnings:?}");
        for source in ["c0000", "o0100"] {
            let def = assets.def(source).unwrap();
            let mut events: Vec<_> = def.template().unwrap().events.values().collect();
            events.sort_by_key(|event| event.id);
            let lines = events.iter().map(|event| {
                let text = describe_event(def, event);
                format!("{} {}", event.id, hash(text.as_bytes()))
            });
            assert_same(&lines.collect(), &expected[&format!("{source} events")], &format!("{name} {source}"));
        }
        let groups = (0..1000).filter_map(|event| Some(format!("{event}:{}", assets.groups.find(event)?.group_type)));
        let groups = format!("{} {}", cs(assets.groups.events_need_groups), join(groups, " "));
        assert_eq!(expected["groups"], groups, "{name}");
        let letters = (0..100).filter_map(|sound| Some(format!("{sound}:{}", assets.sound_type_letter(sound)?)));
        assert_eq!(expected["letters"], join(letters, " "), "{name}");

        let def = assets.def("c0000").unwrap();
        for line in expected["odd"].as_array().unwrap() {
            let mut parts = line.as_str().unwrap().splitn(3, ' ');
            let (event_type, bytes) = (parts.next().unwrap().parse().unwrap(), from_hex(parts.next().unwrap()));
            let event = tae::Event::new(0.0, 1.0, event_type, 0, bytes);
            let (layout, big_endian) = (def.event(event_type), game == ProjectType::DES);
            let mut found = why_no_layout(&event, layout, big_endian, &text).unwrap();
            if let Some(changes) = layout.and_then(|layout| preview_forced(&event, layout, big_endian).ok()) {
                let byte = |byte: Option<u8>| byte.map(|byte| byte.to_string()).unwrap_or_default();
                let line = |change: &ByteChange| {
                    let field = change.field.clone().unwrap_or_default();
                    format!(
                        "{},{},{},{field},{}",
                        change.offset,
                        byte(change.old),
                        byte(change.new),
                        cs(change.is_fixed)
                    )
                };
                found = format!("{found} {}", join(changes.iter().map(line), ";"));
            }
            let mut expected = parts.next().unwrap();
            // C# gives the first line of its error, which only says the type again
            if let Some((start, _)) = expected.split_once("Event Type:") {
                found.truncate(start.len());
                expected = start;
            }
            assert_eq!(found, expected, "{name} {event_type}");
        }
    }
}

/// As `ScriptTaeData.DescribeEvent`.
fn describe_event(def: &TimeActDef, layout: &tae::EventTemplate) -> String {
    use std::fmt::Write;
    let id = layout.id;
    let Simulation { role, animation_base: base, animation_step: step } = def.simulation(id);
    let mut text = format!("{} {} {role:?} {base} {step}", layout.name, layout.byte_count());
    for parameter in layout.parameters.values() {
        write!(text, "\n{}", parameter.name).unwrap();
        if let Some(meta) = def.field(id, &parameter.name) {
            let values = [&meta.param_ref, &meta.alias, &meta.project_enum, &meta.behavior_ref].map(String::as_str);
            let flags = [meta.is_bool, meta.obsolete, meta.separator].map(cs);
            write!(text, "|{}|{}|{}", values.join("|"), flags.join("|"), meta.default_value).unwrap();
        }
        if let Some(annotation) = def.annotation(id, &parameter.name) {
            write!(text, "|{}|{}", annotation.name, annotation.description).unwrap();
        }
        let options = parameter.enum_entries.iter().flat_map(|entries| entries.keys());
        write!(text, "|{}", join(options, ",")).unwrap();
    }
    for alias in AliasType::ALL {
        if let Some(name) = def.alias_parameter(id, *alias) {
            write!(text, "\n{alias:?}={name}").unwrap();
        }
    }
    text
}

#[test]
fn events_are_matched_as_in_csharp() {
    let event = |line: &Value| {
        let parts: Vec<_> = line.as_str().unwrap().split(' ').collect();
        let times = [1, 2].map(|at| parts[at].parse::<f32>().unwrap());
        tae::Event::new(times[0], times[1], parts[0].parse().unwrap(), parts[3].parse().unwrap(), from_hex(parts[4]))
    };
    let events = |value: &Value| value.as_array().unwrap().iter().map(event).collect::<Vec<_>>();
    for (index, case) in fixture("matches").as_array().unwrap().iter().enumerate() {
        let current: Vec<_> =
            events(&case["Current"]).into_iter().map(|data| ed_tae::tae_data::Event::new(0, None, data)).collect();
        let found = match_events(&current, &events(&case["Other"]));
        assert_eq!(case["Match"], dump_match(&found), "{index}");
        let statuses = (0..current.len()).map(|at| found.status(at));
        let modified = statuses.filter(|status| *status == VanillaStatus::Modified).count();
        assert_eq!(modified, found.modified_count(), "{index}");
    }
}

#[test]
fn bindings_are_current() {
    assert_bindings("ed-tae/tae_data", ed_tae::tae_data::register);
}

/// The project of Elden Ring, on which the tests below work. Its sources are open.
fn elden_ring() -> World {
    World::of(ProjectType::ER, &fixture("er"))
}

impl World {
    /// Changes an event of a source's first time act.
    fn touch(&self, source: &str) {
        let source = self.source(source);
        self.edit(|project| {
            let banks = project.parts.get_mut::<TimeActBanks>()?;
            let time_act = banks.source(source)?.entries().iter().find_map(|entry| entry.time_act.as_ref()).unwrap();
            let event = time_act.animations[0].events[0].uid;
            banks.edit_event(event, |event| {
                event.data.unk04 += 1;
                Ok(())
            })?;
            let doc = banks.doc_of(event).unwrap();
            project.mark_unsaved(doc);
            Ok(())
        });
    }

    fn set_settings(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update::<Settings, _>(change);
    }

    fn show(&self, view: u32, source: Option<&str>) {
        let source = source.map(|name| self.source(name));
        self.edit(|project| Ok(project.parts.get_mut::<TimeActBanks>()?.show(view, source)));
    }

    fn project_file(&self, path: &str) -> PathBuf {
        self.folder.join("project").join(path)
    }
}

#[test]
fn a_view_saves_its_own_source() {
    let world = elden_ring();
    let before = world.files();
    let changed = || {
        let files = world.files();
        files
            .into_iter()
            .filter(|(path, data)| before.get(path) != Some(data) && !path.ends_with(".prev"))
            .map(|(path, _)| path)
            .collect::<Vec<_>>()
    };
    world.touch("c3000");
    world.touch("c3001");
    world.touch("aeg001_003");
    // Nothing is shown there
    let others = |count: u32, names: &str| {
        format!(
            "{count} other source(s) still have unsaved time act changes, because Save only writes the open source. Use Save All to write them: {names}"
        )
    };
    let report = world.save(SaveScope::Current { view: 7 });
    assert_eq!((report.saved, report.warnings), (vec![], vec![others(3, "c3000, c3001, aeg001_003")]));
    assert!(changed().is_empty());

    world.show(7, Some("c3001"));
    let report = world.save(SaveScope::Current { view: 7 });
    assert_eq!((report.saved, report.warnings), (vec!["c3001".to_owned()], vec![others(2, "c3000, aeg001_003")]));
    assert_eq!(changed(), ["project/chr/c3001.anibnd.dcx"]);
    assert_eq!(world.unsaved(), ["c3000", "aeg001_003"]);
    assert_eq!(world.save(SaveScope::All).saved, ["c3000", "aeg001_003"]);

    // Without changes only when the user wants that, and only what is shown
    world.show(7, Some("c0000"));
    fs::remove_file(world.project_file("chr/c0000.anibnd.dcx")).unwrap();
    assert_eq!(world.save(SaveScope::Current { view: 7 }), SaveReport::default());
    world.set_settings(|settings| settings.time_act_editor.TimeActEditor_Allow_Unmodified_Save = true);
    assert_eq!(world.save(SaveScope::All), SaveReport::default());
    assert_eq!(world.save(SaveScope::Current { view: 7 }).saved, ["c0000"]);
    assert!(world.project_file("chr/c0000.anibnd.dcx").exists());
}

#[test]
fn what_cannot_be_read_stays() {
    let case = fixture("er");
    let mut files: BTreeMap<_, _> = case["Files"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(path, data)| (path.clone(), from_base64(data.as_str().unwrap())))
        .collect();
    let path = "project/chr/c3000.anibnd.dcx";
    let (mut binder, compression) = sb_containers::read_file::<sb_containers::Bnd4>(&files[path]).unwrap();
    let damaged = binder.files.iter_mut().find(|file| file.id == 5_000_001).unwrap();
    damaged.bytes.truncate(40);
    let damaged = damaged.bytes.clone();
    files.insert(path.to_owned(), sb_containers::write_file(&binder, compression).unwrap());
    let world = World::new(ProjectType::ER, &files);
    world.load();
    world.open_all();
    let source = world.source("c3000");
    let readable = |world: &World| {
        world.read(|_, banks| {
            banks.source(source).unwrap().entries().iter().map(|entry| entry.time_act.is_some()).collect::<Vec<_>>()
        })
    };
    assert_eq!(readable(&world), [true, false, true]);

    world.touch("c3000");
    assert_eq!(world.save(SaveScope::All).saved, ["c3000"]);
    let (saved, _) = sb_containers::read_file::<sb_containers::Bnd4>(&world.files()[path]).unwrap();
    for (old, new) in binder.files.iter().zip(&saved.files) {
        let is_same = old.bytes == new.bytes;
        assert_eq!((old.id, is_same), (new.id, old.id != 5_000_000), "{:?}", old.name);
    }
    assert_eq!(saved.files.iter().find(|file| file.id == 5_000_001).unwrap().bytes, damaged);
}

#[test]
fn failed_saves_stay_unsaved() {
    let world = elden_ring();
    world.touch("c3000");
    world.touch("c3001");
    fs::remove_file(world.project_file("chr/c3000.anibnd.dcx")).unwrap();
    let report = world.save(SaveScope::All);
    assert_eq!(report.saved, ["c3001"]);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].error.message, "Failed to find binder file: /chr/c3000.anibnd.dcx");
    assert_eq!(world.unsaved(), ["c3000"]);
}

#[test]
fn imports_can_be_undone() {
    let world = elden_ring();
    let source = world.source("c3001");
    let before = world.files();
    world.import(source, 3000, b"mine");
    let mark = || {
        world.edit(|project| {
            let doc = project.parts.get::<TimeActBanks>()?.source(source)?.open().unwrap().doc;
            project.mark_unsaved(doc);
            Ok(())
        });
    };
    mark();
    assert_eq!(world.unsaved(), ["c3001"]);
    world.edit(|project| project.parts.get_mut::<TimeActBanks>()?.set_pending(source, 3000, None));
    // Nothing is left to write, so the save only takes the mark away
    world.save(SaveScope::All);
    assert!(world.unsaved().is_empty());
    assert_eq!(world.files(), before);
}

#[test]
fn sources_close_when_nothing_needs_them() {
    let world = elden_ring();
    let release = |name: &str| {
        let source = world.source(name);
        world.edit(|project| release_source(project, source))
    };
    let entry = world.read(|_, banks| banks.source(world_source(banks, "c3001")).unwrap().entries()[0].uid);
    world.show(1, Some("c3001"));
    assert!(!release("c3001"));
    world.show(1, None);
    assert!(release("c3001"));
    assert!(!release("c3001"));
    assert!(world.read(|_, banks| banks.find(entry).is_none()));
    // It gets new ids, because the history can't lead into it
    open_source(&world.cx(), world.source("c3001")).unwrap();
    let again = world.read(|_, banks| banks.source(world_source(banks, "c3001")).unwrap().entries()[0].uid);
    assert_ne!(entry, again);

    // One that was edited stays for the history, also when it is saved
    world.touch("c3000");
    assert!(!release("c3000"));
    world.save(SaveScope::All);
    assert!(!release("c3000"));
}

fn world_source(banks: &TimeActBanks, name: &str) -> u32 {
    banks.model_sources().find(|source| source.name == name).unwrap().uid
}

#[test]
fn loading_again_starts_over() {
    let world = elden_ring();
    world.touch("c3000");
    let old = world.source("c3000");
    // The first of these is stopped by the second
    TimeActEditor.load(&world.cx()).unwrap();
    world.load();
    assert!(world.unsaved().is_empty());
    let names = world.read(|_, banks| {
        assert!(banks.source(old).is_err());
        assert!(banks.all_sources().all(|source| source.open().is_none()));
        banks.all_sources().map(|source| source.name.clone()).collect::<Vec<_>>()
    });
    assert_eq!(names, ["c0000", "c3000", "c3001", "aeg001_003"]);
    // The scan is only for the load
    let call = Call { name: "tae/scan".to_owned(), project: Some(world.id), args: Value::Null };
    world.host.call(call).unwrap();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(world.read(|_, banks| banks.all_sources().count()), 4);

    world.edit(|project| {
        TimeActEditor.unload(project);
        assert!(project.parts.get::<TimeActBanks>().is_err());
        assert_eq!(project.documents().of("tae").count(), 0);
        Ok(())
    });
}

#[test]
fn characters_can_be_added_later() {
    let world = elden_ring();
    let path = |name: &str| VfsPath::new(&format!("/chr/{name}.anibnd.dcx")).unwrap();
    let add = |name: &str| add_character_source(&world.cx(), &path(name)).unwrap();
    assert_eq!((add("c3000"), add("c3002"), add("c9999")), (None, None, None));
    fs::copy(world.project_file("chr/c3001.anibnd.dcx"), world.project_file("chr/C2999.anibnd.dcx")).unwrap();
    let added = add("C2999").unwrap();
    assert_eq!(add("c2999"), None);
    world.read(|_, banks| {
        let names: Vec<_> = banks.sources(SourceKind::Character).map(|source| source.name.as_str()).collect();
        assert_eq!(names, ["c0000", "C2999", "c3000", "c3001"]);
        assert_eq!(banks.source_at(&path("c2999")).unwrap().uid, added);
    });
    open_source(&world.cx(), added).unwrap();
}

#[test]
fn an_unknown_edit_marks_everything() {
    let world = elden_ring();
    world.edit(|project| {
        TimeActEditor.mark_unsaved(project);
        Ok(())
    });
    assert_eq!(world.unsaved(), ["c0000", "c3000", "c3001", "aeg001_003"]);
    assert_eq!(world.save(SaveScope::All).failed, []);
    assert!(world.unsaved().is_empty());
}

#[test]
fn animations_are_sent_to_the_behavior_editor() {
    let world = elden_ring();
    let text = world.text();
    let why = |name: &str| {
        world.read(|project, banks| {
            why_not_register(project, banks.source(world_source(banks, name)).unwrap(), &text).unwrap()
        })
    };
    assert_eq!(why("c0000"), None);
    assert_eq!(why("c3001").unwrap(), "c3001 has no behbnd.");
    assert_eq!(why("aeg001_003").unwrap(), "Only a character's time acts have a behavior.");
    world.read(|_, banks| {
        let source = banks.source(world_source(banks, "c0000")).unwrap();
        let entry = &source.entries()[1];
        let animations = &entry.time_act.as_ref().unwrap().animations;
        let twice = [&animations[1], &animations[0], &animations[1]].map(|animation| &**animation);
        assert_eq!(registration(source, entry, twice).unwrap(), "behavior/register/c0000/33003001,33003000");
        assert_eq!(registration(source, entry, []), None);
    });
}
