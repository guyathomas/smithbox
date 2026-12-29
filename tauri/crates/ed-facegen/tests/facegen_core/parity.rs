use std::collections::BTreeMap;
use std::sync::Arc;

use ed_facegen::facegen_core::*;
use ed_preview::composition::{FieldRow, Sex};
use sb_contract::Shared;
use sb_io::random::Random;
use sb_settings::Localization;

use super::world::{csharp, Case, Folder, World};

const LANGUAGE: &str = "English";

/// The texts of C#, which was in English.
pub fn words() -> Arc<Localization> {
    let shared = Shared::default();
    sb_settings::load_from(&shared, &Folder::new().0);
    let words = shared.get::<Localization>();
    assert_eq!(words.language, LANGUAGE);
    words
}

/// Runs a check for every game, beside each other as they take a while to open.
fn every_game(check: impl Fn(&Case, &FaceParams) + Sync) {
    let fixture = csharp();
    assert_eq!(fixture.games.len(), 8);
    std::thread::scope(|scope| {
        for case in &fixture.games {
            let check = &check;
            scope.spawn(move || check(case, &World::new(case).params()));
        }
    });
}

fn user_label(user: &FaceUser) -> String {
    format!("{} {}", user.doc.name, row_label(user.row()))
}

fn texts(values: &[(String, f64)]) -> Vec<String> {
    values.iter().map(|(field, value)| format!("{field}={value}")).collect()
}

fn groups(params: &FaceParams, param: &str, words: &Localization) -> Vec<FieldGroup> {
    params.groups(params.named(param).unwrap(), LANGUAGE, words)
}

#[test]
fn users_and_issues() {
    every_game(|case, params| {
        let game = &case.game;
        assert_eq!(params.referenced().unwrap().name, case.referenced);
        let users = params.users();
        let found: BTreeMap<_, Vec<_>> = users
            .counts()
            .into_iter()
            .map(|(face, count)| {
                assert_eq!(users.of(face).len(), count);
                (face, users.of(face).iter().map(user_label).collect())
            })
            .collect();
        // C# has the params in the order of its dictionary
        let sorted = |mut users: Vec<String>| {
            users.sort();
            users
        };
        let ordered = |users: &BTreeMap<i32, Vec<String>>| {
            users.iter().map(|(face, users)| (*face, sorted(users.clone()))).collect::<Vec<_>>()
        };
        assert_eq!(ordered(&found), ordered(&case.users), "{game}");
        let missing = users.missing.iter().map(|user| format!("{} {}", user_label(user), user.face)).collect();
        assert_eq!(sorted(missing), sorted(case.missing.clone()), "{game}");

        let check = FaceCheck::run(params);
        let line = |issue: &Issue| {
            let row = row_label(FieldRow::new(issue.doc.param(), issue.index).unwrap());
            let face = issue.face.unwrap_or(-1);
            format!("{:?} {} {row}: {} {face}", issue.kind, issue.doc.name, issue.detail)
        };
        assert_eq!(check.issues.iter().map(line).collect::<Vec<_>>(), case.issues, "{game}");
        assert_eq!((check.faces, check.unused), (case.all, case.unused_faces), "{game}");
    });
}

#[test]
fn fields() {
    let words = words();
    every_game(|case, params| {
        for faces in &case.faces {
            let doc = params.named(&faces.param).unwrap();
            let line = |field: &LayoutField| {
                let kind = match field.kind {
                    FieldKind::Slider => "Slider",
                    FieldKind::Color => "Color",
                    FieldKind::Other => "Field",
                };
                let [green, blue] = field.green_blue.clone().unwrap_or_default();
                format!("{kind} {} {green} {blue}", field.name)
            };
            let groups = groups(params, &faces.param, &words);
            let found: Vec<_> = groups.iter().map(|g| (&g.title, g.fields.iter().map(line).collect())).collect();
            let expected: Vec<(_, Vec<_>)> = faces.groups.iter().map(|g| (&g.title, g.fields.clone())).collect();
            assert_eq!(found, expected, "{} {}", case.game, faces.param);

            let captions = Captions::of(params);
            let names: Vec<_> = groups.iter().flat_map(|group| &group.fields).flat_map(LayoutField::names).collect();
            let found =
                names.iter().filter_map(|name| Some((name.to_string(), captions.get(params, name)?.to_owned())));
            assert_eq!(found.collect::<BTreeMap<_, _>>(), faces.captions.clone().into_iter().collect());

            assert_eq!(doc.param().rows().len(), faces.modified.len());
            for (row, expected) in FieldRow::all(doc.param()).zip(&faces.modified) {
                let vanilla = params.vanilla(doc, row.id());
                let columns = doc.param().columns().iter();
                let names = columns.map(|column| doc.param().field(column).unwrap().internal_name.as_str());
                let found: Vec<_> = names.filter(|name| differs(row, vanilla, name)).collect();
                assert_eq!(&found, expected);
            }
        }
    });
}

