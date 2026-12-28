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

#[path = "viewport.rs"]
mod viewport;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    /// In base 64.
    regulation: String,
    shown: Vec<String>,
    spells: String,
    /// The same of a project of Dark Souls II, with the param of its spells' bullets.
    regulation2: String,
    shown2: Vec<String>,
    spells2: String,
    bullets2: String,
    /// A condition, and whether it is met by nothing, the map, a character and water.
    chains: Vec<[i32; 5]>,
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
    is_spell: bool,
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
    id: i32,
    start: f32,
    end: f32,
    color: Vec<f32>,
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
        Self::of(ProjectType::ER, "regulation.bin", &csharp().regulation)
    }

    fn of(game: ProjectType, name: &str, regulation: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = format!("projectile-sim-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(folder);
        let regulation = decode(regulation);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
            fs::write(folder.join(part).join(name), &regulation).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        sb_render::register(&mut registry);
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
            project_type: game,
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
        Self::new().load()
    }

    fn load(self) -> Self {
        // In the order that asks most of it
        ProjectileEditor.load(&self.task()).unwrap();
        ParamEditor.load(&self.task()).unwrap();
        self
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

    fn rows(&self, param: &str, id: i32) -> Vec<u32> {
        self.read(|project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            Ok(doc.rows_with_id(id).map(|index| doc.row_uid(index)).collect())
        })
    }

    fn row(&self, param: &str, id: i32) -> Option<u32> {
        self.rows(param, id).first().copied()
    }

    fn count(&self) -> usize {
        *self.changes.lock().unwrap()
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
                (Value::I32(_), value) => Value::I32(value.as_i64().unwrap() as i32),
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
            is_spell: shown["row"]["isSpell"] == true,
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
            has_result: shown["simulated"].as_bool().unwrap(),
            duration: shown["duration"].as_f64().unwrap() as f32,
            tracks: shown["tracks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|track| Track {
                    label: text(&track["label"]).unwrap(),
                    description: text(&track["description"]).unwrap(),
                    id: track["id"].as_i64().unwrap() as i32,
                    start: track["start"].as_f64().unwrap() as f32,
                    end: track["end"].as_f64().unwrap() as f32,
                    color: track["color"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|c| c.as_f64().unwrap() as f32)
                        .chain([1.0])
                        .collect(),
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
            "stop" => drop(world.call("projectile/play", json!({ "kind": "Stop" })).unwrap()),
            "last" => {
                let row = *world.rows(param, id()).last().unwrap();
                world.call("projectile/select", json!({ "row": row })).unwrap();
            }
            "seek" => drop(world.call("projectile/play", json!({ "kind": "Seek", "time": step[1] })).unwrap()),
            "enable" => {
                let args = json!({ "row": world.shown()["row"]["row"], "bullet": step[1], "enabled": step[2] });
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
        let has_target = world.host.shared.get::<Settings>().projectile_editor.ProjectileEditor_SimulateTarget;
        if !has_target && actual.ignored & expected.ignored == expected.ignored {
            actual.ignored = expected.ignored;
        }
        assert!(close(actual.time, expected.time) && close(actual.duration, expected.duration), "step {index}");
        (actual.time, actual.duration) = (expected.time, expected.duration);
        for (track, expected) in actual.tracks.iter_mut().zip(&expected.tracks) {
            assert!(close(track.start, expected.start) && close(track.end, expected.end), "step {index}");
            (track.start, track.end) = (expected.start, expected.end);
        }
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
    assert_eq!(names(&params), csharp.shown);
    let spells = world.read(|project| Ok(ProjectileParams::of(project)?.spells().map(|doc| doc.name.clone())));
    assert_eq!(spells, Some(csharp.spells));
    for param in params["params"].as_array().unwrap() {
        let name = param["name"].as_str().unwrap();
        let doc = world.read(|project| Ok(project.parts.get::<ParamBanks>()?.primary.get(name).unwrap().id));
        assert_eq!((&param["doc"], &param["isSpells"]), (&json!(doc), &json!(name.contains("Magic"))));
    }
    assert_eq!(params["version"], json!(world.read(|project| Ok(project.version()))));
}

fn names(params: &Json) -> Vec<&str> {
    params["params"].as_array().unwrap().iter().map(|param| param["name"].as_str().unwrap()).collect()
}

#[test]
fn param_row_jumps_offer_bullets_and_spells_only_while_the_editor_is_enabled() {
    let world = World::loaded();
    let links = |name, id| world.call("param/rows/jumps", json!(world.row(name, id).unwrap())).unwrap();
    for (name, id) in [("Bullet", 100), ("Magic", 10)] {
        assert_eq!(
            links(name, id),
            json!([{
                "label": "PARAM_RowWindow_Context_Action_Open_In_Projectile_Editor",
                "command": format!("projectile/select/{name}/{id}/from-param/{}", world.row(name, id).unwrap())
            }])
        );
    }
    assert_eq!(links("AtkParam_Npc", 1001), json!([]));
    world.edit(|project| {
        project.parts.get_mut::<ProjectModel>()?.descriptor.enable_projectile_editor = false;
        Ok(())
    });
    assert_eq!(links("Bullet", 100), json!([]));
}

#[test]
fn param_row_jumps_keep_the_clicked_occurrence_and_reject_a_replacement() {
    let world = World::loaded();
    let other = world.row("Bullet", 200).unwrap();
    world.set_field("Bullet", other, "ID", &json!(100));
    let rows = world.rows("Bullet", 100);
    assert!(rows.len() > 1);
    let last = *rows.last().unwrap();
    let links = world.call("param/rows/jumps", json!(last)).unwrap();
    let command: Vec<_> = links[0]["command"].as_str().unwrap().split('/').skip(1).collect();
    world.navigate(&command).unwrap();
    assert_eq!(world.shown()["row"]["row"], last);
    world.navigate(&["select", "Bullet", "100"]).unwrap();
    assert_eq!(world.shown()["row"]["row"], rows[0]);
    world.replace("Bullet", last, None);
    assert_eq!(world.navigate(&command).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.shown()["row"]["row"], rows[0]);
}

#[test]
fn params_of_dark_souls_2_are_found_by_their_own_names() {
    let csharp = csharp();
    let world = World::of(ProjectType::DS2S, "enc_regulation.bnd.dcx", &csharp.regulation2).load();
    assert_eq!(names(&world.call("projectile/params", Json::Null).unwrap()), csharp.shown2);
    world.read(|project| {
        let params = ProjectileParams::of(project)?;
        assert_eq!(params.spells().unwrap().name, csharp.spells2);
        assert_eq!(params.bullets_of_spells().unwrap().name, csharp.bullets2);
        Ok(())
    });
}

#[test]
fn chains_launch_on_the_same_surfaces_as_in_csharp() {
    let surfaces = [None, Some(ImpactSurface::Map), Some(ImpactSurface::Character), Some(ImpactSurface::Water)];
    let chains = csharp().chains;
    assert_eq!(chains.len(), 11);
    for [condition, expected @ ..] in chains {
        let actual = surfaces.map(|surface| i32::from(allows_chain(ChainCondition(condition), surface)));
        assert_eq!(actual, expected, "condition {condition}");
    }
}

/// The texts that `DisplayWarnings` and `DisplayTarget` of `ProjectileSimulationSettings.cs` write.
#[test]
fn everything_that_cant_be_simulated_has_its_own_note() {
    let words = World::new().host.shared.get::<Localization>();
    let mut result = fire(&BulletDefinition { row_id: 1, ..BulletDefinition::default() }, &settings());
    (result.warnings, result.ignored) = (Warnings(47), Ignored(15));
    let expected = [
        "Stopped creating bullets at the limit of 512.",
        "Stopped at the limit of 60 seconds.",
        "A bullet refers to a row that doesn't exist, so that bullet was skipped.",
        "A bullet refers to itself, so it was skipped.",
        "A bullet only chains when absorbing another bullet, which isn't simulated.",
        "Homing needs a target, so this bullet flies straight.",
        "Some bullets start near the target, so without one they start from their source.",
        "Following the shooter isn't simulated.",
        "This bullet lobs itself at a target, so without one its arc isn't calculated.",
    ];
    assert_eq!(format::notes(&result, &words), expected);
    // One at a time, as each has a value of its own in C#
    for (flag, note) in [1, 2, 4, 8, 32].into_iter().zip(expected) {
        (result.warnings, result.ignored) = (Warnings(flag), Ignored::NONE);
        assert_eq!(format::notes(&result, &words), [note]);
    }
    for (flag, note) in [1, 2, 4, 8].into_iter().zip(&expected[5..]) {
        (result.warnings, result.ignored) = (Warnings::NONE, Ignored(flag));
        assert_eq!(format::notes(&result, &words), [*note]);
    }
    let magic = AttackDamage { magic: 100.0, ..AttackDamage::default() };
    assert_eq!(format::damage_text(AttackDamage::default(), magic, ProjectType::ER, &words), "Attacker's power");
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
    assert_eq!((&shown["problem"], &shown["simulated"]), (&Json::Null, &json!(true)));
    assert_eq!(shown["bullets"]["name"], "Bullet");
    let setup =
        json!({ "fixedEmitRadius": false, "emitterDuration": true, "distanceScale": true, "distanceUpEffect": true });
    assert_eq!(shown["setup"], setup);
    assert_eq!(shown["notes"].as_array().unwrap().len(), 3);
    assert_eq!(shown["version"], json!(world.read(|project| Ok(project.version()))));
    let track = &shown["tracks"][0];
    assert_eq!((&track["row"], &track["color"]), (&json!(row), &json!([1.0, 0.75, 0.25])));

    // The bullets of a spell are in another param, and any of these can change what is shown
    world.navigate(&["select", "Magic", "10"]).unwrap();
    let shown = world.shown();
    assert_eq!(shown["docs"].as_array().unwrap().len(), 4);
    assert_eq!((&shown["setup"], &shown["row"]["param"]), (&setup, &json!("Magic")));
    assert_eq!((&shown["bullets"]["name"], &shown["bullets"]["isSpells"]), (&json!("Bullet"), &json!(false)));
    assert_eq!(shown["bullets"]["doc"], shown["docs"][1]);
    assert_eq!(shown["tracks"][0]["row"], json!(world.row("Bullet", 100).unwrap()));
    world.navigate(&["select", "Magic", "30"]).unwrap();
    let shown = world.shown();
    assert_eq!((&shown["problem"], &shown["simulated"]), (&json!("This row has no bullets."), &json!(false)));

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
    let count = || world.count();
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

    world.navigate(&["select", "Magic", "10"]).unwrap();
    let row = world.row("Magic", 10);
    let calls = [
        ("projectile/play", json!({ "kind": "Stop" })),
        ("projectile/play", json!({ "kind": "Toggle" })),
        ("projectile/play", json!({ "kind": "Pause" })),
        ("projectile/play", json!({ "kind": "Seek", "time": 0.1 })),
        ("projectile/spell-bullet", json!({ "row": row, "bullet": 200, "enabled": true })),
        ("projectile/spell-bullet", json!({ "row": row, "bullet": 200, "enabled": false })),
        ("projectile/select", json!({ "row": null })),
    ];
    for (expected, (name, args)) in (4..).zip(calls) {
        world.call(name, args.clone()).unwrap();
        assert_eq!(count(), expected, "{name} {args}");
    }
}

#[test]
fn playback_goes_no_further_than_the_simulation() {
    let world = World::loaded();
    world.navigate(&["select", "Bullet", "100"]).unwrap();
    let end = world.shown()["duration"].as_f64().unwrap() as f32;
    let play = |control: fn(&Simulator, &Project, f32) -> Result<()>, time| {
        world.read(|project| {
            let simulator = project.parts.get::<Simulator>()?;
            control(simulator, project, time)?;
            simulator.shown(project)
        })
    };
    for (time, expected) in [(1e9, end), (-1.0, 0.0), (f32::NAN, 0.0), (0.25, 0.25)] {
        let shown = play(Simulator::seek, time);
        assert_eq!((shown.playing, shown.time), (false, expected), "{time}");
    }
    // A pause stays where it is, and starts nothing at the end
    play(|simulator, project, _| simulator.toggle_play(project), 0.0);
    let shown = play(|simulator, project, _| simulator.pause(project), 0.0);
    assert_eq!((shown.playing, shown.time), (false, 0.25));
    play(Simulator::seek, end);
    let count = world.count();
    let shown = play(|simulator, project, _| simulator.pause(project), 0.0);
    assert_eq!((shown.playing, shown.time, world.count()), (false, end, count));
}

#[test]
fn a_bullet_is_only_turned_on_for_the_spell_that_was_meant() {
    let world = World::loaded();
    let enable = |row: Option<u32>, bullet: i32| {
        let error =
            world.call("projectile/spell-bullet", json!({ "row": row.unwrap(), "bullet": bullet, "enabled": true }));
        error.map_err(|error| error.code)
    };
    let (spell, other, dart) = (world.row("Magic", 10), world.row("Magic", 20), world.row("Bullet", 100));
    assert_eq!(enable(spell, 100), Err(ErrorCode::NotFound));
    assert_eq!(world.shown()["playing"], false);
    world.navigate(&["select", "Bullet", "100"]).unwrap();
    world.call("projectile/play", json!({ "kind": "Seek", "time": 0.4 })).unwrap();
    assert_eq!(enable(dart, 100), Err(ErrorCode::NotFound));
    assert_eq!(world.shown()["playing"], false);
    world.navigate(&["select", "Magic", "10"]).unwrap();
    assert_eq!(enable(other, 200), Err(ErrorCode::NotFound));
    assert_eq!(enable(spell, 777), Err(ErrorCode::NotFound));
    enable(spell, 200).unwrap();
    // Nothing is left to turn on when the spell is gone
    world.act(|project| {
        let doc = project.parts.get::<ParamBanks>()?.primary.get("Magic").unwrap().id;
        Ok(Box::new(DeleteRows::new(project, doc, vec![spell.unwrap()], None)))
    });
    assert_eq!(enable(spell, 200), Err(ErrorCode::NotFound));
    assert_eq!((&world.shown()["row"], &world.shown()["playing"]), (&Json::Null, &json!(false)));
}

#[test]
fn settings_are_those_of_the_editor() {
    let mut from = Settings::default();
    let settings = &mut from.projectile_editor;
    settings.ProjectileEditor_LaunchHeight = 1.0;
    settings.ProjectileEditor_EmitHeight = 2.0;
    settings.ProjectileEditor_FixedEmitRadius = 3.0;
    settings.ProjectileEditor_BehindTargetHeight = 4.0;
    settings.ProjectileEditor_BehindTargetDistance = 5.0;
    settings.ProjectileEditor_Orientation = CastOrientation::Up;
    settings.ProjectileEditor_GroundCollision = !settings.ProjectileEditor_GroundCollision;
    settings.ProjectileEditor_SimulateWall = !settings.ProjectileEditor_SimulateWall;
    settings.ProjectileEditor_WallDistance = 6.0;
    settings.ProjectileEditor_WallWidth = 7.0;
    settings.ProjectileEditor_WallHeight = 8.0;
    settings.ProjectileEditor_Surface = ImpactSurface::Water;
    settings.ProjectileEditor_SimulateTarget = !settings.ProjectileEditor_SimulateTarget;
    settings.ProjectileEditor_TargetPosition = sb_settings::Vector3 { x: 9.0, y: 10.0, z: 11.0 };
    settings.ProjectileEditor_TargetRadius = 12.0;
    settings.ProjectileEditor_TargetMotion = TargetMotion::Circle;
    settings.ProjectileEditor_TargetSpeed = 13.0;
    settings.ProjectileEditor_TargetRange = 14.0;
    settings.ProjectileEditor_Seed = 15;
    settings.ProjectileEditor_EmitterDuration = 16.0;
    settings.ProjectileEditor_DistanceScale = 17.0;
    settings.ProjectileEditor_DistanceUpEffect = !settings.ProjectileEditor_DistanceUpEffect;
    let default = Settings::default().projectile_editor;
    let expected = SimulationSettings {
        launch_height: 1.0,
        emit_height: 2.0,
        fixed_emit_radius: 3.0,
        behind_target_height: 4.0,
        behind_target_distance: 5.0,
        orientation: CastOrientation::Up,
        ground_collision: !default.ProjectileEditor_GroundCollision,
        simulate_wall: !default.ProjectileEditor_SimulateWall,
        wall_distance: 6.0,
        wall_width: 7.0,
        wall_height: 8.0,
        surface: ImpactSurface::Water,
        simulate_target: !default.ProjectileEditor_SimulateTarget,
        target_position: sb_io::Vector3::new(9.0, 10.0, 11.0),
        target_radius: 12.0,
        motion: TargetMotion::Circle,
        target_speed: 13.0,
        target_range: 14.0,
        seed: 15,
        emitter_duration: 16.0,
        distance_scale: 17.0,
        distance_up_effect: !default.ProjectileEditor_DistanceUpEffect,
    };
    assert_eq!(SimulationSettings::of(&from.projectile_editor), expected);
}

#[test]
fn only_a_project_with_params_that_can_be_read_has_the_editor() {
    let available = |project_type, enable_param_editor| {
        let descriptor = Descriptor { project_type, enable_param_editor, ..Descriptor::default() };
        ProjectileEditor.available(&descriptor) == Availability::Available
    };
    assert!(available(ProjectType::ER, true) && available(ProjectType::DS2S, true));
    assert!(!available(ProjectType::ER, false) && !available(ProjectType::DB, true));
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

    // Of a spell also with its bullets
    world.navigate(&["select", "Magic", "10"]).unwrap();
    let duration = || world.shown()["duration"].as_f64().unwrap();
    let (spell, before) = (simulation(), duration());
    world.set_field("Bullet", world.row("Bullet", 100).unwrap(), "life", &json!(2.5));
    assert!(simulation() > spell && duration() > before + 1.0);

    // A number stands for one simulation, also after another row
    let mut numbers = vec![simulation()];
    for id in ["100", "200", "100"] {
        world.navigate(&["select", "Bullet", id]).unwrap();
        numbers.push(simulation());
    }
    world.call("projectile/select", json!({ "row": null })).unwrap();
    numbers.push(simulation());
    assert!(numbers.is_sorted_by(|a, b| a < b), "{numbers:?}");
}

#[test]
fn the_selection_waits_while_the_params_are_read_again() {
    let world = World::new();
    ProjectileEditor.load(&world.task()).unwrap();
    assert_eq!(world.call("projectile/params", Json::Null).unwrap_err().code, ErrorCode::NotLoaded);
    ParamEditor.load(&world.task()).unwrap();
    world.navigate(&["select", "Bullet", "300"]).unwrap();
    let old = world.shown()["row"]["row"].clone();
    // Its ID is the one it has now
    world.set_field("Bullet", old.as_u64().unwrap() as u32, "ID", &json!(200));
    assert_eq!(world.shown()["row"]["id"], 200);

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
    let ahead = BulletDefinition { no_lock_target_distance: -1.0, ..bullet.clone() };
    assert_eq!(fire(&ahead, &settings).ignored, Ignored(14));
    settings.simulate_target = true;
    assert_eq!(fire(&bullet, &settings).ignored, Ignored::FOLLOWING);
}

/// C# hangs on the waits and the first of the volleys. Of more than 2^31 volleys it fires none.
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
