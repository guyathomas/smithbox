//! Paged character and parameter pickers. UIDs, not row IDs or names, disambiguate duplicates.
use super::viewport;
use crate::sim::{LuaNpc, NPC_THINK_PARAM};
use ed_param::bank::ParamBanks;
use sb_contract::{Project, Result};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::{AliasType, ProjectModel};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[ts(rename = "LuaBattleChoices")]
pub(super) struct Request {
    stamp: u32,
    kind: Kind,
    filter: String,
    limit: bool,
    offset: usize,
}

#[derive(Clone, Copy, Deserialize, TS)]
#[ts(rename = "LuaBattlePicker")]
enum Kind {
    Character,
    Npc,
    Think,
}

#[derive(Serialize, TS)]
#[ts(rename = "LuaBattleOption")]
struct Item {
    uses_goal: bool,
    row: Option<u32>,
    character: Option<String>,
    text: String,
}

#[derive(Serialize, TS, Default)]
#[ts(rename = "LuaBattleOptions")]
pub(super) struct Options {
    total: usize,
    items: Vec<Item>,
}

pub(super) fn family(name: &str) -> Option<&str> {
    if name.len() == 5 && name.starts_with(['c', 'C']) {
        name.get(..4)
    } else {
        None
    }
}
pub(super) fn label(id: i32, name: Option<&str>) -> String {
    name.filter(|s| !s.is_empty()).map_or_else(|| id.to_string(), |s| format!("{id} {s}"))
}
pub(super) fn alias<'a>(model: &'a ProjectModel, name: &str) -> &'a str {
    model.aliases.name(AliasType::Characters, name).unwrap_or_default()
}

pub(super) fn choices(p: &Project, request: Request) -> Result<Options> {
    let runtime = viewport::runtime(p)?;
    let held = runtime.state.lock();
    held.validate(p, request.stamp)?;
    let model = p.parts.get::<ProjectModel>()?;
    let mut options = Options::default();
    let filter = Filter::parse(&request.filter, false);
    let names = &held.book.characters;
    let family_limit = held.book.character.as_deref().filter(|_| request.limit).and_then(family);
    let mut add = |item: Item| {
        if !filter.matches(&Candidate::new(&item.text)) {
            return;
        }
        if options.total >= request.offset && options.items.len() < 128 {
            options.items.push(item);
        }
        options.total += 1;
    };
    match request.kind {
        Kind::Character => {
            let mut characters = names.iter().collect::<Vec<_>>();
            characters.sort_unstable();
            for character in characters {
                let text = format!("{} {}", character, alias(model, character));
                add(Item {
                    uses_goal: false,
                    row: None,
                    character: Some(character.clone()),
                    text: text.trim_end().to_owned(),
                });
            }
        }
        Kind::Npc | Kind::Think => {
            let npc = matches!(request.kind, Kind::Npc);
            let name = if npc { "NpcParam" } else { NPC_THINK_PARAM };
            let Some(doc) = p.parts.get::<ParamBanks>().ok().and_then(|b| b.primary.get(name)) else {
                return Ok(options);
            };
            let users = held
                .book
                .goal
                .filter(|_| !npc)
                .and_then(|goal| p.parts.get::<ParamBanks>().ok().map(|b| crate::sim::users_of(b, goal)))
                .unwrap_or_default();
            for (row, &uid) in doc.param().rows().iter().zip(doc.rows()) {
                if row.id < 0 || npc && row.id == 0 {
                    continue;
                }
                let character = LuaNpc::character_of(row.id, names);
                if let Some(only) = family_limit {
                    if !character.as_deref().and_then(family).is_some_and(|s| only.eq_ignore_ascii_case(s)) {
                        continue;
                    }
                }
                let mut text = label(row.id, row.name.as_deref());
                if npc {
                    let Some(chr) = &character else {
                        continue;
                    };
                    text = format!("{text} {chr} {}", alias(model, chr)).trim_end().to_owned();
                }
                let uses_goal = users.iter().any(|(id, _)| *id == row.id);
                add(Item { uses_goal, row: Some(uid), character, text });
            }
        }
    }
    Ok(options)
}