#[test]
fn files() {
    let words = words();
    let fixture = csharp();
    let faces: Vec<_> =
        fixture.files.iter().map(|text| FaceFile::from_json(text.as_bytes(), &words).unwrap()).collect();
    for (face, text) in faces.iter().zip(&fixture.files) {
        assert_eq!(face.to_json().unwrap(), text.replace('\n', sb_settings::json::NEWLINE));
    }
    every_game(|case, params| {
        let mut count = 0;
        // Two faces for each param
        let of_game = faces.iter().filter(|face| face.game == case.game);
        for (expected, index) in of_game.zip([1, 7].into_iter().cycle()) {
            let doc = params.named(&expected.param).unwrap();
            let row = FieldRow::new(doc.param(), index).unwrap();
            let groups = groups(params, &expected.param, &words);
            let mut face = FaceFile::of_row(params, doc, row, &case.game, &expected.name, &groups);
            assert_eq!(face.saved.len(), "2024-05-06T07:08:09.123456+01:00".len(), "{}", face.saved);
            face.saved.clone_from(&expected.saved);
            // The last bits of the sums can differ
            for (found, expected) in [(&mut face.shape, &expected.shape), (&mut face.texture, &expected.texture)] {
                let (Some(found), Some(expected)) = (found.as_mut(), expected) else { continue };
                assert_eq!(found.len(), expected.len());
                for (found, expected) in found.iter_mut().zip(expected) {
                    assert!((*found - expected).abs() < 1e-4, "{found} {expected}");
                    *found = *expected;
                }
            }
            assert_eq!(&face, expected, "{}", case.game);
            count += 1;
        }
        assert_eq!(count, case.faces.len() * 2);
    });
}

#[test]
fn imports() {
    let words = words();
    let files = csharp().files;
    let files: Vec<_> = files.iter().map(|text| FaceFile::from_json(text.as_bytes(), &words).unwrap()).collect();
    every_game(|case, params| {
        for faces in &case.faces {
            let doc = params.named(&faces.param).unwrap();
            let groups = groups(params, &faces.param, &words);
            assert!(faces.imports.len() >= files.len());
            for import in &faces.imports {
                let [shape, colors, parts, other] = import.options;
                let options = ImportOptions { shape, colors, parts, other };
                let file = &files[import.file];
                let plan = ImportPlan::new(params, doc, file, &case.game, options, &groups, &words);
                let title = format!("{} to {} {}", file.name, case.game, faces.param);
                assert_eq!(texts(&plan.values), import.values, "{title}");
                assert_eq!(plan.notes, import.notes, "{title}");
            }
        }
    });
}

#[test]
fn random_faces() {
    let words = words();
    every_game(|case, params| {
        for faces in &case.faces {
            let doc = params.named(&faces.param).unwrap();
            let groups = groups(params, &faces.param, &words);
            for case in &faces.random {
                let options = RandomiseOptions {
                    strength: case.strength,
                    around_current: case.around_current,
                    parts: case.parts,
                    colors: case.colours,
                    locked_groups: case.locked.clone(),
                };
                let mut random = Random::new(case.seed);
                for ((index, sex), expected) in [(1, Sex::Male), (8, Sex::Female)].into_iter().zip(&case.faces) {
                    let row = FieldRow::new(doc.param(), index).unwrap();
                    let found = randomise(params, row, sex, &groups, &options, &mut random);
                    assert_eq!(&texts(&found), expected, "{} {options:?}", faces.param);
                }
            }
        }
    });
}

#[test]
fn reading_files() {
    let words = words();
    for case in csharp().loads {
        let found = FaceFile::from_json(case.text.as_bytes(), &words);
        assert_eq!(found.is_ok(), case.read, "{}: {found:?}", case.text);
        match found {
            Ok(face) => {
                assert_eq!((Some(face.name), face.shape, Some(face.fields)), (case.name, case.shape, case.fields));
            }
            Err(error) => {
                let expected = case.error.unwrap();
                assert!(expected.is_empty() || error.message == expected, "{}: {}", case.text, error.message);
            }
        }
    }
}

#[test]
fn names_of_new_files() {
    let folder = Folder::new();
    for case in csharp().names {
        let path = new_path(&folder.0, &case.name);
        assert_eq!(path.file_name().unwrap().to_str().unwrap(), case.file);
        std::fs::write(path, "").unwrap();
    }
    for (path, expected) in [
        ("/a/b.face.json", "/a/b.face.json"),
        ("/a/b.FACE.JSON", "/a/b.FACE.JSON"),
        ("/a/b.json", "/a/b.face.json"),
        ("/a.b/c", "/a.b/c.face.json"),
    ] {
        assert_eq!(with_extension(path.into()), std::path::PathBuf::from(expected));
    }
}
