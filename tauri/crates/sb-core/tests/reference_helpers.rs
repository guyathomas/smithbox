//! What values lead to, with a made-up project for Elden Ring, and which values are ids against the C# helpers
//! (`parity-app/Generators/CoreReferenceHelpers.cs`).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use sb_contract::*;
use sb_core::reference_helpers::*;
use sb_fields::{named_values, Field, Value};
use sb_project::project_model::{AliasType, ProjectModel};
use sb_project::vfs::english;
use sb_settings::Settings;
use serde_json::{json, Value as Json};

named_values! {
    pub Named: i32 as "Test.Named" {
        ZERO "Zero" = 0,
        HUNDRED "Hundred" = 100,
    }
}

/// Knows what the test tells it, for every link that leads somewhere.
#[derive(Default)]
struct Fake {
    answers: Mutex<Vec<(Link, Option<Resolved>)>>,
    asked: Mutex<Vec<(Link, i64)>>,
}

impl Resolver for Fake {
    fn resolve(&self, _: &Project, link: &Link, id: i64) -> Option<Resolved> {
        self.asked.lock().unwrap().push((link.clone(), id));
        let answers = self.answers.lock().unwrap();
        answers.iter().find(|(known, _)| known == link).and_then(|(_, answer)| answer.clone())
    }

    fn choices(&self, _: &Project, link: &Link, search: &str) -> Option<Result<Vec<PickChoice>>> {
        matches!(link, Link::Param { .. }).then(|| match search {
            "bad" => Err(AppError::invalid("a bad search")),
            search => Ok(vec![PickChoice {
                value: "100".to_owned(),
                label: format!("100: {search}"),
                help: "From NpcParam".to_owned(),
            }]),
        })
    }

    fn search(&self, _: &TaskContext, link: &Link, id: i32) -> Option<Result<Option<String>>> {
        matches!(link, Link::TalkScript { .. })
            .then(|| Ok((id == 5).then(|| "esd/select/m10_00_00_00.talkesdbnd/t5".to_owned())))
    }
}

struct Enums;

impl ProjectEnums for Enums {
    fn find(&self, _: &Project, key: &str) -> Option<ProjectEnum> {
        let option = |key: &str, name: &str, description: &str| EnumOption {
            key: key.to_owned(),
            name: name.to_owned(),
            description: description.to_owned(),
        };
        (key == "WEATHER").then(|| ProjectEnum {
            name: "Weather".to_owned(),
            options: vec![option("0", "Clear", ""), option("10", "Rain", "It is wet")],
        })
    }
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    fake: Arc<Fake>,
    descriptor: Descriptor,
}

