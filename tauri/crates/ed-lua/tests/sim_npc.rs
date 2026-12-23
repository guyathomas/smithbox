//! The NpcParam rows the simulation runs as. `tests/fixtures/sim/npc_*.json` is made by
//! `parity-app/Generators/ScriptLuaSim.cs`: the file with the params of a game, and what C#'s LuaNpc says of its rows.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ed_lua::sim::{read_field, users_of, LuaNpc, LuaNpcRows, LuaNpcState};
use ed_param::bank::{ParamBanks, ParamEditor};
use sb_contract::{Descriptor, Editor, Host, Project, ProjectId, ProjectType, Registry, Shared, TaskContext};
use sb_params::format_f64;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::Settings;
use serde::Deserialize;

const THINK_FIELDS: [&str; 12] = [
    "logicId",
    "battleGoalID",
    "BattleGoalID",
    "maxBackhomeDist",
    "eye_dist",
    "ear_dist",
    "enableNaviFlg_Edge",
    "TeamAttackEffectivity",
    "goalAction_ToCaution",
    "pad0",
    "pad2",
    "nothing",
];

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    path: String,
    characters: HashSet<String>,
    goals: Vec<Option<i32>>,
    file: String,
    expected: Vec<String>,
}

/// A project in a folder of its own, with the one file in its game folder
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    fn new(case: &Case) -> Self {
        let folder = std::env::temp_dir().join(format!("sim-npc-{}-{}", std::process::id(), case.game));
        let file = folder.join("game").join(&case.path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::create_dir_all(folder.join("project")).unwrap();
        fs::write(file, from_base64(&case.file)).unwrap();

        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-param/bank", ed_param::bank::register);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: (0..100)
                .filter_map(ProjectType::from_number)
                .find(|game| game.folder() == case.game)
                .unwrap(),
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
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder }
    }

    fn read<R>(&self, read: impl FnOnce(&ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project.parts.get::<ParamBanks>()?))).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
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

fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "-".into(), format_f64)
}

fn yes(value: bool) -> &'static str {
    if value {
        "y"
    } else {
        "n"
    }
}

fn list<T>(values: impl IntoIterator<Item = T>, text: impl Fn(T) -> String, between: &str) -> String {
    values.into_iter().map(text).collect::<Vec<_>>().join(between)
}

/// What the generator writes of the C#'s
fn describe(banks: &ParamBanks, case: &Case) -> Vec<String> {
    let mut lines = Vec::new();
    let (param, think) = (banks.primary.get("NpcParam").unwrap(), banks.primary.get("NpcThinkParam").unwrap());
    let index = |uid: u32| param.index(uid).or_else(|| think.index(uid)).unwrap();
    for &goal in &case.goals {
        let name = goal.map_or_else(|| "-".into(), |goal| goal.to_string());
        if let Some(goal) = goal {
            let users = list(users_of(banks, goal), |(id, name)| format!("{id} {name}"), ", ");
            lines.push(format!("users {goal}: {users}"));
        }
        for character in [None, Some("c4300"), Some("c4301"), Some("c2130"), Some("c8888")] {
            let rows = LuaNpc::rows_for_goal(banks, goal, character, &case.characters);
            let rows = list(rows, |uid| index(uid).to_string(), " ");
            lines.push(format!("rows {name} {}: {rows}", character.unwrap_or("-")));
        }
    }
    for (at, row) in param.param().rows().iter().enumerate() {
        for &goal in &case.goals[..3] {
            let name = goal.map_or_else(|| "-".into(), |goal| goal.to_string());
            let start = format!("npc {at} {} {name}: ", row.id);
            let Some(npc) = LuaNpc::read(banks, param.row_uid(at), &case.characters, goal) else {
                lines.push(start + "none");
                continue;
            };
            assert_eq!(npc.row, param.row_uid(at));
            let thinks = npc.think_row.map_or_else(|| "-1".into(), |uid| index(uid).to_string());
            lines.push(format!("{start}{} thinks {thinks}", npc.character));
            if goal.is_some() {
                continue;
            }
            lines.push(format!(
                "  '{}' offsets {} variation {} residents {}",
                npc.label,
                list(&npc.animation_offsets, |(offset, source)| format!("{offset} ({source})"), ", "),
                npc.behavior_variation.map_or_else(|| "-".into(), |variation| variation.to_string()),
                list(&npc.resident_sp_effects, |(id, slot)| format!("{id} {slot}"), ", "),
            ));
            let source = npc.source.as_ref().map(|s| format!("{} {} {}", s.model, s.animations, s.textures));
            lines.push(format!(
                "  radius {} turn {} masks {} source {}",
                number(npc.map_hit_radius),
                number(npc.turn_velocity.map(f64::from)),
                npc.masks.map_or_else(|| "-".into(), |masks| list(masks, |mask| u8::from(mask).to_string(), "")),
                source.as_deref().unwrap_or("-"),
            ));
            let state = LuaNpcRows { npc: &npc, banks };
            lines.push(format!(
                "  has {} candidates {}",
                list([0, 10, 20, 30], |id| yes(state.has_sp_effect(id)).into(), " "),
                list(npc.candidates(3000), |id| id.to_string(), " "),
            ));
            assert_eq!(state.map_hit_radius(), npc.map_hit_radius);
            assert_eq!(state.think_param("logicId"), npc.think_row.and_then(|row| read_field(banks, row, "logicId")));
        }
    }
    for (at, &row) in think.rows().iter().enumerate() {
        let fields = list(THINK_FIELDS, |field| number(read_field(banks, row, field)), " ");
        lines.push(format!("think {at}: {fields}"));
    }
    lines
}

fn compare(game: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sim").join(format!("npc_{game}.json"));
    let [case]: [Case; 1] = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let world = World::new(&case);
    let lines = world.read(|banks| describe(banks, &case));
    for (line, expected) in lines.iter().zip(&case.expected) {
        assert_eq!(line, expected, "{game}");
    }
    assert_eq!(lines.len(), case.expected.len(), "{game}");
}

#[test]
fn des() {
    compare("des");
}

#[test]
fn ds1r() {
    compare("ds1r");
}

#[test]
fn bb() {
    compare("bb");
}

#[test]
fn ds3() {
    compare("ds3");
}

#[test]
fn sdt() {
    compare("sdt");
}

#[test]
fn er() {
    compare("er");
}

#[test]
fn ac6() {
    compare("ac6");
}

/// The rows of a character that has none, and of a project whose params aren't there
#[test]
fn without_params() {
    let banks = ParamBanks::default();
    let characters = HashSet::from(["c4300".to_owned()]);
    assert!(LuaNpc::read(&banks, 1, &characters, Some(430000)).is_none());
    assert!(LuaNpc::rows_for_goal(&banks, Some(430000), Some("c4300"), &characters).is_empty());
    assert!(users_of(&banks, 430000).is_empty());
    assert_eq!(read_field(&banks, 1, "logicId"), None);
}
