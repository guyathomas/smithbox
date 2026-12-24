//! What a face from a file gives a row, in the game of the project.
//!
//! For the same game and param these are the values as they were. The numbers of another param mean something else, so its shape
//! is fitted to the coefficients in the file, the asymmetry is copied, as all games have the same, and colors and amounts are
//! those that come closest to what they were in the other game. Parts stay, since other games have other models.

use std::collections::{HashMap, HashSet};

use ed_param::bank::ParamDoc;
use ed_preview::composition::{is_part_field, parse_field, slider_id, stores_modes};
use sb_facegen::solver::Side;
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::file::FaceFile;
use super::layout::{FieldGroup, FieldKind};
use super::params::{field_names, FaceParams};

/// The error of a fit from which on the game's sliders don't reach the face: about three steps of a byte.
const POOR_FIT: f32 = 0.25;

/// What to take from a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "FaceImportOptions")]
pub struct ImportOptions {
    /// Its sliders or coefficients, with those of the texture and the asymmetry.
    pub shape: bool,
    /// And amounts, such as gloss and makeup.
    pub colors: bool,
    /// Hair, beard, head and so on. Only from the same game.
    pub parts: bool,
    /// Everything else, such as flags and the scales of the body. Only from the same game and param.
    pub other: bool,
}

/// The new values of a row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportPlan {
    /// By field.
    pub values: Vec<(String, f64)>,
    /// What was done, for the user.
    pub notes: Vec<String>,
}

/// Whether a field is of the shape or the texture, which a file has the coefficients of.
pub fn is_facegen_field(field: &str) -> bool {
    parse_field(field).is_some() || slider_id(field).is_some() || field.eq_ignore_ascii_case("caricatureTexture")
}

/// `faceGeoAsymData00`
fn is_asymmetry(field: &str) -> bool {
    let number = field.split_at_checked(15).filter(|(start, _)| start.eq_ignore_ascii_case("faceGeoAsymData"));
    number.is_some_and(|(_, number)| !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()))
}

/// `hair_color_R` of Elden Ring is `hairColor_R` in Dark Souls III.
fn normalized(field: &str) -> String {
    field.replace('_', "").to_lowercase()
}

/// What a byte of a color or an amount is for the game: from 0 to 1, unless its `FaceRangeParam` says otherwise.
pub(super) fn to_game_value(params: &FaceParams, field: &str, byte: i32) -> f32 {
    match params.faces.amount_range(field).filter(|range| range.min != range.max) {
        Some(range) => range.value(byte),
        None => byte.clamp(0, 255) as f32 / 255.0,
    }
}

fn to_byte(params: &FaceParams, field: &str, value: f32) -> i32 {
    match params.faces.amount_range(field).filter(|range| range.min != range.max) {
        Some(range) => range.byte(value),
        None => ((value * 255.0).round_ties_even() as i32).clamp(0, 255),
    }
}

impl ImportPlan {
    /// `game` is the folder name of the project's game, and `groups` are those of the param.
    pub fn new(
        params: &FaceParams,
        doc: &ParamDoc,
        file: &FaceFile,
        game: &str,
        options: ImportOptions,
        groups: &[FieldGroup],
        words: &Localization,
    ) -> Self {
        let is_same_game = file.game.eq_ignore_ascii_case(game);
        let is_same_param = is_same_game && file.param.eq_ignore_ascii_case(&doc.name);
        let mut sources = HashMap::new();
        for name in file.fields.keys() {
            sources.entry(normalized(name)).or_insert(name);
        }
        let is_amount = |field: &&super::layout::LayoutField| match field.kind {
            FieldKind::Color => true,
            FieldKind::Slider => !is_facegen_field(&field.name) && !is_asymmetry(&field.name),
            FieldKind::Other => false,
        };
        let amounts = groups.iter().flat_map(|group| &group.fields).filter(is_amount);
        let amounts: HashSet<_> = amounts.flat_map(|field| field.names()).collect();

        let mut plan = Self::default();
        let (mut skipped_parts, mut skipped_others) = (false, false);
        for field in field_names(doc.param()) {
            let Some(source) = sources.get(&normalized(field)) else { continue };
            let stored = file.fields[*source];
            let value = if is_facegen_field(field) {
                (options.shape && is_same_param).then_some(stored)
            } else if is_asymmetry(field) {
                options.shape.then_some(stored)
            } else if amounts.contains(field) {
                let converted = || file.values.get(*source).map(|value| to_byte(params, field, *value).into());
                let value = if is_same_game { None } else { converted() };
                options.colors.then(|| value.unwrap_or(stored))
            } else if is_part_field(field) {
                skipped_parts |= options.parts && !is_same_game;
                (options.parts && is_same_game).then_some(stored)
            } else {
                skipped_others |= options.other && !is_same_param;
                (options.other && is_same_param).then_some(stored)
            };
            plan.values.extend(value.map(|value| (field.to_owned(), value)));
        }
        let copied = plan.values.len();

        if options.shape && !is_same_param {
            plan.fit(params, doc, file, words);
        }
        if copied > 0 {
            plan.notes.push(words.format("FACEGEN_Import_Note_Copied", &[&copied]));
        }
        if skipped_parts {
            plan.notes.push(words.format("FACEGEN_Import_Note_Parts_Skipped", &[&file.game]));
        }
        if skipped_others {
            plan.notes.push(words.get("FACEGEN_Import_Note_Other_Skipped").to_owned());
        }
        if !is_same_game && options.colors {
            plan.notes.push(words.format("FACEGEN_Import_Note_Colours_Converted", &[&file.game]));
        }
        plan
    }

    /// The sliders or coefficients that come closest to those of the file.
    fn fit(&mut self, params: &FaceParams, doc: &ParamDoc, file: &FaceFile, words: &Localization) {
        let faces = &params.faces;
        let (Some(shape), Some(controls)) = (&file.shape, faces.facegen().controls()) else {
            return self.notes.push(words.get("FACEGEN_Import_Note_No_Shape").to_owned());
        };
        if file.geometry_basis != 0 && file.geometry_basis != controls.geometry_basis_version {
            return self.notes.push(words.get("FACEGEN_Import_Note_Other_Model").to_owned());
        }
        // Not where the character creator leaves the texture alone
        let has_texture = stores_modes(doc.param())
            || faces
                .sliders()
                .is_some_and(|table| table.sequence.iter().any(|id| Side::Texture.control(*id).is_some()));
        let texture = file.texture.as_deref().filter(|_| has_texture);
        let Some(fit) = faces.fit(doc.param(), shape, texture) else {
            return self.notes.push(words.get("FACEGEN_Import_Note_No_Shape").to_owned());
        };
        self.values.extend(fit.fields.into_iter().map(|(field, byte)| (field, byte.into())));
        let shape_error = format!("{:.3}", fit.shape_error);
        self.notes.push(match fit.texture_error {
            Some(error) => {
                let error = format!("{error:.3}");
                words.format("FACEGEN_Import_Note_Fitted_Texture", &[&file.game, &shape_error, &error])
            }
            None => words.format("FACEGEN_Import_Note_Fitted", &[&file.game, &shape_error]),
        });
        if fit.shape_error > POOR_FIT || fit.texture_error.is_some_and(|error| error > POOR_FIT) {
            self.notes.push(words.get("FACEGEN_Import_Note_Poor_Fit").to_owned());
        }
    }
}