fn load(project: &mut Project, descriptor: &Descriptor) -> Result<()> {
    let settings = project.shared.get::<Settings>();
    let (model, _) = ProjectModel::open(descriptor, &settings, &english(), |_| Ok(()))?;
    project.parts.insert(model);
    Ok(())
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn aliases(entries: &[(&str, &str, &str)]) -> Vec<u8> {
    let entry =
        |(id, name, description): &(&str, &str, &str)| json!({ "ID": id, "Name": name, "Description": description });
    serde_json::to_vec(&entries.iter().map(entry).collect::<Vec<_>>()).unwrap()
}

impl World {
    /// With or without the editors that have what values lead to.
    fn new(has_editors: bool) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("references-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let files = BTreeMap::from([
            (
                "project/.smithbox/Assets/Aliases/Particles.json",
                aliases(&[("100", "Flame", ""), ("101", "", ""), ("102", "Smoke", "Grey")]),
            ),
            ("project/.smithbox/Assets/Aliases/Sounds.json", aliases(&[("200", "Thunder", ""), ("0", "Silence", "")])),
            (
                "project/.smithbox/Assets/Aliases/Characters.json",
                aliases(&[("c0000", "Player", ""), ("c1000", "Demon", ""), ("c9999", "Without a file", "")]),
            ),
            (
                "project/.smithbox/Assets/Aliases/Animations.json",
                aliases(&[
                    ("a000_003000", "For all", ""),
                    ("a001_000020", "Other category", ""),
                    ("c2000_a000_003000", "Attack", ""),
                    ("c2000_a00_0010", "Short", ""),
                    ("c2041_a000_003001", "Own", "Its own"),
                    ("c2041_blend", "No number", ""),
                    ("c3000_a000_003000", "Of another one", ""),
                ]),
            ),
            ("project/chr/c1000.chrbnd.dcx", Vec::new()),
            ("project/chr/c9998.chrbnd.dcx", Vec::new()),
            ("project/chr/c9998_l.chrbnd.dcx", Vec::new()),
        ]);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        fs::create_dir_all(folder.join("game")).unwrap();

        let fake = Arc::new(Fake::default());
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        if has_editors {
            registry.service::<dyn Resolver>(fake.clone());
            registry.service::<dyn ProjectEnums>(Arc::new(Enums));
        }
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(|all| all.project.Project_Alias_Editor_Use_Base_Source = false);
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: ProjectType::ER,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let id = host.add_project(|project| load(project, &descriptor)).unwrap();
        Self { host, id, folder, fake, descriptor }
    }

    fn answer(&self, link: &Link, resolved: Resolved) {
        let mut answers = self.fake.answers.lock().unwrap();
        answers.retain(|(known, _)| known != link);
        answers.push((link.clone(), Some(resolved)));
    }

    fn show(&self, link: &Link, value: impl Into<Value>) -> Vec<String> {
        let value = value.into();
        let all = self.host.read_project(self.id, |project| Ok(decorations(project, link, &value))).unwrap();
        all.iter().map(short).collect()
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn choices(&self, link: &Link, search: &str, exact: bool) -> Vec<(String, String)> {
        let args = json!({ "link": link, "search": search, "exact": exact, "first": 0, "count": 9999 });
        let answer = self.call("references/choices", args).unwrap();
        let text = |choice: &Json, key: &str| choice[key].as_str().unwrap().to_owned();
        let choices = answer["choices"].as_array().unwrap().iter();
        choices.map(|choice| (text(choice, "value"), text(choice, "label"))).collect()
    }
}

/// A decoration in one line.
fn short(decoration: &Decoration) -> String {
    let tip = |tip: &Option<String>| if tip.is_some() { " (tip)" } else { "" };
    match decoration {
        Decoration::Label { text, active } => format!("label {text}{}", if *active { "" } else { " (off)" }),
        Decoration::Hint { text, tip: help } => format!("hint {text}{}", tip(help)),
        Decoration::Reference { text, tip: help, command, new_view } => {
            let new_view = new_view.as_ref().map(|command| format!(" | {command}")).unwrap_or_default();
            format!("to {text}{}: {}{new_view}", tip(help), command.as_deref().unwrap_or("nowhere"))
        }
        Decoration::Menu { label, tip: help, command } => {
            format!("menu {label}{}: {}", tip(help), command.as_deref().unwrap_or("nowhere"))
        }
        Decoration::Pick { label, .. } => format!("pick {label}"),
        Decoration::Search { label, id, .. } => format!("search {label}: {id}"),
        other => format!("{other:?}"),
    }
}

fn found(text: &str, command: &str) -> Found {
    Found { text: text.to_owned(), command: command.to_owned(), ..Found::default() }
}

fn param(name: &str, active: bool) -> ParamLink {
    ParamLink { param: name.to_owned(), offset: 0, active }
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("sb-core/reference_helpers", sb_core::reference_helpers::register);
}

