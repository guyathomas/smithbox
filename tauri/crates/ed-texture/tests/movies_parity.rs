//! Movies beside those of C#, which `parity-app/Generators/VisualTextureGfxUi.cs` ran.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::{from_base64, hash};
use ed_texture::movies::config::{MovieConfiguration, Substitute};
use ed_texture::movies::edit::{change, MovieEdit};
use ed_texture::movies::icons::{describe, inject, pages};
use ed_texture::movies::images::stem;
use ed_texture::movies::movie::{Movie, ROOT};
use ed_texture::movies::scene::{build, name_path, MovieFrames, Node};
use sb_gfx::Gfx;
use sb_io::SoulsFile;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/movies").join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn read(text: &str) -> Movie {
    Movie::new(Gfx::from_bytes(&from_base64(text)).unwrap())
}

fn bytes(movie: &Movie) -> Vec<u8> {
    movie.to_gfx().to_bytes().unwrap()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    movie: String,
    uses: BTreeMap<i32, u32>,
    labels: Vec<String>,
    scenes: Vec<Scene>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Scene {
    root: u32,
    sprites: BTreeMap<i32, u32>,
    nodes: Vec<ExpectedNode>,
    drawn: Vec<usize>,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ExpectedNode {
    parent: i32,
    depth: u16,
    character: i32,
    path: String,
    clip_depth: i32,
    hidden: bool,
    keyframes: u32,
    world: [f32; 6],
    mult: [f32; 4],
    add: [f32; 4],
    bounds: Option<[f32; 4]>,
    world_bounds: Option<[f32; 4]>,
    drawn: bool,
    shows: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edit {
    node: usize,
    kind: String,
    value: f32,
    name: String,
    whole: bool,
    after: String,
}

fn is_near(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1e-3 + 1e-5 * a.abs())
}

fn path_of(nodes: &[Node], index: usize) -> Vec<u32> {
    let mut path = vec![nodes[index].origin];
    let mut parent = nodes[index].parent;
    while let Some(index) = parent {
        path.insert(0, nodes[index as usize].origin);
        parent = nodes[index as usize].parent;
    }
    path
}

#[test]
fn scenes_and_edits_are_those_of_the_original() {
    for (number, case) in fixture::<Vec<Case>>("movies.json").iter().enumerate() {
        let movie = read(&case.movie);
        let before = bytes(&movie);
        assert!(before == from_base64(&case.movie), "{number}");
        for id in 0..12 {
            assert_eq!(movie.uses(id), case.uses.get(&id).copied().unwrap_or_default(), "{number}: {id}");
        }
        let labels: Vec<_> = movie.labels(ROOT).iter().map(|(_, frame, of)| format!("{frame} {}", of.name)).collect();
        assert_eq!(labels, case.labels);

        for scene in &case.scenes {
            let place = format!("{number}, frame {}", scene.root);
            let frames = MovieFrames { root: scene.root, sprites: scene.sprites.clone() };
            let nodes = build(&movie, &frames);
            assert_eq!(nodes.len(), scene.nodes.len(), "{place}");
            for (index, (node, expected)) in nodes.iter().zip(&scene.nodes).enumerate() {
                let place = format!("{place}, {index}");
                assert_eq!(node.parent.map_or(-1, |parent| parent as i32), expected.parent, "{place}");
                assert_eq!((node.depth, node.character), (expected.depth, expected.character), "{place}");
                assert_eq!(name_path(&nodes, node), expected.path, "{place}");
                assert_eq!(node.clip_depth.map_or(-1, i32::from), expected.clip_depth, "{place}");
                assert_eq!((node.hidden, node.keyframes), (expected.hidden, expected.keyframes), "{place}");
                assert_eq!((node.drawn, node.shows), (expected.drawn, expected.shows), "{place}");
                assert!(is_near(&node.world, &expected.world), "{place}: {:?} {:?}", node.world, expected.world);
                assert!(is_near(&node.mult, &expected.mult) && is_near(&node.add, &expected.add), "{place}");
                assert_eq!(node.bounds, expected.bounds, "{place}");
                let (shown, expected) = (node.world_bounds.as_ref(), expected.world_bounds.as_ref());
                let (shown, expected) = (shown.map_or(&[][..], |of| of), expected.map_or(&[][..], |of| of));
                assert!(is_near(shown, expected), "{place}: {shown:?} {expected:?}");
            }
            let drawn = (0..nodes.len()).filter(|index| nodes[*index].drawn && nodes[*index].bounds.is_some());
            assert_eq!(drawn.collect::<Vec<_>>(), scene.drawn, "{place}");

            for edit in &scene.edits {
                let Edit { kind, value, name, whole, .. } = edit;
                let args = match kind.as_str() {
                    "Move" => json!({ "kind": kind, "x": value, "y": value / 2.0, "whole": whole }),
                    "X" | "Y" => json!({ "kind": kind, "value": value, "whole": whole }),
                    "Multiply" | "Add" => json!({ "kind": kind, "channel": 2, "value": *value as i32 }),
                    "Name" => json!({ "kind": kind, "value": name }),
                    _ => json!({ "kind": kind, "value": value }),
                };
                let args: MovieEdit = serde_json::from_value(args).unwrap();
                let mut edited = movie.clone();
                let mut change = change(&movie, &frames, &path_of(&nodes, edit.node), &args).unwrap();
                if let Some(change) = &mut change {
                    change.flip(&mut edited).unwrap();
                }
                assert_eq!(hash(&bytes(&edited)), edit.after, "{place}: {args:?} of {}", edit.node);
                if let Some(change) = &mut change {
                    change.flip(&mut edited).unwrap();
                }
                assert!(bytes(&edited) == before, "{place}: {args:?}");
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct IconCase {
    movie: String,
    pages: Vec<i32>,
    icons: Vec<Icon>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Icon {
    id: i32,
    has_page: bool,
    shows: bool,
    problem: String,
    is_empty: bool,
    after: String,
}

#[test]
fn icons_get_into_their_pages_as_in_the_original() {
    for (number, case) in fixture::<Vec<IconCase>>("icons.json").iter().enumerate() {
        let movie = read(&case.movie);
        let before = bytes(&movie);
        let found = pages(&movie);
        assert_eq!(found.iter().map(|page| page.page).collect::<Vec<_>>(), case.pages);
        for icon in &case.icons {
            let place = format!("{number}: {}", icon.id);
            assert_eq!(describe(&movie, &found, icon.id), (icon.has_page, icon.shows), "{place}");
            let mut edited = movie.clone();
            let change = match inject(&movie, icon.id) {
                Err(problem) => {
                    assert_eq!(problem, icon.problem, "{place}");
                    continue;
                }
                Ok(change) => change,
            };
            assert_eq!((change.is_none(), ""), (icon.is_empty, icon.problem.as_str()), "{place}");
            let Some(mut change) = change else { continue };
            change.flip(&mut edited).unwrap();
            assert_eq!(hash(&bytes(&edited)), icon.after, "{place}");
            assert_eq!(describe(&edited, &found, icon.id), (true, true), "{place}");
            change.flip(&mut edited).unwrap();
            assert!(bytes(&edited) == before, "{place}");
            // Again, after it was undone
            change.flip(&mut edited).unwrap();
            assert_eq!(hash(&bytes(&edited)), icon.after, "{place}");
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Substitutes {
    entries: Vec<[String; 2]>,
    names: Vec<Name>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Name {
    name: String,
    stem: String,
    substitute: Option<String>,
}

#[test]
fn substitutes_are_found_as_in_the_original() {
    let Substitutes { entries, names } = fixture("substitutes.json");
    let entry = |[placeholder, substitute]: [String; 2]| Substitute { placeholder, substitute };
    let config = MovieConfiguration::new(entries.into_iter().map(entry).collect());
    for Name { name, stem: expected, substitute } in names {
        assert_eq!(stem(&name), expected);
        assert_eq!(config.substitute(&name), substitute.as_deref(), "{name}");
    }
}
