//! `tests/fixtures/composition` is made by `parity-app/Generators/CoreComposition.cs`: for ten games, made-up params with the real
//! lists of files, and what C# makes of them.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ed_param::bank::Bank;
use ed_preview::composition::{model_choices::*, *};
use sb_containers::ReadOptions;
use sb_contract::{Descriptor, ProjectType};
use sb_facegen::solver::Side;
use sb_io::numerics::Matrix4x4;
use sb_params::{Param, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Assets, Settings};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    /// The fixture for each file of the game.
    files: BTreeMap<String, String>,
    params: BTreeMap<String, Vec<RowOf>>,
    rows: Vec<Dressed>,
    loadouts: Vec<Chosen>,
    bare: Vec<Option<Vec<usize>>>,
    slots: Vec<String>,
    common_textures: bool,
    weapons: Vec<Weapon>,
    dummy_places: Option<Vec<Option<Place>>>,
    faces: Vec<Face>,
    choices: Vec<Choice>,
    slider_values: Vec<serde_json::Value>,
    models: Vec<ModelList>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RowOf {
    id: i32,
    name: String,
    fields: BTreeMap<String, f64>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Look {
    /// `name|bone|row of the weapon|binder`
    parts: Vec<String>,
    hidden: Option<Vec<usize>>,
    head: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Dressed {
    id: i32,
    own: Look,
    /// With this sex.
    female: Look,
    is_female: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Chosen {
    is_female: bool,
    parts: BTreeMap<String, String>,
    look: Look,
    extra: Vec<String>,
    with_extra: Look,
    bare_with_extra: Look,
    bare: Look,
    /// The first of `extra` on the row whose ID is ten times the number.
    bare_row: Look,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Place {
    node: String,
    offset: [f32; 16],
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Weapon {
    name: String,
    left: bool,
    equip_param_id: i32,
    title: Option<String>,
    invisible: Option<i32>,
    held: Option<Place>,
    places: Vec<Option<Place>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Face {
    param: String,
    stores_modes: bool,
    rows: Vec<FaceRow>,
    ranges: BTreeMap<String, Option<[f32; 2]>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FaceRow {
    #[serde(rename = "ID")]
    id: i32,
    male: Vec<String>,
    female: Vec<String>,
    shape: Option<Vec<f32>>,
    texture: Option<Vec<f32>>,
    overridden: String,
    shape_overridden: Option<Vec<f32>>,
    texture_overridden: Option<Vec<f32>>,
    fit: Option<FitOf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FitOf {
    fields: Vec<String>,
    shape_rms: f32,
    texture_rms: Option<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Choice {
    field: String,
    female: bool,
    all: Vec<String>,
    values: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ModelList {
    kind: String,
    summary: String,
}

const NO_OVERRIDES: &[(&str, i32)] = &[];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/composition").join(name)
}

/// The project of a case.
struct World {
    case: Case,
    folder: PathBuf,
    model: ProjectModel,
    params: Bank,
    files: CharacterFiles,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    fn new(game: &str) -> Self {
        let case: Case = serde_json::from_slice(&fs::read(fixture(&format!("{game}.json"))).unwrap()).unwrap();
        // Tests run beside each other
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ed-preview-{}-{number}", std::process::id()));
        for (path, name) in &case.files {
            let path = folder.join("game").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::copy(fixture(name), path).unwrap();
        }
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::create_dir_all(folder.join("project")).unwrap();
        let project_type = ProjectType::GAMES.into_iter().find(|game| game.folder() == case.game).unwrap();
        let descriptor = Descriptor {
            project_type,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let (model, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
        let params = Bank::of_params(case.params.iter().map(|(name, rows)| (name.clone(), param(game, name, rows))));
        Self { case, folder, model, params, files: CharacterFiles::default() }
    }

    fn characters(&self) -> Characters<'_> {
        Characters::new(&self.model, Some(&self.params), &self.files, ReadOptions::default())
    }
}

fn param(game: &str, name: &str, rows: &[RowOf]) -> Param {
    let def = fs::read(Assets::path(&format!("PARAM/{game}/Defs/{name}.xml"))).unwrap();
    let def = Arc::new(ParamDef::from_xml(&def, true).unwrap());
    let mut param = Param::from_paramdef(def, false, u64::MAX).unwrap();
    for (index, row) in rows.iter().enumerate() {
        let mut new = param.new_row(row.id, Some(row.name.clone()));
        new.data.fill(0);
        param.add_row(new).unwrap();
        for (field, value) in &row.fields {
            let column = *param.column(field).unwrap();
            let value = Value::F64(*value).convert(column.display_type(), column.is_bit_field()).unwrap();
            param.set_value(index, &column, &value).unwrap();
        }
    }
    param
}

fn sex(is_female: bool) -> Sex {
    if is_female {
        Sex::Female
    } else {
        Sex::Male
    }
}

fn hidden(masks: Option<&Masks>) -> Option<Vec<usize>> {
    masks.map(|masks| (0..masks.len()).filter(|mask| !masks[*mask]).collect())
}

fn look(appearance: &Appearance) -> Look {
    let part = |part: &CharacterPart| {
        let node = part.hand.map_or("", Hand::node);
        let container = part.container.as_ref().map_or("", |file| file.relative());
        format!("{}|{node}|{}|{container}", part.name, part.weapon.unwrap_or(-1))
    };
    Look {
        parts: appearance.parts.iter().map(part).collect(),
        hidden: hidden(appearance.masks.as_ref()),
        head: appearance.head.clone(),
    }
}

/// As the generator makes one.
fn summary(lines: &[String]) -> String {
    let hash = lines
        .join("\n")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    let end = |line: Option<&String>| line.cloned().unwrap_or_default();
    format!("{} {} {} {hash:016x}", lines.len(), end(lines.first()), end(lines.last()))
}

fn assert_place(place: Option<Attachment>, expected: Option<&Place>, what: &str) {
    match (place, expected) {
        (None, None) => {}
        (Some(place), Some(expected)) => {
            assert_eq!(place.node, expected.node, "{what}");
            let numbers = place.offset.rows().map(|row| [row.x, row.y, row.z, row.w]).concat();
            for (number, expected) in numbers.iter().zip(&expected.offset) {
                assert!((number - expected).abs() < 1e-5, "{what}: {number} is not {expected}");
            }
        }
        (place, expected) => panic!("{what}: {place:?} is not {expected:?}"),
    }
}

fn each_game(test: impl Fn(&World) + Sync) {
    std::thread::scope(|scope| {
        for game in ["DES", "DS1", "DS1R", "DS2S", "BB", "DS3", "SDT", "ER", "AC6", "NR"] {
            let test = &test;
            scope.spawn(move || test(&World::new(game)));
        }
    });
}

#[test]
fn characters_wear_what_their_rows_say() {
    each_game(|world| {
        let (characters, game) = (world.characters(), &world.case.game);
        for row in &world.case.rows {
            assert_eq!(look(&characters.of_row(row.id, None)), row.own, "{game} {}", row.id);
            let other = characters.of_row(row.id, Some(sex(row.is_female)));
            assert_eq!(look(&other), row.female, "{game} {} as another", row.id);
        }
        let bare = [None, Some(Sex::Male), Some(Sex::Female)].map(|sex| hidden(characters.bare_masks(sex).as_ref()));
        assert_eq!(bare.as_slice(), world.case.bare, "{game}");
    });
}

#[test]
fn chosen_models_are_put_together() {
    each_game(|world| {
        let (characters, game) = (world.characters(), &world.case.game);
        let slots: Vec<_> = Slot::ALL.iter().map(|slot| summary(&characters.slot_models(*slot))).collect();
        assert_eq!(slots, world.case.slots, "{game}");
        assert_eq!(characters.common_textures().is_some(), world.case.common_textures, "{game}");
        for (number, case) in world.case.loadouts.iter().enumerate() {
            let what = format!("{game} {number}");
            let sex = sex(case.is_female);
            let named = |slot: &Slot| Some((*slot, case.parts.get(&format!("{slot:?}"))?.clone()));
            let loadout = Loadout { sex, parts: Slot::ALL.iter().filter_map(named).collect() };
            let worn = characters.of_loadout(&loadout);
            assert_eq!(look(&worn), case.look, "{what}");
            let extra = || case.extra.iter().map(String::as_str);
            let with_extra = |outfit| look(&characters.with_parts(sex, extra(), outfit));
            assert_eq!(with_extra(Outfit::Wears(&worn)), case.with_extra, "{what}");
            assert_eq!(with_extra(Outfit::Bare), case.bare_with_extra, "{what}");
            assert_eq!(look(&characters.with_parts(sex, [], Outfit::Bare)), case.bare, "{what}");
            let of_row = characters.of_row(number as i32 * 10, Some(sex));
            let on_row = characters.with_parts(sex, extra().take(1), Outfit::Wears(&of_row));
            assert_eq!(look(&on_row), case.bare_row, "{what}");
        }
    });
}

#[test]
fn weapons_are_held_as_in_the_games() {
    each_game(|world| {
        let characters = world.characters();
        for case in &world.case.weapons {
            let what = format!("{} {} left {}", world.case.game, case.name, case.left);
            let part = characters.weapon(&case.name, if case.left { Hand::Left } else { Hand::Right });
            assert_eq!(part.weapon.unwrap_or(-1), case.equip_param_id, "{what}");
            assert_eq!(characters.weapon_name(&case.name), case.title.as_deref(), "{what}");
            assert_eq!(characters.invisible_type(&part), case.invisible, "{what}");
            assert_place(characters.attachment(&part), case.held.as_ref(), &what);
            for (location, place) in WeaponLocation::ALL.into_iter().zip(&case.places) {
                assert_place(characters.placement(&part, location), place.as_ref(), &format!("{what} {location:?}"));
            }
        }
        for (dummy, place) in
            [20, 21, 22, 30, 31, 100, 101, 102, 999].into_iter().zip(world.case.dummy_places.iter().flatten())
        {
            assert_place(characters.placement_at_dummy(dummy), place.as_ref(), &format!("{} {dummy}", world.case.game));
        }
    });
}

fn line(part: &FacePart) -> String {
    let text = |text: &Option<String>| text.clone().unwrap_or_default();
    let fallback = if part.is_fallback { "True" } else { "False" };
    let (model, body) = (text(&part.model), text(&part.body));
    format!("{}|{}|{model}|{fallback}|{body}|{}", part.field, part.value, text(&part.label()))
}

#[test]
fn faces_have_the_models_of_their_values() {
    each_game(|world| {
        let faces = world.characters().faces();
        for case in &world.case.choices {
            let what = format!("{} {} female {}", world.case.game, case.field, case.female);
            let choices = faces.choices(&case.field, sex(case.female));
            let choices: Vec<_> = choices.iter().map(|choice| format!("{}|{}", choice.value, choice.models)).collect();
            assert_eq!(choices, case.all, "{what}");
            let values = [-1, 0, 3, 45, 99, 100, 110, 121, 152, 250, 1000];
            let parts = values.map(|value| line(&faces.part(&case.field, value, sex(case.female))));
            assert_eq!(parts.as_slice(), case.values, "{what}");
        }
        for case in &world.case.faces {
            for row in &case.rows {
                let found = world.characters().row(&case.param, row.id).unwrap();
                for (sex, expected) in [(Sex::Male, &row.male), (Sex::Female, &row.female)] {
                    let parts: Vec<_> = faces.parts(found, sex).iter().map(line).collect();
                    assert_eq!(&parts, expected, "{} {} {}", world.case.game, case.param, row.id);
                }
            }
        }
    });
}

#[test]
fn sliders_shape_a_face_as_in_the_games() {
    each_game(|world| {
        let faces = world.characters().faces();
        for case in &world.case.faces {
            let param = world.params.get(&case.param).unwrap().param();
            assert_eq!(stores_modes(param), case.stores_modes);
            for (field, range) in &case.ranges {
                let found = faces.game_range(param, field).map(|range| [range.min, range.max]);
                assert_eq!(&found, range, "{} {field}", world.case.game);
            }
            for row in &case.rows {
                let what = format!("{} {} {}", world.case.game, case.param, row.id);
                let found = world.characters().row(&case.param, row.id).unwrap();
                let none: Overrides = NO_OVERRIDES.iter().copied().collect();
                let changed: Overrides =
                    HashMap::from([(row.overridden.as_str(), 200), ("age", 10), ("caricatureTexture", 90)]);
                for (overrides, shape, texture) in
                    [(&none, &row.shape, &row.texture), (&changed, &row.shape_overridden, &row.texture_overridden)]
                {
                    assert_eq!(&faces.coefficients(found, Side::Shape, overrides), shape, "{what}");
                    assert_eq!(&faces.coefficients(found, Side::Texture, overrides), texture, "{what}");
                }
            }
        }
    });
}

#[test]
fn coefficients_are_fitted_to_bytes() {
    each_game(|world| {
        let faces = world.characters().faces();
        for case in &world.case.faces {
            let param = world.params.get(&case.param).unwrap().param();
            for (number, row) in case.rows.iter().enumerate() {
                let (Some(expected), Some(shape)) = (&row.fit, &row.shape) else { continue };
                // The third is out of reach, and the second has no texture
                let shape: Vec<_> = shape.iter().map(|mode| if number == 2 { mode * 3.0 } else { *mode }).collect();
                let texture = row.texture.as_deref().filter(|_| number != 1);
                let fit = faces.fit(param, &shape, texture).unwrap();
                let fields: Vec<_> = fit.fields.iter().map(|(field, byte)| format!("{field}={byte}")).collect();
                let what = format!("{} {} {}", world.case.game, case.param, row.id);
                assert_eq!(fields, expected.fields, "{what}");
                assert_eq!((fit.shape_error, fit.texture_error), (expected.shape_rms, expected.texture_rms), "{what}");
            }
        }
    });
}

#[test]
fn the_files_of_faces_are_read() {
    each_game(|world| {
        let faces = world.characters().faces();
        let (files, facegen) = (&world.case.slider_values[0], faces.facegen());
        let path = facegen.path().map(|path| path.as_str());
        assert_eq!(path, files["Path"].as_str(), "{}", world.case.game);
        let labels =
            [facegen.shape_label(0), facegen.shape_label(60), facegen.shape_label(61), facegen.texture_label(35), None];
        assert_eq!(serde_json::json!(labels), files["Labels"]);
        let image = |name| {
            let image = facegen.image(name)?;
            let rgb: String = image.rgb.iter().map(|byte| format!("{byte:02X}")).collect();
            Some(serde_json::json!({ "Width": image.width, "Height": image.height, "Rgb": rgb }))
        };
        let images = ["face.bmp", "face_m.bmp", "deep.bmp", "none.bmp"].map(image);
        assert_eq!(serde_json::json!(images), files["Images"], "{}", world.case.game);
        // Kept
        assert_eq!(images[0], image("face.bmp"));
        assert_eq!(facegen.has_file("SI.CTL"), path.is_some());
        assert!(!facegen.has_file("none.bmp"));
        assert!(facegen.texture().is_none());

        for case in &world.case.slider_values[1..] {
            let field = case["Field"].as_str().unwrap();
            assert_eq!(i64::from(slider_id(field).unwrap_or(-1)), case["Id"].as_i64().unwrap(), "{field}");
            let expected: Vec<Option<f32>> = serde_json::from_value(case["Values"].clone()).unwrap();
            let values = [0, 1, 128, 255].map(|byte| faces.slider_value(field, byte));
            assert_eq!(values.as_slice(), expected, "{} {field}", world.case.game);
        }
    });
}

#[test]
fn the_lists_have_the_models_of_the_project() {
    each_game(|world| {
        for case in &world.case.models {
            let models = match case.kind.as_str() {
                "characters" => characters(&world.model),
                "assets" => assets(&world.model),
                map => map_pieces(&world.model, map),
            };
            let line = |choice: &ModelChoice| {
                format!("{}|{}|{}|{}", choice.id, choice.model_name, choice.alias, choice.tags.join(","))
            };
            let lines: Vec<_> = models.iter().map(line).collect();
            assert_eq!(summary(&lines), case.summary, "{} {}", world.case.game, case.kind);
        }
    });
}

/// The C# decides this while it makes the mesh, which its generator can't.
#[test]
fn the_meshes_of_a_body_depend_on_the_face() {
    let world = World::new("ER");
    let characters = world.characters();
    let bare = characters.with_parts(Sex::Male, [], Outfit::Bare);
    let [body] = characters.part_models(&bare, true, true).try_into().unwrap();
    assert!(
        body.filter.hides_head && body.filter.hides_face && body.filter.hides_body_hair && body.filter.hides_undefined
    );
    assert_eq!(body.filter.masks, bare.masks);
    assert_eq!(body.source.name(), "fc_m_0100");
    assert_eq!(characters.part_models(&bare, false, false)[0].filter.masks, None);

    let faced = characters.with_parts(Sex::Male, ["fg_a_0100"], Outfit::Bare);
    let models = characters.part_models(&faced, true, false);
    assert!(!models[0].filter.hides_head && models[0].filter.hides_face && !models[0].filter.hides_body_hair);
    assert!(!models[1].filter.hides_face && !models[1].filter.hides_undefined);

    // A weapon is where its hand is, and has no masks
    let sword = characters.slot_models(Slot::RightHand).swap_remove(0);
    let loadout = Loadout { sex: Sex::Male, parts: BTreeMap::from([(Slot::LeftHand, sword.clone())]) };
    let armed = characters.of_loadout(&loadout);
    let models = characters.part_models(&armed, true, true);
    assert_eq!(models[1].filter.masks, None);
    assert_ne!(models[1].attach, Matrix4x4::IDENTITY);
    let animated = characters.animated_parts(&armed);
    assert_eq!((animated[1].source, animated[1].name.as_str()), (1, sword.as_str()));
    assert_eq!(animated[1].attachment, characters.attachment(&armed.parts[1]));
    assert_eq!(animated[0].container.as_ref().unwrap().as_str(), "/parts/fc_m_0100.partsbnd.dcx");
}

/// The skeleton is read once, so a second character costs nothing.
#[test]
fn a_project_without_files_has_bare_characters() {
    let world = World::new("DS2S");
    let characters = Characters::new(&world.model, None, &world.files, ReadOptions::default());
    assert_eq!(characters.of_row(10, None).masks, None);
    assert_eq!(characters.placement_at_dummy(20), None);
    let weapon = characters.weapon("wp_a_0001", Hand::Right);
    assert_eq!(weapon.weapon, None);
    let held = characters.attachment(&weapon).unwrap();
    assert_eq!((held.node.as_str(), held.offset), ("R_Weapon", Matrix4x4::IDENTITY));
    assert!(is_composite("C0000") && !is_composite("c1000"));
    assert!(is_head("fg_a_0123") && is_head("FACE") && !is_head("fg_a_1500") && !is_head("fg"));
}