#[test]
fn ids_are_those_of_the_reference() {
    let cases: Vec<Json> = serde_json::from_str(include_str!("fixtures/reference_helpers/ids.json")).unwrap();
    assert!(cases.len() > 90);
    for case in &cases {
        let text = case["Value"].as_str().unwrap();
        let value = match case["Type"].as_str().unwrap() {
            "Boolean" => Value::Bool(text == "True"),
            "SByte" => Value::I8(text.parse().unwrap()),
            "Byte" => Value::U8(text.parse().unwrap()),
            "Int16" => Value::I16(text.parse().unwrap()),
            "UInt16" => Value::U16(text.parse().unwrap()),
            "Int32" => Value::I32(text.parse().unwrap()),
            "UInt32" => Value::U32(text.parse().unwrap()),
            "Int64" => Value::I64(text.parse().unwrap()),
            "UInt64" => Value::U64(text.parse().unwrap()),
            "Single" => Value::F32(f32::from_bits(text.parse().unwrap())),
            "Double" => Value::F64(f64::from_bits(text.parse().unwrap())),
            "String" => Value::String(text.to_owned()),
            "Enum" => Named(text.parse().unwrap()).get(),
            other => panic!("{other}"),
        };
        let id = convert_to_i64(&value);
        let int = id.and_then(|id| i32::try_from(id).ok());
        let expected = |key: &str| case[key].as_i64().map(|id| id as i32);
        assert_eq!(int.filter(|id| *id > 0), expected("Effect"), "an effect: {case}");
        assert_eq!(int.filter(|id| *id > 0), expected("Script"), "a script: {case}");
        assert_eq!(int.filter(|id| *id >= 0), expected("Gimmick"), "a gimmick: {case}");
        assert_eq!(id.filter(|id| *id > 0).map(|id| id.to_string()).as_deref(), case["Sound"].as_str(), "{case}");
        assert_eq!(parse_i32(&value), expected("Row"), "a row: {case}");
    }
    assert_eq!((convert_to_i64(&Value::Null), parse_i32(&Value::Null)), (None, None));
}

#[test]
fn sound_letters_are_those_of_the_reference() {
    let games: BTreeMap<String, String> =
        serde_json::from_str(include_str!("fixtures/reference_helpers/sound_letters.json")).unwrap();
    assert_eq!(games.len(), 14);
    for (game, expected) in games {
        let game: ProjectType = if game == "Undefined" { ProjectType::Undefined } else { game.parse().unwrap() };
        let letters: String = (-1..39).map(|sound_type| sound_letter(game, sound_type).unwrap_or('.')).collect();
        assert_eq!(letters, expected, "{game}");
    }
    assert_eq!(sound_letter(ProjectType::ER, 1), Some('c'));
}

#[test]
fn rows_of_params() {
    let world = World::new(true);
    let link = Link::Param { params: vec![param("A", true), param("B", false), param("C", true), param("D", false)] };
    let names = ["label <A", "label C", "label !B (off)", "label !D> (off)"];
    // The project has none of them
    assert_eq!(world.show(&link, 100), [""; 0]);
    world.answer(&link, Resolved::Reading);
    assert_eq!(world.show(&link, 100), names);

    world.answer(
        &link,
        Resolved::Found(vec![
            Found { new_view: Some("param/select/new/A/100".to_owned()), ..found("Row +5", "param/select/-1/A/100") },
            found("Unnamed Row", "param/select/-1/C/100"),
        ]),
    );
    let expected = [
        "to Row +5: param/select/-1/A/100 | param/select/new/A/100",
        "to Unnamed Row: param/select/-1/C/100",
        "menu Go to Row +5: param/select/-1/A/100",
        "menu Go to Row +5 in new view: param/select/new/A/100",
        "menu Go to Unnamed Row: param/select/-1/C/100",
        "pick Search to find row...",
    ];
    assert_eq!(world.show(&link, 100)[4..], expected);
    let missing = ["to ---: nowhere", "pick Search to find row..."];
    assert_eq!(world.show(&link, 1.5f32)[4..], missing);
    world.answer(&link, Resolved::Found(Vec::new()));
    assert_eq!(world.show(&link, -1)[4..], missing);
    assert_eq!(world.fake.asked.lock().unwrap().last().unwrap().1, -1);
    world.answer(&link, Resolved::Broken("Damaged".to_owned()));
    assert_eq!(world.show(&link, 1)[4..], ["to --- (tip): nowhere", "menu Damaged: nowhere"]);
}

