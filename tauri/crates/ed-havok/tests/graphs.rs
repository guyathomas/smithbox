//! Where the Graph windows of the Behavior Editor put the states, compared with the C# app.

use std::path::Path;

use ed_havok::behavior_core;
use ed_havok::bhv_ui::graph_layout::{self, Layout, Limits};
use serde::de::DeserializeOwned;
use serde::Deserialize;

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/graphs").join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[derive(Deserialize)]
struct Machine {
    links: Vec<Vec<usize>>,
    start: Option<usize>,
    places: Vec<(f32, f32)>,
}

#[test]
fn state_machines_are_laid_out_as_in_the_csharp_app() {
    for (seed, machine) in fixture::<Vec<Machine>>("machines.json").iter().enumerate() {
        let links = machine.links.iter().enumerate();
        let links: Vec<_> = links.flat_map(|(from, targets)| targets.iter().map(move |to| (from, *to))).collect();
        let places = behavior_core::lay_out(machine.links.len(), &links, machine.start);
        assert_eq!(places, machine.places, "state machine {seed}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    links: Vec<Vec<usize>>,
    focus: usize,
    steps: usize,
    places: Vec<(usize, usize, usize)>,
    hidden_states: usize,
    pairs: Vec<(usize, usize)>,
    hidden_links: usize,
}

#[test]
fn files_of_armored_core_are_laid_out_as_in_the_csharp_app() {
    let files = fixture::<Vec<File>>("bhv.json");
    assert!(files.iter().any(|file| file.hidden_states > 0) && files.iter().any(|file| file.hidden_links > 0));
    for (seed, file) in files.into_iter().enumerate() {
        let layout =
            graph_layout::lay_out(&file.links, Some(file.focus), file.steps, Limits { states: 60, links: 100 });
        let expected = Layout {
            places: file.places.into_iter().map(|(state, column, row)| (state, (column, row))).collect(),
            hidden_states: file.hidden_states,
            links: file.pairs,
            hidden_links: file.hidden_links,
        };
        assert_eq!(layout, expected, "file {seed}");
    }
}
