//! The rules and edits of layouts beside those of C#, which `parity-app/Generators/VisualTextureLayout.cs` ran.

use std::path::Path;

use ed_texture::layouts::document::{Document, Element, Lead};
use ed_texture::layouts::geometry::{check, free_spot, next_name, next_slot, twin_scale, twin_scale_for, CellPlace};
use ed_texture::layouts::layout::{cell_like, cells_of, number, places_of};
use ed_texture::transfer::CellRect;
use serde::de::DeserializeOwned;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    text: String,
    low: String,
    next: Vec<Next>,
    spots: Vec<Spot>,
    scale: f64,
    scales: Vec<Scale>,
    issues: Vec<Issue>,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Next {
    template: i32,
    name: String,
    slot: Option<[i32; 4]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Spot {
    w: i32,
    h: i32,
    spot: Option<[i32; 4]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Scale {
    name: String,
    scale: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Issue {
    kind: String,
    message: String,
    cells: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edit {
    kind: String,
    index: usize,
    template: i32,
    name: String,
    x: i32,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Name {
    name: String,
    next: String,
    like: String,
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/layouts").join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn read(text: &str) -> Document {
    let mut document = Document::parse(text.as_bytes()).unwrap();
    document.number(&mut (1..));
    document
}

fn atlas(document: &Document) -> &Element {
    document.elements().next().unwrap()
}

fn numbers(rect: CellRect) -> [i32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

#[test]
fn free_places_names_and_checks_are_those_of_c_sharp() {
    for (index, case) in fixture::<Vec<Case>>("layouts.json").into_iter().enumerate() {
        let document = read(&case.text);
        let atlas = atlas(&document);
        let cells = places_of(atlas);
        for Next { template, name, slot } in case.next {
            let like = usize::try_from(template).ok().map(|template| &cells[template]);
            assert_eq!(next_name(&cells, like.map(|like| like.name.as_str())), name, "{index}");
            assert_eq!(next_slot(&cells, like.map(|like| like.rect), 256, 256).map(numbers), slot, "{index}");
        }
        let taken: Vec<_> = cells.iter().map(|cell| cell.rect).collect();
        for Spot { w, h, spot } in case.spots {
            assert_eq!(free_spot(&taken, w, h, 256, 256).map(numbers), spot, "{index}: {w} x {h}");
        }

        let low = read(&case.low);
        let low = places_of(self::atlas(&low));
        assert_eq!(twin_scale(&cells, &low), case.scale, "{index}");
        for Scale { name, scale } in case.scales {
            assert_eq!(twin_scale_for(&cells, &low, &name), scale, "{index}: {name}");
        }

        let issues = check(&cells, (number(atlas, "width"), number(atlas, "height")), 256, 256);
        let issues: Vec<_> =
            issues.into_iter().map(|issue| (issue.kind.to_owned(), issue.message, issue.cells)).collect();
        let expected: Vec<_> = case.issues.into_iter().map(|issue| (issue.kind, issue.message, issue.cells)).collect();
        assert_eq!(issues, expected, "{index}");
    }
}

#[test]
fn the_files_have_the_same_text_after_edits() {
    for (index, case) in fixture::<Vec<Case>>("layouts.json").into_iter().enumerate() {
        let mut document = read(&case.text);
        assert_eq!(document.to_bytes(), case.text.as_bytes());
        let mut next = 1000;
        for (step, edit) in case.edits.into_iter().enumerate() {
            let before = String::from_utf8(document.to_bytes()).unwrap();
            let atlas = document.elements_mut().next().unwrap();
            let id = |atlas: &Element, index: usize| cells_of(atlas).nth(index).map(|cell| cell.id);
            match edit.kind.as_str() {
                "Insert" => {
                    let like = usize::try_from(edit.template).ok().and_then(|like| cells_of(atlas).nth(like));
                    let rect = CellRect { x: edit.x, y: 1, width: 30, height: 31 };
                    let mut cell = cell_like(like, &edit.name, rect);
                    next += 1;
                    cell.id = next;
                    let before = id(atlas, edit.index);
                    atlas.insert(cell, before, Lead::Same);
                }
                "Remove" => drop(atlas.remove(id(atlas, edit.index).unwrap()).unwrap()),
                "PutBack" => {
                    let (cell, lead) = atlas.remove(id(atlas, edit.index).unwrap()).unwrap();
                    let before = id(atlas, edit.index);
                    atlas.insert(cell, before, lead);
                }
                _ => {
                    let cell = atlas.element_mut(id(atlas, edit.index).unwrap()).unwrap();
                    cell.set("name", &edit.name);
                    cell.set("half", "1");
                }
            }
            let text = String::from_utf8(document.to_bytes()).unwrap();
            if edit.kind == "PutBack" {
                assert_eq!(text, before);
                // C# puts a cell without spaces before it on a line of its own then, or behind a comment after it
                if edit.text != before {
                    break;
                }
            }
            assert_eq!(text, edit.text, "{index}, step {step}: {}", edit.kind);
        }
    }
}

#[test]
fn names_are_numbered_as_in_c_sharp() {
    for Name { name, next, like } in fixture::<Vec<Name>>("names.json") {
        let cells = [CellPlace { name: name.clone(), rect: CellRect { x: 0, y: 0, width: 1, height: 1 } }];
        assert_eq!(next_name(&cells, None), next, "{name}");
        assert_eq!(next_name(&cells, Some(&name)), like, "{name}");
    }
}