#[test]
fn effects() {
    let world = World::new(true);
    let link = Link::Effect;
    let pick = "pick Pick from the list...";
    // The project has no FX Editor
    assert_eq!(world.show(&link, 100), ["label Particles", "hint Flame", pick]);
    assert_eq!(world.show(&link, 102), ["label Particles", "hint Smoke", "hint Grey", pick]);
    for none in [0, -1] {
        assert_eq!(world.show(&link, none), ["label Particles", "hint None", pick]);
    }
    for unknown in [101, 5, -2] {
        assert_eq!(world.show(&link, unknown), ["label Particles", "hint Not Enumerated", pick]);
    }

    world.answer(&link, Resolved::Found(vec![found("f0000100", "fx/select/100")]));
    let menu = "menu Go to f0000100 in the FX Editor (tip): fx/select/100";
    assert_eq!(world.show(&link, 100), ["label Particles", "to Flame: fx/select/100", menu, pick]);
    assert_eq!(world.show(&link, 101)[1], "to f0000100: fx/select/100");
    let asked = world.fake.asked.lock().unwrap().len();
    assert_eq!(world.show(&link, 0), ["label Particles", "hint None", pick]);
    assert_eq!(world.show(&link, i64::from(i32::MAX) + 1)[1], "hint Not Enumerated");
    assert_eq!(world.fake.asked.lock().unwrap().len(), asked, "those aren't effects");

    world.answer(&link, Resolved::Found(Vec::new()));
    let missing = "menu f000000100: no sfx binder holds this effect: nowhere";
    assert_eq!(world.show(&link, 100), ["label Particles", "hint Flame", missing, pick]);
    // Not known yet: the FX Editor looks for it
    world.answer(&link, Resolved::Reading);
    let menu = "menu Go to f000000100 in the FX Editor (tip): fx/select/100";
    assert_eq!(world.show(&link, 100), ["label Particles", "to Flame: fx/select/100", menu, pick]);
}

#[test]
fn sounds() {
    let world = World::new(true);
    let link = Link::Sound { letter: None };
    let sound = |index: usize| Found {
        play: Some(format!("sound/event/main/{index}/play")),
        ..found(&format!("s{index}"), &format!("sound/event/main/{index}"))
    };
    let label = "label Sounds";
    let pick = "pick Pick from the list...";
    assert_eq!(world.show(&link, 200), [label, "hint Thunder", pick]);
    // 0 has a name here
    assert_eq!(world.show(&link, 0), [label, "hint Silence", pick]);

    world.answer(&link, Resolved::Found(vec![sound(1)]));
    let play = "menu Play s1 (tip): sound/event/main/1/play";
    let open = "menu Open s1 in Sound Editor (tip): sound/event/main/1";
    assert_eq!(world.show(&link, 200), [label, "to Thunder: sound/event/main/1", play, open, pick]);
    assert_eq!(world.show(&link, 5_000_000_000i64)[1], "to s1: sound/event/main/1");

    world.answer(&link, Resolved::Found((0..11).map(sound).collect()));
    let many = world.show(&link, 7);
    assert_eq!(many[1], "to 7: sound/find/7");
    assert_eq!(many.len(), 2 + 16 + 2);
    assert_eq!(many[18], "menu 3 more: show all in Search: sound/find/7");

    for (state, text) in [
        (Resolved::Reading, "menu Sound Editor: indexing the sound banks...: nowhere"),
        (Resolved::Failed, "menu Sound Editor: couldn't index the sound banks.: nowhere"),
        (Resolved::Found(Vec::new()), "menu No sound event for 200: nowhere"),
    ] {
        let first = if state == Resolved::Reading { "to Thunder: sound/find/200" } else { "hint Thunder" };
        world.answer(&link, state);
        assert_eq!(world.show(&link, 200), [label, first, text, pick]);
    }

    // A type without such a sound tries them all
    let typed = Link::Sound { letter: Some("c".to_owned()) };
    world.answer(&typed, Resolved::Found(Vec::new()));
    world.answer(&link, Resolved::Found(vec![sound(2)]));
    assert_eq!(world.show(&typed, 200)[1], "to Thunder: sound/event/main/2");
    world.answer(&typed, Resolved::Found(vec![sound(3)]));
    assert_eq!(world.show(&typed, 200)[1], "to Thunder: sound/event/main/3");
}

