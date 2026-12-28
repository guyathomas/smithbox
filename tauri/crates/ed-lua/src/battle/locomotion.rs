//! Alias names win, including names supplied by shared animation sets.
//! Only unnamed roles fall back to the newer or DS1-era animation IDs.
use sb_project::project_model::{animation_sets, AliasType, Aliases};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub(super) struct Locomotion {
    pub idle: i64,
    pub forward: i64,
    pub back: i64,
    pub left: i64,
    pub right: i64,
    pub run: i64,
    pub turn: [i64; 4],
}

fn alias_clips(aliases: &Aliases, character: &str) -> HashMap<String, i64> {
    let mut names = HashMap::new();
    for model in animation_sets(character) {
        let prefix = format!("{model}_a");
        for entry in aliases.list(AliasType::Animations) {
            if !entry.id.get(..prefix.len()).is_some_and(|s| s.eq_ignore_ascii_case(&prefix)) {
                continue;
            }
            let Some((category, sub)) = entry.id[prefix.len()..].split_once('_') else { continue };
            let scale = if sub.len() == 6 { 1_000_000 } else { 10_000 };
            let (Ok(category), Ok(sub)) = (category.parse::<i64>(), sub.parse::<i64>()) else { continue };
            let Some(id) = category.checked_mul(scale).and_then(|c| c.checked_add(sub)) else { continue };
            names.entry(entry.name.to_ascii_lowercase()).or_insert(id);
        }
    }
    names
}

impl Locomotion {
    pub fn new(aliases: &Aliases, name: &str, has: impl Fn(i64) -> bool) -> Self {
        let by_name = alias_clips(aliases, name);
        let find = |new: i64, old: i64, names: &[&str]| {
            names.iter().find_map(|&name| by_name.get(name).copied()).unwrap_or_else(|| {
                if !has(new) && has(old) {
                    old
                } else {
                    new
                }
            })
        };
        Self {
            idle: 0,
            forward: find(2000, 200, &["walk front battle", "walk front default", "walk front"]),
            back: find(2001, 201, &["walk back battle", "walk back default", "walk back"]),
            left: find(2002, 202, &["walk left battle", "walk left default", "walk left"]),
            right: find(2003, 203, &["walk right battle", "walk right default", "walk right"]),
            run: find(2100, 500, &["run battle", "run default", "run"]),
            turn: [
                find(5000, 602, &["turn battle left 90", "turn default left 90"]),
                find(5001, 603, &["turn battle right 90", "turn default right 90"]),
                find(5002, 604, &["turn battle left 180", "turn default left 180"]),
                find(5003, 605, &["turn battle right 180", "turn default right 180"]),
            ],
        }
    }
}
