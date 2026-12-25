//! Icons compared with what `parity-app/Generators/RendererIcons.cs` found.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{dds, layout_binder, tpf, World};
use ed_param::assets::{IconConfiguration, ParamAssets};
use sb_contract::ProjectType;
use sb_io::SoulsFile;
use sb_project::vfs::english;
use sb_settings::{Assets, Localization, Settings};
use serde_json::{json, Value as Json};

fn fixture(name: &str) -> Vec<Json> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/icons").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// With the configurations that come with Smithbox.
fn assets(game: ProjectType) -> ParamAssets {
    let settings = Settings::default();
    ParamAssets::load_from(game, &Assets::path("PARAM"), None, &settings.param_editor, &english()).0
}

/// What the task answers without the pixels, or nothing.
fn about(world: &World, group: &str, prefixes: &[&str], id: i64) -> Option<String> {
    let args = json!({ "group": group, "prefixes": prefixes, "id": id });
    let answer = world.answer("texture/icon/picture", args).unwrap().into_bytes().unwrap();
    if answer.is_empty() {
        return None;
    }
    let number = |at: usize| u32::from_le_bytes(answer[at..at + 4].try_into().unwrap()) as usize;
    Some(String::from_utf8(answer[8 + number(0) * number(4) * 4..].to_vec()).unwrap())
}

/// The text for an icon of C#, which has the parts of each cell in one line.
fn expected(world: &World, icon: &Json, file: &str) -> Option<String> {
    let parts = |line: &Json| line.as_str().unwrap().split('|').map(str::to_owned).collect::<Vec<_>>();
    let cell = icon.get("Cell").map(parts)?;
    let words = world.host.shared.get::<Localization>();
    let path = icon["Tpf"].as_str().unwrap_or(file);
    let [sheet, layout, name, x, y, width, height] = cell.try_into().unwrap();
    let source = "PARAM_FieldDecorator_TexRef_Source_TT";
    let mut text = words.format(source, &[&sheet, &path, &layout, &name, &x, &y, &width, &height]);
    let hidden = icon["Hidden"].as_array().unwrap().iter().map(parts);
    let hidden: Vec<_> = hidden.map(|cell| format!("  {} ({}) {}", cell[0], cell[1], cell[2])).collect();
    if !hidden.is_empty() {
        let shadowed = "PARAM_FieldDecorator_TexRef_Shadowed_TT";
        text = format!("{text}\n{}", words.format(shadowed, &[&hidden.join("\n")]));
    }
    Some(text)
}

#[test]
fn the_first_cell_of_the_binders_is_the_icon() {
    let sheets: Vec<_> = (0..6).map(|sheet| format!("Sheet_{sheet}")).collect();
    let mut sheets = tpf(&sheets.iter().map(String::as_str).collect::<Vec<_>>());
    sheets.textures.iter_mut().for_each(|sheet| sheet.bytes = dds(128, 128, [1, 2, 3, 255]).into());
    let sheets = sheets.to_bytes().unwrap();
    for case in fixture("binders.json") {
        let mut files = BTreeMap::new();
        for folder in ["hi", "low"] {
            let layouts = case[if folder == "hi" { "Hi" } else { "Low" }].as_object().unwrap();
            let layouts =
                layouts.iter().map(|(name, text)| (name.trim_start_matches(r"N:\GR\"), text.as_str().unwrap()));
            let layouts: Vec<_> = layouts.map(|(name, text)| (name, text.to_owned())).collect();
            files.insert(format!("game/menu/{folder}/01_common.sblytbnd.dcx"), layout_binder(&layouts));
            files.insert(format!("game/menu/{folder}/01_common.tpf.dcx"), sheets.clone());
        }
        let world = World::new(ProjectType::ER, &files);
        let mut assets = assets(ProjectType::ER);
        let text = |value: &Json| value.as_str().unwrap().to_owned();
        let groups: Vec<_> = case["Groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|group| IconConfiguration {
                name: text(&group["Name"]),
                file: text(&group["File"]),
                sub_texture_prefix: text(&group["Prefix"]),
                internal_files: group["Sheets"].as_array().unwrap().iter().map(text).collect(),
                restrict_to_internal_files: group["Restrict"].as_bool(),
            })
            .collect();
        assets.icon_configurations.extend(groups.iter().map(|group| (group.name.clone(), group.clone())));
        world
            .edit(|project| {
                project.parts.insert(assets);
                Ok(())
            })
            .unwrap();
        for (group, icons) in groups.iter().zip(case["Icons"].as_array().unwrap()) {
            let prefixes = ed_param::references::icon_prefixes(group);
            for (id, icon) in icons.as_array().unwrap().iter().enumerate() {
                let found = about(&world, &group.name, &prefixes, id as i64);
                assert_eq!(found, expected(&world, icon, ""), "{} {id}", group.name);
            }
        }
    }
}

#[test]
fn sheets_that_no_layout_describes_have_a_grid() {
    for case in fixture("grids.json") {
        let game = if case["Game"] == "DS3" { ProjectType::DS3 } else { ProjectType::BB };
        let sheets = case["Sheets"].as_array().unwrap();
        let names: Vec<_> = sheets.iter().map(|sheet| sheet["Name"].as_str().unwrap()).collect();
        let mut tpf = tpf(&names);
        let size = |sheet: &Json, side: &str| sheet[side].as_u64().unwrap() as u32;
        for (texture, sheet) in tpf.textures.iter_mut().zip(sheets) {
            texture.bytes = dds(size(sheet, "Width"), size(sheet, "Height"), [9, 8, 7, 255]).into();
        }
        let path = case["Tpf"].as_str().unwrap();
        let folder = format!("project/.smithbox/Assets/PARAM/{}/Icon Layouts/Mine.layout", game.folder());
        let files = [
            (format!("game{path}"), tpf.to_bytes().unwrap()),
            (folder, case["Own"].as_str().unwrap().as_bytes().to_vec()),
        ];
        let world = World::new(game, &files.into_iter().collect());
        world
            .edit(|project| {
                project.parts.insert(assets(game));
                Ok(())
            })
            .unwrap();
        let mut shown = 0;
        for (group, icons) in case["Icons"].as_object().unwrap() {
            for (id, icon) in icons.as_object().unwrap() {
                // The other sheets aren't in the TPF, or are smaller there than in the game
                let cell: Vec<_> = icon["Cell"].as_str().unwrap().split('|').collect();
                let number = |at: usize| cell[at].parse::<u64>().unwrap();
                let sheet = sheets.iter().find(|sheet| sheet["Name"] == cell[0]);
                let is_there = sheet.is_some_and(|sheet| {
                    number(3) + number(5) <= size(sheet, "Width").into()
                        && number(4) + number(6) <= size(sheet, "Height").into()
                });
                let found = about(&world, group, &["ICON_"], id.parse().unwrap());
                assert_eq!(found, expected(&world, icon, path).filter(|_| is_there), "{game} {group} {id}");
                shown += usize::from(is_there);
            }
        }
        assert!(shown > 5, "{game}: {shown}");
        let none = about(&world, "Item", &["ICON_"], 99_999);
        assert_eq!(none, None);
    }
}