#[test]
fn talk_scripts() {
    let world = World::new(true);
    let link = Link::TalkScript { map: Some("m10_00_00_00".to_owned()) };
    assert_eq!(world.show(&link, 5), [""; 0]);
    let command = "esd/select/m10_00_00_00.talkesdbnd/t5";
    world.answer(&link, Resolved::Found(vec![found("m10_00_00_00 / t5: Grace", command)]));
    let expected = [
        "label <Talk Script>".to_owned(),
        format!("to m10_00_00_00 / t5: Grace: {command}"),
        format!("menu Go to m10_00_00_00 / t5: Grace in the ESD Editor (tip): {command}"),
    ];
    assert_eq!(world.show(&link, 5), expected);
    for none in [0, -1] {
        assert_eq!(world.show(&link, none), [""; 0]);
    }

    world.answer(&link, Resolved::Unread);
    let expected = [
        "label <Talk Script>",
        "to --- (tip): nowhere",
        "menu t5: not found in the talk scripts read so far: nowhere",
        "search Search every talk script: 5",
    ];
    assert_eq!(world.show(&link, 5), expected);
    world.answer(&link, Resolved::Found(Vec::new()));
    let missing = "menu t5: no talk script holds this: nowhere";
    assert_eq!(world.show(&link, 5), ["label <Talk Script>", "to --- (tip): nowhere", missing]);

    // Row 0 is one like any other
    world.answer(&Link::MapGimmick, Resolved::Broken("MapGimmickParam has no row 0".to_owned()));
    let missing = "menu MapGimmickParam has no row 0: nowhere";
    assert_eq!(world.show(&Link::MapGimmick, 0), ["label <Talk Script>", "to --- (tip): nowhere", missing]);
    assert_eq!(world.show(&Link::MapGimmick, -1), [""; 0]);
    // 12 is a row and not the script t12
    for state in [Resolved::Reading, Resolved::Failed, Resolved::Found(Vec::new())] {
        world.answer(&Link::MapGimmick, state);
        assert_eq!(world.show(&Link::MapGimmick, 12), ["label <Talk Script>", "to ---: nowhere"]);
    }
}

#[test]
fn aliases_and_enums() {
    let world = World::new(true);
    let characters = Link::Alias { aliases: AliasType::Characters };
    let pick = "pick Pick from the list...";
    assert_eq!(world.show(&characters, 1000), ["label Characters", "hint Demon", pick]);
    assert_eq!(world.show(&characters, 0), ["label Characters", "hint Player", pick]);
    assert_eq!(world.show(&characters, -1), ["label Characters", "hint None", pick]);
    // There is no list
    assert_eq!(world.show(&Link::Alias { aliases: AliasType::Movies }, 1), [""; 0]);

    let weather = Link::Enum { name: "WEATHER".to_owned() };
    assert_eq!(world.show(&weather, 0u8), ["label Weather", "hint Clear", pick]);
    assert_eq!(world.show(&weather, 10i16), ["label Weather", "hint Rain (tip)", pick]);
    assert_eq!(world.show(&weather, 3), ["label Weather", pick]);
    let other = Link::Enum { name: "OTHER".to_owned() };
    assert_eq!(world.show(&other, 3), [""; 0]);
    assert_eq!(world.choices(&other, "", false), []);

    let without = World::new(false);
    assert_eq!(without.show(&weather, 0), [""; 0]);
    assert_eq!(without.show(&Link::Effect, 100), ["label Particles", "hint Flame", pick]);
    assert_eq!(without.show(&Link::param("NpcParam"), 100), [""; 0]);

    // Without aliases there are still the files to pick from
    fs::remove_file(world.folder.join("project/.smithbox/Assets/Aliases/Characters.json")).unwrap();
    world.host.edit_project(world.id, |project| load(project, &world.descriptor)).unwrap();
    assert_eq!(world.show(&characters, 1000), ["label Characters", "hint Not Enumerated", pick]);
    assert_eq!(world.choices(&characters, "c1000", false), [("1000".to_owned(), "1000: ".to_owned())]);
}

#[test]
fn animations() {
    let world = World::new(true);
    let link = |character: &str, is_short| Link::Animation { character: Some(character.to_owned()), is_short };
    let name = |link: &Link, value: i32| world.show(link, value)[1].clone();
    // c2041 plays those of c2040, then those of c2000
    let own = link("c2041", false);
    assert_eq!(name(&own, 3000), "hint Attack");
    let label = "label Animations";
    assert_eq!(world.show(&own, 3001), [label, "hint Own", "hint Its own", "pick Pick from the list..."]);
    assert_eq!(name(&link("c5000", false), 3000), "hint For all");
    assert_eq!(name(&Link::Animation { character: None, is_short: false }, 1_000_020), "hint Other category");
    assert_eq!((name(&own, -1), name(&own, 5)), ("hint None".to_owned(), "hint Not Enumerated".to_owned()));
    assert_eq!((name(&link("c2000", true), 10), name(&own, 10)), ("hint Short".into(), "hint Not Enumerated".into()));

    let labels: Vec<_> = world.choices(&own, "", false).into_iter().map(|(_, label)| label).collect();
    assert_eq!(labels, ["3001: Own", "10: Short", "3000: Attack", "1000020: Other category"]);
    assert_eq!(world.choices(&own, "300", false).len(), 2);
}

