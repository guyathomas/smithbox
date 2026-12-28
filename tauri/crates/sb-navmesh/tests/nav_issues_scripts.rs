//! Issues on the maps deliberately damaged by MaptoolsNavRulesScripts.cs.

mod common;

use common::*;
use sb_navmesh::nav_model::NavigationMap;
use sb_navmesh::nav_rules;
use serde_json::json;
use std::collections::BTreeMap;
fn check_issues(world: &str) {
    let read = |id: &str| {
        let mut other = common::world(world);
        other
            .nva
            .entries11
            .iter_mut()
            .flat_map(|section| section.entries.first_mut())
            .for_each(|entry| entry.unk00 += 7);
        NavigationMap::new(id, other.nva, other.files, Vec::new(), other.profile)
    };
    for (i, line) in lines(&format!("nav_rules/{world}.issues.jsonl")).iter().enumerate() {
        let mut map = common::world(world);
        line["Changes"].as_array().unwrap().iter().for_each(|change| spoil(&mut map, change));
        let others: BTreeMap<_, _> = (map.nvcs.iter().map(|nvc| nvc.opposite(&map.map_id).to_owned()))
            .filter(|_| line["HasNeighbours"] == true)
            .map(|id| (id.clone(), read(&id)))
            .collect();
        let issues = nav_rules::validate(&map, |id| others.get(id)).unwrap();
        let mut codes = BTreeMap::<_, usize>::new();
        let texts = issues.iter().map(|issue| {
            *codes.entry(format!("{:?}", issue.code)).or_default() += 1;
            let text = |value: Option<String>| value.unwrap_or_default();
            format!(
                "{:?} {:?} {} {} {} {} {} {} {}",
                issue.severity,
                issue.code,
                issue.file,
                issue.args.join(","),
                text(issue.map_id.clone()),
                text(issue.name_id.map(|id| id.to_string())),
                text(issue.face.map(|face| face.to_string())),
                text(issue.gate.map(|gate| gate.to_string())),
                text(issue.room.map(|room| room.to_string())),
            )
        });
        let texts: Vec<_> = texts.collect();
        assert_eq!(json!(codes), line["Codes"], "{world} {i}: {line} {texts:#?}");
        assert_eq!(json!(texts[texts.len().saturating_sub(3)..]), line["Some"], "{world} {i}");
        assert_eq!(json!(Hash::of(texts.join("\n").as_bytes())), line["Hash"], "{world} {i}: {texts:#?}");

        // The game's own files have them too
        let mut inherited = issues.clone();
        nav_rules::mark_inherited(&mut inherited, &issues[..issues.len() / 2]);
        let key = |i: usize| (issues[i].code, &issues[i].file, &issues[i].args);
        for (k, issue) in inherited.iter().enumerate() {
            assert_eq!(issue.is_inherited, (0..issues.len() / 2).any(|i| key(i) == key(k)));
        }
    }
}
macro_rules! worlds {
    ($($world:ident),*) => { $(#[test] fn $world() { check_issues(stringify!($world)) })* };
}
worlds!(er, er_tile, nr, db_nt, ac6, ds3, bb, sdt);
