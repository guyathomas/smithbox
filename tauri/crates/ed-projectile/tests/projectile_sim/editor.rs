//! What the editor shows of a small project of Elden Ring, through its commands.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ed_param::bank::{unload, ParamBanks, ParamEditor};
use ed_param::edit_core::{DeleteRows, FieldEdit, ParamField, SetFields, HISTORY};
use ed_projectile::projectile_sim::*;
use sb_contract::event::ViewChanged;
use sb_contract::*;
use sb_edit::Edit;
use sb_params::Value;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::settings::{CastOrientation, ImpactSurface, TargetMotion};
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::{json, Value as Json};

use super::words::fixture;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    /// In base 64.
    regulation: String,
    shown: Vec<String>,
    spells: String,
    steps: Vec<Step>,
    damage: Vec<DamageText>,
    /// Of a motion, an orientation and a surface, from the value -1.
    names: Vec<[String; 3]>,
    /// Of the generations from 0 to 7, the target, its reach, damage and the wall.
    colors: Vec<[f32; 4]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    step: Vec<Json>,
    state: State,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct State {
    param: Option<String>,
    id: Option<i32>,
    label: Option<String>,
    playing: bool,
    time: f32,
    spell_bullets: Vec<Bullet>,
    has_result: bool,
    duration: f32,
    tracks: Vec<Track>,
    warnings: u32,
    ignored: u32,
    damage: usize,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Bullet {
    label: String,
    enabled: bool,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Track {
    label: String,
    description: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DamageText {
    game: String,
    flat: [f32; 6],
    correction: [f32; 6],
    text: String,
}

fn csharp() -> Fixture {
    serde_json::from_slice(&fixture("editor.json")).unwrap()
}

fn decode(text: &str) -> Vec<u8> {
    let digit =
        |c: u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|d| *d == c);
    let digits: Vec<_> = text.bytes().filter_map(digit).collect();
    let group = |four: &[usize]| {
        let bits = four.iter().enumerate().fold(0, |bits, (at, digit)| bits | digit << (18 - at * 6));
        (0..four.len() - 1).map(move |at| (bits >> (16 - at * 8)) as u8).collect::<Vec<_>>()
    };
    digits.chunks(4).flat_map(group).collect()
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    /// The changes of the editor's view.
    changes: Arc<Mutex<usize>>,
}

impl World {
    /// The project before any editor is loaded.
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("projectile-sim-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let regulation = decode(&csharp().regulation);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
            fs::write(folder.join(part).join("regulation.bin"), &regulation).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_param::register(&mut registry);
        ed_projectile::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let changes = Arc::new(Mutex::new(0));
        let counter = changes.clone();
        host.subscribe(Arc::new(move |event: &Event| {
            if matches!(event, Event::ViewChanged(ViewChanged { editor, .. }) if editor == "projectile") {
                *counter.lock().unwrap() += 1;
            }
        }));
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: ProjectType::ER,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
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
        Self { host, id, folder, changes }
    }

    fn loaded() -> Self {
        let world = Self::new();
        // In the order that asks most of it
        ProjectileEditor.load(&world.task()).unwrap();
        ParamEditor.load(&world.task()).unwrap();
        world
    }

    fn task(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn read<T>(&self, read: impl FnOnce(&Project) -> Result<T>) -> T {
        self.host.read_project(self.id, read).unwrap()
    }

    fn edit<T>(&self, edit: impl FnOnce(&mut Project) -> Result<T>) -> T {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn row(&self, param: &str, id: i32) -> Option<u32> {
        self.read(|project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            Ok(doc.rows_with_id(id).next().map(|index| doc.row_uid(index)))
        })
    }

    fn navigate(&self, command: &[&str]) -> Result<()> {
        self.host.edit_project(self.id, |project| ProjectileEditor.navigate(project, command))
    }

    fn act(&self, action: impl FnOnce(&Project) -> Result<Box<dyn Action>>) {
        self.edit(|project| {
            let action = action(project)?;
            project.execute(HISTORY, action).map(drop)
        });
    }

    fn set_field(&self, param: &str, row: u32, field: &str, value: &Json) {
        self.act(|project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            let field = ParamField::of(doc.param(), field).unwrap();
            let value = match (field.value(doc.param(), doc.index(row).unwrap())?, value) {
                (Value::Text(_), value) => Value::Text(value.as_str().unwrap().to_owned()),
                (Value::F32(_), value) => Value::F32(value.as_f64().unwrap() as f32),
                (Value::U16(_), value) => Value::U16(value.as_u64().unwrap() as u16),
                (old, _) => panic!("{old:?}"),
            };
            Ok(Box::new(SetFields::new(project, vec![FieldEdit { row, field, value }])?.unwrap()))
        });
    }

    /// Puts another row with the same ID and data in the place of one, as when the params are read again.
    fn replace(&self, param: &str, old: u32, new: Option<u32>) -> u32 {
        self.edit(|project| {
            let new = new.unwrap_or_else(|| project.new_id());
            let banks = project.parts.get_mut::<ParamBanks>()?;
            let doc = banks.primary.get(param).unwrap().id;
            let mut edit = banks.edit(doc)?;
            let (index, _, row) = edit.remove(&[old])?.remove(0);
            edit.insert(vec![(index, new, row)])?;
            Ok(new)
        })
    }

    fn set(&self, name: &str, value: &Json) {
        self.host.shared.update::<Settings, _>(|settings| {
            let settings = &mut settings.projectile_editor;
            let is_on = value.as_bool().unwrap_or_default();
            match name {
                "ProjectileEditor_Loop" => settings.ProjectileEditor_Loop = is_on,
                "ProjectileEditor_SimulateTarget" => settings.ProjectileEditor_SimulateTarget = is_on,
                "ProjectileEditor_UseEnemyAttacks" => settings.ProjectileEditor_UseEnemyAttacks = is_on,
                "ProjectileEditor_SimulateWall" => settings.ProjectileEditor_SimulateWall = is_on,
                "ProjectileEditor_Auto_Play_On_Select" => settings.ProjectileEditor_Auto_Play_On_Select = is_on,
                "ProjectileEditor_Display_Trails" => settings.ProjectileEditor_Display_Trails = is_on,
                "ProjectileEditor_Speed" => settings.ProjectileEditor_Speed = value.as_f64().unwrap() as f32,
                "ProjectileEditor_Seed" => settings.ProjectileEditor_Seed = value.as_i64().unwrap() as i32,
                _ => panic!("{name}"),
            }
        });
    }

    fn shown(&self) -> Json {
        self.call("projectile/shown", Json::Null).unwrap()
    }

    fn state(&self) -> State {
        let shown = self.shown();
        let text = |value: &Json| value.as_str().map(str::to_owned);
        let playback = self.read(|project| project.parts.get::<Simulator>()?.shown(project));
        let result = playback.result.as_deref();
        State {
            param: text(&shown["row"]["param"]),
            id: shown["row"]["id"].as_i64().map(|id| id as i32),
            label: text(&shown["row"]["label"]),
            playing: shown["playing"].as_bool().unwrap(),
            time: shown["time"].as_f64().unwrap() as f32,
            spell_bullets: shown["spellBullets"]
                .as_array()
                .unwrap()
                .iter()
                .map(|bullet| Bullet {
                    label: text(&bullet["label"]).unwrap(),
                    enabled: bullet["enabled"].as_bool().unwrap(),
                })
                .collect(),
            has_result: result.is_some(),
            duration: shown["duration"].as_f64().unwrap() as f32,
            tracks: shown["tracks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|track| Track {
                    label: text(&track["label"]).unwrap(),
                    description: text(&track["description"]).unwrap(),
                })
                .collect(),
            warnings: result.map_or(0, |result| result.warnings.0),
            ignored: result.map_or(0, |result| result.ignored.0),
            damage: result.map_or(0, |result| result.damage.len()),
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn selection_playback_and_edits_as_in_csharp() {
    let world = World::loaded();
    let mut replaced = None;
    for (index, Step { step, state: mut expected }) in csharp().steps.into_iter().enumerate() {
        let name = step[0].as_str().unwrap();
        let param = step.get(1).and_then(Json::as_str).unwrap_or_default();
        let id = || step[2].as_i64().unwrap() as i32;
        let simulate = |run: fn(&Simulator, &Project) -> Result<()>| {
            world.read(|project| run(project.parts.get::<Simulator>()?, project));
        };
        match name {
            "select" => {
                let result = world.navigate(&["select", param, &id().to_string()]);
                match id() {
                    999 => {
                        let error = result.unwrap_err();
                        assert_eq!(error.code, ErrorCode::NotFound);
                        assert_eq!(
                            error.message,
                            "Projectile Editor: Bullet has no row 999, or isn't a bullet or spell param."
                        );
                    }
                    _ => result.unwrap(),
                }
            }
            "advance" => {
                let seconds = step[1].as_f64().unwrap() as f32;
                world.read(|project| project.parts.get::<Simulator>()?.advance(project, seconds));
            }
            "toggle" => drop(world.call("projectile/play", json!({ "kind": "Toggle" })).unwrap()),
            "stop" => simulate(Simulator::stop),
            "seek" => drop(world.call("projectile/play", json!({ "kind": "Seek", "time": step[1] })).unwrap()),
            "enable" => {
                let args = json!({ "bullet": step[1], "enabled": step[2] });
                world.call("projectile/spell-bullet", args).unwrap();
            }
            "set" => world.set(param, &step[2]),
            "edit" => {
                world.set_field(param, world.row(param, id()).unwrap(), step[3].as_str().unwrap(), &step[4]);
            }
            "delete" => {
                let row = world.row(param, id()).unwrap();
                world.act(|project| {
                    let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap().id;
                    Ok(Box::new(DeleteRows::new(project, doc, vec![row], None)))
                });
            }
            "replace" => {
                let old = world.row(param, id()).unwrap();
                replaced = Some((param.to_owned(), world.replace(param, old, None), old));
            }
            "undo" => match replaced.take() {
                Some((param, new, old)) => drop(world.replace(&param, new, Some(old))),
                None => world.edit(|project| project.undo(HISTORY).map(drop)),
            },
            _ => panic!("{name}"),
        }

        // C# writes the parentheses also around an empty text
        for bullet in &mut expected.spell_bullets {
            bullet.label = bullet.label.trim_end_matches(" ()").to_owned();
        }
        let mut actual = world.state();
        // Without a target C# leaves out what it means to say
        if actual.ignored & expected.ignored == expected.ignored {
            actual.ignored = expected.ignored;
        }
        assert!(close(actual.time, expected.time) && close(actual.duration, expected.duration), "step {index}");
        (actual.time, actual.duration) = (expected.time, expected.duration);
        assert_eq!(actual, expected, "step {index}: {step:?}");
    }
}

#[test]
fn texts_and_colours_as_in_csharp() {
    let csharp = csharp();
    let world = World::loaded();
    let words = world.host.shared.get::<Localization>();
    let damage = |[physical, magic, fire, lightning, dark, stamina]: [f32; 6]| AttackDamage {
        physical,
        magic,
        fire,
        lightning,
        dark,
        stamina,
    };
    for DamageText { game, flat, correction, text } in csharp.damage {
        let game = match &*game {
            "ER" => ProjectType::ER,
            "NR" => ProjectType::NR,
            _ => ProjectType::DS3,
        };
        assert_eq!(format::damage_text(damage(flat), damage(correction), game, &words), text);
    }
    for (value, names) in (-1..).zip(csharp.names) {
        let motion = format::motion_name(TargetMotion(value), &words);
        let orientation = format::orientation_name(CastOrientation(value), &words);
        assert_eq!(names, [motion, orientation, format::surface_name(ImpactSurface(value), &words)]);
    }
    let others = [format::TARGET_COLOR, format::REACH_COLOR, format::DAMAGE_COLOR, format::WALL_COLOR];
    let colors: Vec<_> = (0..8).map(format::color).chain(others).map(|c| [c.x, c.y, c.z, c.w]).collect();
    assert_eq!(colors, csharp.colors);
    let params = world.call("projectile/params", Json::Null).unwrap();
    let names: Vec<_> = params.as_array().unwrap().iter().map(|param| param["name"].as_str().unwrap()).collect();
    assert_eq!(names, csharp.shown);
    assert_eq!(params[2]["isSpells"], true);
    let spells = world.read(|project| Ok(ProjectileParams::of(project)?.spells().map(|doc| doc.name.clone())));
    assert_eq!(spells, Some(csharp.spells));
}

#[test]
fn what_the_page_is_told() {
    let world = World::loaded();
    let empty = world.shown();
    assert_eq!((&empty["row"], &empty["tracks"]), (&Json::Null, &json!([])));
    assert_eq!(empty["problem"], "Select a row in the Bullets window to simulate it.");

    let row = world.row("Bullet", 300).unwrap();
    world.call("projectile/select", json!({ "row": row })).unwrap();
    let shown = world.shown();
    assert_eq!((&shown["row"]["row"], &shown["row"]["isSpell"]), (&json!(row), &json!(false)));
    assert_eq!(shown["problem"], Json::Null);
    let setup =
        json!({ "fixedEmitRadius": false, "emitterDuration": true, "distanceScale": true, "distanceUpEffect": true });
    assert_eq!(shown["setup"], setup);
    let notes: Vec<_> = shown["notes"].as_array().unwrap().iter().map(|note| note.as_str().unwrap()).collect();
    assert_eq!(notes.len(), 3, "{notes:#?}");
    assert!(notes.iter().all(|note| !note.starts_with("PROJECTILE_") && !note.contains('{')), "{notes:#?}");
    let track = &shown["tracks"][0];
    assert_eq!((&track["row"], &track["color"]), (&json!(row), &json!([1.0, 0.75, 0.25])));

    // The bullets of a spell are in another param, and any of these can change what is shown
    world.navigate(&["select", "Magic", "10"]).unwrap();
    let shown = world.shown();
    assert_eq!(shown["docs"].as_array().unwrap().len(), 4);
    assert_eq!(shown["tracks"][0]["row"], json!(world.row("Bullet", 100).unwrap()));
    world.navigate(&["select", "Magic", "30"]).unwrap();
    let problem = world.shown()["problem"].clone();
    assert!(problem.is_string() && !problem.as_str().unwrap().starts_with("PROJECTILE_"), "{problem}");

    // Rows of other params, and what isn't a link
    let attack = world.row("AtkParam_Pc", 1000).unwrap();
    assert_eq!(world.call("projectile/select", json!({ "row": attack })).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.navigate(&["select", "AtkParam_Pc", "1000"]).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.navigate(&["select", "Bullet"]).unwrap_err().code, ErrorCode::Unsupported);

    world.call("projectile/select", json!({ "row": null })).unwrap();
    assert_eq!(world.shown()["row"], Json::Null);
}

#[test]
fn events_tell_of_a_selection_and_of_the_end_of_playback() {
    let world = World::loaded();
    world.set("ProjectileEditor_Loop", &json!(false));
    let count = || *world.changes.lock().unwrap();
    world.navigate(&["select", "Bullet", "100"]).unwrap();
    assert_eq!(count(), 1);
    // The same row again changes nothing
    world.navigate(&["select", "Bullet", "100"]).unwrap();
    let advance = |seconds| world.read(|project| project.parts.get::<Simulator>()?.advance(project, seconds));
    assert!(advance(0.5).playing);
    assert_eq!(count(), 1);
    let end = advance(5.0);
    assert!(!end.playing && end.time == end.result.unwrap().duration);
    assert_eq!(count(), 2);
    advance(5.0);
    assert_eq!(count(), 2);
}

#[test]
fn a_simulation_runs_again_only_when_something_it_read_has_changed() {
    let world = World::loaded();
    world.navigate(&["select", "Bullet", "100"]).unwrap();
    let simulation = || world.shown()["simulation"].as_u64().unwrap();
    let first = simulation();
    assert_eq!(simulation(), first);
    world.set("ProjectileEditor_Display_Trails", &json!(false));
    world.set_field("Magic", world.row("Magic", 10).unwrap(), "Name", &json!("Another"));
    assert_eq!(simulation(), first);
    world.set_field("AtkParam_Npc", world.row("AtkParam_Npc", 1001).unwrap(), "atkFire", &json!(5));
    assert_eq!(simulation(), first + 1);
    world.set("ProjectileEditor_Seed", &json!(2));
    assert_eq!(simulation(), first + 2);
}

#[test]
fn the_selection_waits_while_the_params_are_read_again() {
    let world = World::new();
    ProjectileEditor.load(&world.task()).unwrap();
    assert_eq!(world.call("projectile/params", Json::Null).unwrap_err().code, ErrorCode::NotLoaded);
    ParamEditor.load(&world.task()).unwrap();
    world.navigate(&["select", "Bullet", "200"]).unwrap();
    let old = world.shown()["row"]["row"].clone();

    world.edit(unload);
    assert_eq!(world.call("projectile/shown", Json::Null).unwrap_err().code, ErrorCode::NotLoaded);
    ParamEditor.load(&world.task()).unwrap();
    let shown = world.shown();
    assert_eq!(shown["row"]["id"], 200);
    assert_ne!(shown["row"]["row"], old);
    assert_ne!(shown["tracks"], json!([]));
    world.edit(|project| {
        ProjectileEditor.unload(project);
        Ok(())
    });
    assert_eq!(world.call("projectile/shown", Json::Null).unwrap_err().code, ErrorCode::NotLoaded);
}

#[test]
fn saving_writes_the_params() {
    let world = World::loaded();
    let row = world.row("Bullet", 100).unwrap();
    world.set_field("Bullet", row, "life", &json!(2.5));
    let path = world.folder.join("project/regulation.bin");
    let before = fs::read(&path).unwrap();
    let report = ProjectileEditor.save(&world.task(), SaveScope::Current { view: 0 }).unwrap();
    assert_eq!(report.failed, []);
    assert!(fs::read(&path).unwrap() != before);
    assert!(world
        .read(|project| Ok(ProjectileEditor.unsaved(project).is_empty() && ParamEditor.unsaved(project).is_empty())));
}

fn settings() -> SimulationSettings {
    SimulationSettings::of(&Settings::default().projectile_editor)
}

fn fire(bullet: &BulletDefinition, settings: &SimulationSettings) -> SimulationResult {
    run(&[bullet.row_id], |id| (id == bullet.row_id).then(|| bullet.clone()), settings)
}

#[test]
fn without_a_target_everything_that_needs_one_is_named() {
    let bullet = BulletDefinition {
        row_id: 1,
        life: 1.0,
        homing_rate: 90.0,
        ignored: Ignored(15),
        ..BulletDefinition::default()
    };
    let mut settings = settings();
    assert_eq!(fire(&bullet, &settings).ignored, Ignored(15));
    // Something to aim at
    let ahead = BulletDefinition { no_lock_target_distance: 20.0, ..bullet.clone() };
    assert_eq!(fire(&ahead, &settings).ignored, Ignored(14));
    settings.simulate_target = true;
    assert_eq!(fire(&bullet, &settings).ignored, Ignored::FOLLOWING);
}

/// C# hangs on these.
#[test]
fn rows_that_never_stop_firing_end() {
    let start = Instant::now();
    let bullet = BulletDefinition { row_id: 1, life: -1.0, ..BulletDefinition::default() };
    for wait in [-1e4, -1e30, f32::NEG_INFINITY] {
        let children = vec![2];
        let row = BulletDefinition {
            interval_children: children,
            interval_min: 1.0,
            interval_max: 1.0,
            interval_wait: wait,
            ..bullet.clone()
        };
        fire(&row, &settings());
    }
    let settings = SimulationSettings { emitter_duration: 10.0, ..settings() };
    for batch_interval in [1e-3, 1e-30, f32::MIN_POSITIVE] {
        let result = fire(&BulletDefinition { batch_interval, ..bullet.clone() }, &settings);
        assert_eq!(result.tracks.len(), PROJECTILE_LIMIT);
        assert!(result.warnings.has(Warnings::PROJECTILE_LIMIT));
    }
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}
