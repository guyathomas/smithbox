//! The parts of maps that the actors of a cutscene are. They tell what an actor looks like.
//!
//! An actor has the name of its part in Dark Souls III, Sekiro and Nightreign. In Elden Ring most are the part with a 9 as the
//! first digit of the number: `c4750_0000` is `c4750_9000`. The player isn't a part.

use sb_contract::{Result, TaskContext};
use sb_maps::read::{entries, find_map, maps, open_map, MapFile, MapReader};
use sb_msb::MsbEntry;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;

use super::paths::has_shape;

/// The part of a map that an actor is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastEntry {
    pub map: String,
    pub part: String,
    /// -1 without one, like the other.
    pub npc_param: i32,
    pub chara_init: i32,
}

/// The names that the part of an actor can have, the more likely one first.
pub fn part_names(actor: &str) -> Vec<String> {
    let mut names = vec![actor.to_owned()];
    // Maps have people that are nobody's actor as c0000_9000
    let is_other_character = is_character(actor) && has_shape(actor, "c0000_0000") && !actor.starts_with("c0000_");
    if is_other_character && actor.as_bytes()[6] != b'9' {
        names.push(format!("{}9{}", &actor[..6], &actor[7..]));
    }
    names
}

fn is_character(actor: &str) -> bool {
    actor.starts_with('c') && actor.get(..6).is_some_and(|start| has_shape(start, "c0000_"))
}

/// Which of the maps can have the parts of a cutscene: the one that is shown with it, then all of its area and block.
pub fn candidate_maps(maps: &[&str], cutscene: &str, shown: Option<&str>) -> Vec<String> {
    let shown = shown.and_then(|shown| maps.iter().find(|map| map.eq_ignore_ascii_case(shown)));
    let mut found: Vec<_> = shown.into_iter().map(|map| (*map).to_owned()).collect();
    let block = cutscene.get(..7).filter(|start| start.starts_with('s') && has_shape(start, "s00_00_"));
    if let Some(block) = block {
        let block = format!("m{}", &block[1..]);
        let is_in_block = |map: &str| map.get(..7).is_some_and(|start| start.eq_ignore_ascii_case(&block));
        let is_shown = |map: &str| shown.is_some_and(|shown| shown.eq_ignore_ascii_case(map));
        let mut others: Vec<_> = maps.iter().filter(|map| is_in_block(map) && !is_shown(map)).collect();
        others.sort_by_cached_key(|map| map.to_ascii_uppercase());
        found.extend(others.into_iter().map(|map| (*map).to_owned()));
    }
    found
}

/// The enemy in one of the maps that an actor is. `None` for the player, for objects, and for one that no map has.
pub fn find(maps: &[(String, MapFile)], actor: &str) -> Option<CastEntry> {
    if !is_character(actor) {
        return None;
    }
    part_names(actor).iter().find_map(|name| {
        maps.iter().find_map(|(map, file)| {
            let is_it =
                |part: &&dyn MsbEntry| part.name().eq_ignore_ascii_case(name) && part.kind().name.contains("Enemy");
            let part = entries(file.parts()).find(is_it)?;
            Some(CastEntry {
                map: map.clone(),
                part: part.name().to_owned(),
                npc_param: number(part, ["NPCParamID", "NpcParamId"]),
                chara_init: number(part, ["CharaInitID", "CharaInitParamId"]),
            })
        })
    })
}

/// The first of these fields that a part has. Which one depends on the game.
pub(crate) fn number(part: &dyn MsbEntry, names: [&str; 2]) -> i32 {
    let fields = part.object_type();
    let index = names.iter().find_map(|name| fields.fields.iter().position(|field| field.name == *name));
    let number = index.and_then(|index| part.get_at(index)?.as_integer()?.try_into().ok());
    number.unwrap_or(-1)
}

/// Reads the maps that can have the parts of a cutscene. Those that the Map Editor has open come with their unsaved edits.
pub fn read_maps(cx: &TaskContext, cutscene: &str, shown: Option<&str>) -> Result<Vec<(String, MapFile)>> {
    let (reader, wanted, text) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let text = super::bank::text_of(project);
        let reader = MapReader::new(model, &project.shared.get::<Settings>(), &text);
        let names: Vec<_> = maps(model).into_iter().map(|map| map.name).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let names = candidate_maps(&names, cutscene, shown);
        let wanted = names.iter().filter_map(|name| Some((find_map(model, name)?, open_map(project, name))));
        Ok((reader, wanted.collect::<Vec<_>>(), text))
    })?;
    let mut read = Vec::new();
    for (map, open) in wanted {
        cx.check()?;
        match reader.read_open_or_saved(&map, open.as_deref()) {
            Ok(file) => read.push((map.name, file)),
            Err(error) => tracing::error!("{} {error}", text("CUTSCENE_Cast_Msb_Failed", &[&map.name])),
        }
    }
    Ok(read)
}
