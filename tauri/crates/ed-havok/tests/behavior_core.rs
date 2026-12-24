//! Compared with what the C# app reads from the same behavior files (tauri/parity-app, HavokBehaviorFiles).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ed_havok::behavior_core::{is_modifier, Behavior, Copier, EventUseKind, Symbols};
use ed_havok::doc_model::{class_of, Draft, HavokMeta, IndexRole, Order, Place, Walk};
use sb_contract::Shared;
use sb_havok::{profile, HavokDocument, HavokProfile};
use sb_settings::{Assets, Localization};
use serde::Deserialize;

const GAMES: [(&str, &HavokProfile); 3] = [("er", &profile::ER), ("ds3", &profile::DS3), ("sdt", &profile::SDT)];

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/behavior").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn hash_of(data: &[u8]) -> String {
    let hash = data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619));
    format!("{hash:08x}")
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Answers {
    lists: Vec<String>,
    names: Vec<Option<Vec<String>>>,
    objects: Vec<String>,
    bindings: Vec<String>,
    paths: Vec<String>,
    bound_to: Vec<String>,
    variables: Vec<String>,
    events: Vec<Vec<String>>,
    copies: Vec<String>,
}

/// A file with what C# says about it. Objects have the numbers that the fixtures call them by.
struct File {
    name: String,
    document: HavokDocument,
    symbols: Symbols,
    answers: Answers,
    objects: Vec<Place>,
    numbers: HashMap<Place, usize>,
}

impl File {
    fn all() -> impl Iterator<Item = Self> {
        GAMES
            .into_iter()
            .flat_map(|(game, profile)| ["", "_odd"].map(|kind| Self::read(format!("{game}{kind}"), profile)))
    }

    fn read(name: String, profile: &'static HavokProfile) -> Self {
        let document = HavokDocument::read(&fixture(&format!("{name}.hkx")), profile, None).unwrap();
        let objects: Vec<_> = Walk::new(&document, document.root, Order::Shown).map(|found| found.0).collect();
        Self {
            symbols: Symbols::new(&document).expect("a behavior file"),
            answers: serde_json::from_slice(&fixture(&format!("{name}.json"))).unwrap(),
            numbers: objects.iter().cloned().zip(0..).collect(),
            name,
            document,
            objects,
        }
    }

    fn behavior(&self) -> Behavior<'_> {
        Behavior::new(&self.document, &self.symbols)
    }

    fn number(&self, place: Option<&Place>) -> String {
        place.map_or_else(|| "-".to_owned(), |place| self.numbers[place].to_string())
    }

    fn list<'a>(&self, places: impl IntoIterator<Item = &'a Place>) -> String {
        places.into_iter().map(|place| self.number(Some(place))).collect::<Vec<_>>().join(",")
    }

    fn maybe(&self, places: &[Option<Place>]) -> String {
        places.iter().map(|place| self.number(place.as_ref())).collect::<Vec<_>>().join(",")
    }
}

fn localization() -> Arc<Localization> {
    let shared = Shared::default();
    let folder = std::env::temp_dir().join(format!("smithbox-behavior-core-{}", std::process::id()));
    sb_settings::load_from(&shared, &folder);
    shared.get::<Localization>()
}

#[test]
fn names_and_lists() {
    for file in File::all() {
        let (behavior, symbols) = (file.behavior(), &file.symbols);
        let data = [Some(symbols.string_data.clone()), symbols.graph_data.clone()];
        let lists = [
            file.maybe(&data),
            file.list(&symbols.binding_sets),
            file.list(&symbols.selectors),
            file.list(&symbols.clips),
            file.list(&symbols.modifiers),
            file.list(&symbols.graphs),
        ];
        assert_eq!(lists[..], file.answers.lists, "{}", file.name);

        let roles = [
            None,
            Some(IndexRole::Event),
            Some(IndexRole::Variable),
            Some(IndexRole::CharacterProperty),
            Some(IndexRole::State),
            Some(IndexRole::Animation),
        ];
        for (role, expected) in roles.into_iter().zip(&file.answers.names) {
            let names = role.and_then(|role| behavior.names(role)).map(|names| {
                let line = |index| {
                    let name = names.get(index);
                    let of = |copy| name.and_then(|name| names.index_of(name, copy)).unwrap_or(-1).to_string();
                    let copies = [0, 1, 2, 3].map(of).join(",");
                    format!("{}|{}|{copies}", name.unwrap_or("null"), names.occurrence_of(index))
                };
                (-1..=names.len() as i32).map(line).collect::<Vec<_>>()
            });
            assert_eq!(names, *expected, "{} {role:?}", file.name);
        }
    }
}

