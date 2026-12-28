//! What the parameters of events and timelines name, and where that is (`CutsceneParameterLinks.cs`).

use sb_contract::{Decoration, Project};
use sb_core::reference_helpers::{self, sound_letter};
use sb_fields::Value;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_scripts::mqb::{Parameter, ParameterValue};

use super::talk::{self, Talk, VOICE_LETTER};
use super::{gparam, words};
use crate::core::bank::Cutscene;

/// What a parameter is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Role<'a> {
    Talk,
    Param(&'static str),
    Effect,
    EventFlag,
    /// An ID in the bank of the parameter before it. The stem is what is between `begin` and `Id`.
    Gparam {
        bank: i64,
        stem: &'a str,
    },
    /// Of a type, if another parameter says it.
    Sound {
        kind: Option<i32>,
    },
}

/// Colours and event flags can be greater than an `i32`, and are no ID then.
fn number(parameter: &Parameter) -> Option<i32> {
    match parameter.value {
        ParameterValue::SByte(value) => Some(value.into()),
        ParameterValue::Byte(value) => Some(value.into()),
        ParameterValue::Short(value) => Some(value.into()),
        ParameterValue::Int(value) => Some(value),
        ParameterValue::UInt(value) => value.try_into().ok(),
        _ => None,
    }
}

fn named<'a>(parameters: &'a [Parameter], name: &str) -> Option<&'a Parameter> {
    parameters.iter().find(|parameter| parameter.name.eq_ignore_ascii_case(name))
}

pub(super) fn integer(parameters: &[Parameter], name: &str) -> Option<i32> {
    named(parameters, name).and_then(number)
}

fn role(parameters: &[Parameter], place: usize) -> Option<Role<'_>> {
    let name = parameters.get(place)?.name.as_str();
    match name.to_ascii_lowercase().as_str() {
        "talkparamid" => return Some(Role::Talk),
        "phantomparamid" | "dstphantomparamid" => return Some(Role::Param("PhantomParam")),
        "materialexparamid" => return Some(Role::Param("MaterialExParam")),
        "wetparamid" => return Some(Role::Param("WetAspectParam")),
        "decalid" => return Some(Role::Param("DecalParam")),
        "partsdrawid" => return Some(Role::Param("PartsDrawParam")),
        "overlaymaterialparamid" => return Some(Role::Param("OverlayMaterialParam")),
        "sfxid" => return Some(Role::Effect),
        "eventflagid" => return Some(Role::EventFlag),
        "seid" => return Some(Role::Sound { kind: integer(parameters, "seType") }),
        _ => {}
    }
    let stem = name.strip_suffix("Id").or_else(|| name.strip_suffix("ID"))?;
    let stem = ["begin", "end", "dst"].iter().find_map(|start| stem.strip_prefix(start)).unwrap_or(stem);
    let bank = parameters.get(place.checked_sub(1)?)?;
    let is_bank = bank.name.to_ascii_lowercase().ends_with("bank");
    is_bank.then(|| Role::Gparam { bank: number(bank).unwrap_or(0).into(), stem })
}

/// What is under the value of a parameter and in its menu.
pub(super) fn decorations(
    project: &Project,
    cutscene: &Cutscene,
    parameters: &[Parameter],
    place: usize,
) -> Vec<Decoration> {
    let Some(value) = parameters.get(place).and_then(number) else { return Vec::new() };
    if is_map_number(&parameters[place].name) {
        let map = map_of(parameters);
        return map.and_then(|map| go_to_map(project, &map)).into_iter().collect();
    }
    let link = |link: reference_helpers::Link| reference_helpers::decorations(project, &link, &Value::I32(value));
    let sound = |letter: Option<String>, id| {
        reference_helpers::decorations(project, &reference_helpers::Link::Sound { letter }, &Value::I32(id))
    };
    match role(parameters, place) {
        None => Vec::new(),
        // 0 and -1 are none
        Some(Role::Talk | Role::Param(_)) if value == 0 || value == -1 => Vec::new(),
        Some(Role::Param(name)) => link(reference_helpers::Link::param(name)),
        Some(Role::Talk) => {
            let mut all = link(reference_helpers::Link::param("TalkParam"));
            let Some(talk) = Talk::find(project, value) else { return all };
            if let Some(text) = talk.text() {
                let shown = text.text().filter(|text| !text.is_empty());
                let shown = shown.map(|text| format!("\"{}\"", shorten(text)));
                let shown = shown.unwrap_or_else(|| words(project, "CUTSCENE_Link_Text_Empty", &[]));
                let command = talk::command(&text);
                all.push(Decoration::reference(shown, command.clone()));
                all.push(Decoration::menu(words(project, "CUTSCENE_Link_Go_Text", &[&text.id()]), command));
            }
            // It is also what the viewport plays with the subtitle
            if let Some((field, voice)) = talk.voice() {
                let name = format!("{VOICE_LETTER}{voice:09}");
                all.push(Decoration::hint(words(project, "CUTSCENE_Link_Voice", &[&field, &name])));
                let sound = sound(Some(VOICE_LETTER.to_owned()), voice);
                // To pick another sound here would change the ID of the row
                all.extend(sound.into_iter().filter(|one| {
                    matches!(one, Decoration::Reference { .. } | Decoration::Menu { .. } | Decoration::Custom { .. })
                }));
            }
            all
        }
        Some(Role::Effect) if value > 0 => link(reference_helpers::Link::Effect),
        Some(Role::EventFlag) if value > 0 => {
            let command = format!("emevd/search/{value}");
            let text = words(project, "CUTSCENE_Link_Flag", &[&value]);
            let go = words(project, "CUTSCENE_Link_Go_Flag", &[&value]);
            match is_on(project, "emevd") {
                true => vec![Decoration::reference(text, command.clone()), Decoration::menu(go, command)],
                false => vec![Decoration::hint(text)],
            }
        }
        Some(Role::Gparam { bank, stem }) if value >= 0 => gparam::decorations(project, cutscene, bank, stem, value),
        Some(Role::Sound { kind }) if value > 0 => {
            let game = project.parts.get::<ProjectModel>().ok().map(|model| model.descriptor.project_type);
            let letter = game.zip(kind).and_then(|(game, kind)| sound_letter(game, kind));
            sound(letter.map(String::from), value)
        }
        Some(_) => Vec::new(),
    }
}