#[test]
fn values_to_pick() {
    let world = World::new(true);
    let texts = |pairs: &[(&str, &str)]| -> Vec<_> {
        pairs.iter().map(|(value, label)| (value.to_string(), label.to_string())).collect()
    };
    let effects = |search: &str, exact| world.choices(&Link::Effect, search, exact);
    assert_eq!(effects("", false), texts(&[("100", "100: Flame"), ("101", "101: "), ("102", "102: Smoke")]));
    assert_eq!(effects("smo|flame", false), texts(&[("100", "100: Flame"), ("102", "102: Smoke")]));
    assert_eq!(effects("10", true), []);
    assert_eq!(effects("101", true), texts(&[("101", "101: ")]));

    // Those that have a file, with their alias if there is one
    let characters = Link::Alias { aliases: AliasType::Characters };
    let own = [("1000", "1000: Demon"), ("9998", "9998: ")];
    let files = world.choices(&characters, "", false);
    assert_eq!(files.iter().filter(|(value, _)| value == "1000" || value == "9998").count(), 2);
    assert_eq!(world.choices(&characters, "c1000|c9998", false), texts(&own));
    assert_eq!(world.choices(&characters, "c9999|c9998_l", false), []);

    let weather = Link::Enum { name: "WEATHER".to_owned() };
    assert_eq!(world.choices(&weather, "rain", false), texts(&[("10", "10: Rain")]));
    // A part of them
    let args = json!({ "link": weather, "search": "", "exact": false, "first": 1, "count": 5 });
    let expected = json!({ "choices": [{ "value": "10", "label": "10: Rain", "help": "It is wet" }], "count": 2 });
    assert_eq!(world.call("references/choices", args).unwrap(), expected);

    // Rows only come with a search
    let rows = Link::param("NpcParam");
    assert_eq!(world.choices(&rows, "", false), []);
    assert_eq!(world.choices(&rows, "dog", false), texts(&[("100", "100: dog")]));
    let args = json!({ "link": rows, "search": "bad", "exact": false, "first": 0, "count": 5 });
    let bad = world.call("references/choices", args);
    assert_eq!(bad.unwrap_err().message, "a bad search");
    assert_eq!(World::new(false).choices(&rows, "dog", false), []);
}

#[test]
fn searching_everything() {
    let world = World::new(true);
    let search = |world: &World, link: Link, id: i32| {
        let task = world.call("references/search", json!({ "link": link, "id": id })).unwrap();
        let id = TaskId(task.as_u64().unwrap() as u32);
        let answer = world.host.shared.tasks().wait(id).unwrap();
        answer.into_json().map(|text| serde_json::from_str::<Json>(&text).unwrap())
    };
    let link = Link::TalkScript { map: None };
    assert_eq!(search(&world, link.clone(), 5).unwrap(), "esd/select/m10_00_00_00.talkesdbnd/t5");
    assert_eq!(search(&world, link, 6).unwrap(), Json::Null);
}

#[test]
fn settings_of_the_param_editor_count_everywhere() {
    let world = World::new(true);
    let count = |link: &Link| {
        let add = |project: &Project| {
            let mut row = PropertyRow::new("Field", Widget::Number { step: None }, "10");
            sb_core::reference_helpers::add(project, &mut row, link, &Value::I32(10));
            Ok(row.decorations.len())
        };
        world.host.read_project(world.id, add).unwrap()
    };
    let (rows, options) = (Link::param("NpcParam"), Link::Enum { name: "WEATHER".to_owned() });
    world.answer(&rows, Resolved::Reading);
    assert_eq!((count(&rows), count(&options), count(&Link::Effect)), (1, 3, 3));
    world.host.shared.update::<Settings, _>(|all| {
        all.param_editor.ParamEditor_Field_List_Display_References = false;
        all.param_editor.ParamEditor_Field_List_Display_Enums = false;
    });
    assert_eq!((count(&rows), count(&options), count(&Link::Effect)), (0, 0, 3));
}
