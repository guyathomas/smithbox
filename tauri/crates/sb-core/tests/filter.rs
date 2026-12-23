//! The filter of the lists against `EditorFilters.cs` (`parity-app/Generators/CoreProps.cs`).

use std::cell::Cell;

use sb_contract::list::VanillaStatus;
use sb_core::filter::{Candidate, Filter};
use serde_json::Value;

fn status(name: &str) -> VanillaStatus {
    match name {
        "None" => VanillaStatus::None,
        "NoVanilla" => VanillaStatus::NoVanilla,
        "Unchanged" => VanillaStatus::Unchanged,
        "Modified" => VanillaStatus::Modified,
        "Added" => VanillaStatus::Added,
        other => panic!("{other}"),
    }
}

#[test]
fn matches_what_the_csharp_matches() {
    let file: Value = serde_json::from_str(include_str!("fixtures/props/filter.json")).unwrap();
    let entries = file["Entries"].as_array().unwrap();
    let text = |value: &Value, key: &str| value[key].as_str().unwrap().to_owned();
    let mut wrong = Vec::new();
    for case in file["Searches"].as_array().unwrap() {
        let search = text(case, "Search");
        let filter = Filter::parse(&search, case["Exact"].as_bool().unwrap());
        assert_eq!(filter.has_status_term(), case["HasStatus"].as_bool().unwrap(), "{search:?}");
        let alternates = filter.clone().with_alternates(|term| {
            (term.len() == 4 && term.bytes().all(|b| b.is_ascii_digit()))
                .then(|| format!("{}_{}", &term[..2], &term[2..]))
        });
        let row = |filter: &Filter, change: &dyn Fn(Candidate) -> Candidate| -> String {
            let one = |entry: &Value| {
                let (name, alias, more) = (text(entry, "Text"), text(entry, "Alias"), text(entry, "Secondary"));
                filter.matches(&change(Candidate::new(&name).alias(&alias).secondary(&more)))
            };
            entries.iter().map(|entry| if one(entry) { '1' } else { '0' }).collect()
        };
        let with_status: String = entries
            .iter()
            .map(|entry| {
                let (name, alias, more) = (text(entry, "Text"), text(entry, "Alias"), text(entry, "Secondary"));
                let ask = || status(entry["Status"].as_str().unwrap());
                let candidate = Candidate::new(&name).alias(&alias).secondary(&more).status(&ask);
                if filter.matches(&candidate) {
                    '1'
                } else {
                    '0'
                }
            })
            .collect();
        for (kind, found) in [
            ("Plain", row(&filter, &|c| c)),
            ("Split", row(&filter, &|c| c.split_text().split_alias())),
            ("Status", with_status),
            ("Alternate", row(&alternates, &|c| c.split_text())),
        ] {
            if found != case[kind].as_str().unwrap() {
                wrong.push(format!("{search:?} exact {} {kind}: {found} for {}", case["Exact"], case[kind]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_status_is_asked_once_and_only_when_needed() {
    let asked = Cell::new(0);
    let ask = || {
        asked.set(asked.get() + 1);
        VanillaStatus::Modified
    };
    let candidate = Candidate::new("c1000").status(&ask);
    assert!(Filter::parse("c10", false).matches(&candidate));
    assert_eq!(asked.get(), 0);
    assert!(Filter::parse("added|modified+c10", false).matches(&candidate));
    assert_eq!(asked.get(), 1);
}