/// Whether an editor is there to go to.
fn is_on(project: &Project, editor: &str) -> bool {
    project.parts.get::<ProjectModel>().is_ok_and(|model| model.descriptor.is_enabled(editor))
}

fn shorten(text: &str) -> String {
    let line = text.replace('\r', "").replace('\n', " ");
    match line.chars().count() > 80 {
        true => line.chars().take(77).chain("...".chars()).collect(),
        false => line,
    }
}

fn is_map_number(name: &str) -> bool {
    ["areaNo", "blockNo", "mapNo", "altNo"].iter().any(|other| name.eq_ignore_ascii_case(other))
}

/// The map that the numbers of a timeline name.
fn map_of(parameters: &[Parameter]) -> Option<String> {
    let part = |name| named(parameters, name).and_then(number);
    let (area, block) = (part("areaNo").filter(|area| *area >= 0)?, part("blockNo").filter(|block| *block >= 0)?);
    let (map, alt) = (part("mapNo").unwrap_or(0).max(0), part("altNo").unwrap_or(0).max(0));
    Some(format!("m{area:02}_{block:02}_{map:02}_{alt:02}"))
}

fn go_to_map(project: &Project, map: &str) -> Option<Decoration> {
    let names = sb_maps::read::map_names(project.parts.get::<ProjectModel>().ok()?);
    let is_there = is_on(project, "map") && names.iter().any(|name| name.eq_ignore_ascii_case(map));
    is_there.then(|| Decoration::menu(words(project, "CUTSCENE_Link_Go_Map", &[&map]), format!("map/load/{map}")))
}

/// The line that says which map the numbers of a timeline are.
pub(super) fn timeline_map(project: &Project, parameters: &[Parameter]) -> Option<Vec<Decoration>> {
    let map = map_of(parameters)?;
    let aliases = project.parts.get::<ProjectModel>().ok().map(|model| &model.aliases);
    let alias = aliases.and_then(|aliases| aliases.name(AliasType::MapNames, &map)).filter(|alias| !alias.is_empty());
    let text = match alias {
        Some(alias) => words(project, "CUTSCENE_Link_Map_Named", &[&map, &alias]),
        None => words(project, "CUTSCENE_Link_Map", &[&map]),
    };
    Some(match go_to_map(project, &map) {
        Some(go) => vec![Decoration::reference(text, format!("map/load/{map}")), go],
        None => vec![Decoration::hint(text)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parameter(name: &str, value: i32) -> Parameter {
        let value = ParameterValue::Int(value);
        Parameter { name: name.to_owned(), member_count: 1, value, sequences: Vec::new() }
    }

    #[test]
    fn roles_by_name() {
        let all = [
            parameter("seType", 4),
            parameter("SeID", 10),
            parameter("beginLightSetBank", 1),
            parameter("beginLightSetId", 3),
            parameter("otherId", 3),
            parameter("beginBank", 0),
            parameter("beginId", 3),
        ];
        assert_eq!(role(&all, 0), None);
        assert_eq!(role(&all, 1), Some(Role::Sound { kind: Some(4) }));
        assert_eq!(role(&all, 3), Some(Role::Gparam { bank: 1, stem: "LightSet" }));
        // It doesn't follow a bank
        assert_eq!(role(&all, 4), None);
        assert_eq!(role(&all, 6), Some(Role::Gparam { bank: 0, stem: "" }));
        assert_eq!(role(&[parameter("dstPhantomParamId", 3)], 0), Some(Role::Param("PhantomParam")));
    }

    #[test]
    fn a_map_from_its_numbers() {
        let all = [parameter("areaNo", 60), parameter("blockNo", 42), parameter("mapNo", 36), parameter("altNo", -1)];
        assert_eq!(map_of(&all).as_deref(), Some("m60_42_36_00"));
        assert_eq!(map_of(&all[..1]), None);
    }
}