#[test]
fn outline_and_states() {
    for file in File::all() {
        let behavior = file.behavior();
        assert_eq!(file.objects.len(), file.symbols.objects().len(), "{}", file.name);
        for (object, expected) in file.objects.iter().zip(&file.answers.objects) {
            assert!(file.symbols.contains(object));
            let is_node = behavior.is_outline_node(object);
            let record = behavior.record(object).unwrap();
            let states = if &*class_of(record.ty()).name == "hkbStateMachine" {
                let states = behavior.state_names(object).map(|(id, name)| format!("{id}={name}")).collect::<Vec<_>>();
                let names = (-1..7).map(|id| behavior.state_name(object, id).unwrap_or("-")).collect::<Vec<_>>();
                let found = (-1..7).map(|id| behavior.state(object, id)).collect::<Vec<_>>();
                format!("{};{};{}", states.join(","), names.join(","), file.maybe(&found))
            } else {
                String::new()
            };
            let (children, path, label) = if is_node {
                let mut path = behavior.outline_path(object);
                path.sort_by_key(|place| file.numbers[place]);
                let children = behavior.outline_children(object);
                (file.list(&children), file.list(&path), behavior.outline_label(object))
            } else {
                ("-".to_owned(), "-".to_owned(), String::new())
            };
            let found = [
                file.list(file.symbols.parents(object)),
                file.number(behavior.owning_state_machine(object).as_ref()),
                file.number(behavior.owning_state(object)),
                file.number(behavior.outline_node(object).as_ref()),
                children,
                path,
                behavior.outline_tag(object).to_owned(),
                label,
                behavior.label(object),
                states,
            ];
            assert_eq!(found.join("|"), *expected, "{} {}", file.name, file.numbers[object]);
            assert_eq!(is_modifier(record), file.symbols.modifiers.contains(object));
        }
    }
}

#[test]
fn bindings_of_fields_and_variables() {
    let localization = localization();
    for file in File::all() {
        let behavior = file.behavior();
        let mut found = Vec::new();
        for object in &file.objects {
            let class = class_of(behavior.record(object).unwrap().ty());
            for field in class.fields.iter().map(|field| &class.ty.fields()[*field].name) {
                for index in [None, Some(0), Some(1), Some(2), Some(3)] {
                    if let Some(binding) = behavior.find_binding(object, field, index) {
                        let index = index.map_or(-1, |index| index as i32);
                        found.push(format!("{}.m_{field}:{index} {}", file.numbers[object], file.numbers[&binding]));
                    }
                }
            }
        }
        assert_eq!(found, file.answers.bindings, "{}", file.name);

        for expected in &file.answers.paths {
            let (object, path) = expected.split_once(' ').unwrap();
            let (path, expected) = path.split_once('|').unwrap();
            let problem = behavior.check_path(&file.objects[object.parse::<usize>().unwrap()], path).err();
            let problem = problem.map_or_else(|| "ok".to_owned(), |problem| problem.text(&localization));
            assert_eq!(problem, expected, "{} {object} {path}", file.name);
        }

        let variables = (-1..14).flat_map(|index| [(index, false), (index, true)]);
        for ((index, is_character_property), expected) in variables.zip(&file.answers.bound_to) {
            let found = behavior.bindings_to(index, is_character_property);
            let found = found.iter().map(|(object, binding)| file.list([object, binding]).replace(',', ":"));
            assert_eq!(found.collect::<Vec<_>>().join(" "), *expected, "{} {index}", file.name);
        }
        for (index, expected) in (-1..14).zip(&file.answers.variables) {
            let found =
                [behavior.variable_info(index), behavior.variable_bounds(index), behavior.variable_value(index)];
            assert_eq!(file.maybe(&found), *expected, "{} {index}", file.name);
        }
    }
}

#[test]
fn uses_of_events() {
    let (meta, _) = HavokMeta::load(&Assets::path("HAVOK"));
    for file in File::all() {
        let behavior = file.behavior();
        let uses = behavior.event_uses(&meta);
        assert_eq!(uses.len(), file.answers.events.len(), "{}", file.name);
        for (index, (uses, expected)) in uses.into_iter().zip(&file.answers.events).enumerate() {
            let mut uses: Vec<_> = uses
                .into_iter()
                .map(|event| {
                    let kind = match event.kind {
                        EventUseKind::StateMachine => "StateMachineField".to_owned(),
                        kind => format!("{kind:?}"),
                    };
                    let record = behavior.record(&event.owner).unwrap();
                    let field = class_of(record.ty()).field_name(event.field).to_owned();
                    let states = file.maybe(&[event.machine.clone(), event.from.clone()]);
                    let number = file.numbers[&event.owner];
                    let text = behavior.describe_event_use(&event);
                    let line = format!("{number}.{field} {kind} {states} {} {text}", event.to);
                    (number, field, line)
                })
                .collect();
            uses.sort();
            let found: Vec<_> = uses.into_iter().map(|(_, _, line)| line).collect();
            assert_eq!(found, *expected, "{} {index}", file.name);
        }
    }
}

#[test]
fn copies_of_objects() {
    for file in File::all() {
        let behavior = file.behavior();
        for expected in &file.answers.copies {
            let [number, mode, hash] = expected.split(' ').collect::<Vec<_>>()[..] else { panic!("{expected}") };
            let original = &file.objects[number.parse::<usize>().unwrap()];
            let selectors = file.symbols.selectors.iter().filter_map(Place::as_object);
            let mut copier = match mode {
                "other" => Copier::to_other_file(&file.document, |_| None),
                "selectors" => Copier::new(behavior, true).always(selectors),
                _ => Copier::new(behavior, mode == "shared"),
            };
            let mut draft = Draft::new(&file.document);
            let copy = copier.copy(&mut draft, original).unwrap();
            if let Some((list, _)) = original.split_last() {
                draft.push(&list, copy).unwrap();
            } else {
                let list = Place::from(file.document.root).field(&file.document, "namedVariants").unwrap();
                let mut variant = list.item(0).record(&file.document).unwrap().clone();
                variant.set("variant", copy).unwrap();
                draft.push(&list, variant).unwrap();
            }
            let mut document = file.document.clone();
            draft.finish().unwrap().apply_to(&mut document).unwrap();
            assert_eq!(hash_of(&document.write().unwrap()), hash, "{} {number} {mode}", file.name);
        }
    }
}
