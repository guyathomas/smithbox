//! A row of a face param as the coefficients that shape the face, and back.

use std::collections::{BTreeMap, HashMap};

use indexmap::IndexMap;
use sb_facegen::solver::{self, Creator, Range, Side, AGE, CARICATURE, GENDER, NEUTRAL};
use sb_params::Param;

use super::face::Faces;
use super::facegen::SliderTable;
use super::row::FieldRow;

/// How many modes the FaceGen model of the games has. It has more sliders, so a param with no more fields for the shape than this
/// holds coefficients.
pub const MODE_COUNT: usize = 50;

/// A coefficient goes from -10 to 10.
const COEFFICIENT: Range = Range::new(-10.0, 10.0);

const RANGES: &str = "FaceRangeParam";

/// Values in place of those of a row, by field, such as that of a slider that is being dragged.
pub type Overrides<'a> = HashMap<&'a str, i32>;

/// `faceGeoData12` or `faceTexData12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceField {
    pub side: Side,
    pub number: i32,
}

pub fn parse_field(name: &str) -> Option<FaceField> {
    let (kind, number) = name.split_at_checked(11)?;
    let side = match kind.to_ascii_lowercase().as_str() {
        "facegeodata" => Side::Shape,
        "facetexdata" => Side::Texture,
        _ => return None,
    };
    let is_number = !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit());
    is_number.then(|| number.parse().ok())?.map(|number| FaceField { side, number })
}

/// Whether the fields of a face param are the coefficients (`FaceGenParam`) and not sliders (`FaceParam`).
pub fn stores_modes(param: &Param) -> bool {
    let is_shape = |name: &&str| parse_field(name).is_some_and(|field| field.side == Side::Shape);
    (1..=MODE_COUNT).contains(&field_names(param).filter(is_shape).count())
}

fn field_names(param: &Param) -> impl Iterator<Item = &str> {
    param.applied_paramdef().into_iter().flat_map(|def| def.fields.iter().map(|field| field.internal_name.as_str()))
}

pub fn byte_to_coefficient(byte: i32) -> f32 {
    byte as f32 * 20.0 / 255.0 - 10.0
}

pub fn coefficient_to_byte(coefficient: f32) -> i32 {
    COEFFICIENT.byte(coefficient)
}

/// The ID in the [`SliderTable`] that a field of `FaceParam` has.
pub fn slider_id(field: &str) -> Option<i32> {
    match field {
        "age" => Some(AGE),
        "gender" => Some(GENDER),
        "caricatureGeometry" => Some(CARICATURE),
        _ => {
            let field = parse_field(field)?;
            field.side.first_control().checked_add(field.number)
        }
    }
}

/// The field of `FaceParam` for a slider of one side. Age and gender are the same on both, so they are only of the shape.
fn field_of(slider: i32, side: Side) -> Option<String> {
    Some(match (slider, side) {
        (AGE, Side::Shape) => "age".to_owned(),
        (GENDER, Side::Shape) => "gender".to_owned(),
        (CARICATURE, _) => caricature(side).to_owned(),
        _ => match (side.control(slider)?, side) {
            (number, Side::Shape) => format!("faceGeoData{number:02}"),
            (number, Side::Texture) => format!("faceTexData{number:02}"),
        },
    })
}

fn caricature(side: Side) -> &'static str {
    match side {
        Side::Shape => "caricatureGeometry",
        Side::Texture => "caricatureTexture",
    }
}

/// The bytes that come closest to some coefficients.
#[derive(Debug, Clone, PartialEq)]
pub struct ByteFit {
    /// By field.
    pub fields: IndexMap<String, i32>,
    /// How far the coefficients of these bytes are from those that were given, as a root mean square.
    pub shape_error: f32,
    pub texture_error: Option<f32>,
}

impl Faces<'_> {
    /// The coefficients of the shape or the texture of a face. `None` if the game has no FaceGen files or no slider table.
    pub fn coefficients(&self, row: FieldRow, side: Side, overrides: &Overrides) -> Option<Vec<f32>> {
        let ctl = self.facegen().controls()?;
        // The fields that are there, by their numbers
        let of_side = |(name, value): (&str, i32)| {
            let field = parse_field(name).filter(|field| field.side == side)?;
            Some((field.number, overrides.get(name).copied().unwrap_or(value)))
        };
        if stores_modes(row.param()) {
            let bytes: BTreeMap<_, _> = row.ints().filter_map(of_side).collect();
            let modes = match side {
                Side::Shape => ctl.geometry_symmetric_modes,
                Side::Texture => ctl.texture_symmetric_modes,
            };
            let mut coefficients = vec![0.0; usize::try_from(modes).unwrap_or(0)];
            for (coefficient, byte) in coefficients.iter_mut().zip(bytes.values()) {
                *coefficient = byte_to_coefficient(*byte);
            }
            return Some(coefficients);
        }

        let table = self.sliders()?;
        let controls: BTreeMap<_, _> = row.ints().filter_map(of_side).collect();
        let byte = |field| {
            let value = || row.param().column(field).and_then(|_| row.value(field)?.to_i32().ok());
            overrides.get(field).copied().or_else(value).unwrap_or(NEUTRAL)
        };
        let value = |slider| {
            let Some(range) = table.range(slider) else { return 0.0 };
            range.value(match slider {
                AGE => byte("age"),
                GENDER => byte("gender"),
                CARICATURE => byte(caricature(side)),
                _ => match side.control(slider) {
                    Some(number) => controls.get(&(number as i32)).copied().unwrap_or(NEUTRAL),
                    None => return 0.0,
                },
            })
        };
        solver::build(ctl, side, &table.sequence, value, limit(table, side))
    }

    /// The bytes for a param that make a face with these coefficients: the reverse of [`coefficients`](Self::coefficients). For
    /// sliders this takes some time, as they are searched for.
    pub fn fit(&self, param: &Param, shape: &[f32], texture: Option<&[f32]>) -> Option<ByteFit> {
        let ctl = self.facegen().controls()?;
        param.applied_paramdef()?;
        if stores_modes(param) {
            return Some(modes_to_bytes(param, shape, texture));
        }
        let table = self.sliders()?;
        let creator = Creator {
            ctl,
            sequence: &table.sequence,
            range: &|slider| table.range(slider),
            shape_limit: table.shape_clamp,
            texture_limit: table.texture_clamp,
        };
        let fit = solver::fit(&creator, shape, texture)?;
        let mut fields = IndexMap::new();
        let mut write = |values: &solver::Values, side| {
            for (slider, value) in values.iter() {
                let (Some(range), Some(field)) = (table.range(slider), field_of(slider, side)) else { continue };
                if field_names(param).any(|name| name == field) {
                    fields.insert(field, range.byte(value));
                }
            }
        };
        write(&fit.shape.values, Side::Shape);
        if let Some(texture) = &fit.texture {
            write(&texture.values, Side::Texture);
        }
        Some(ByteFit { fields, shape_error: fit.shape.error, texture_error: fit.texture.map(|texture| texture.error) })
    }

    /// What a byte of `FaceParam` stands for in the character creator, such as an age in years. 0 for a hidden slider, as the
    /// game takes it for that. `None` for a field that is no slider.
    pub fn slider_value(&self, field: &str, byte: i32) -> Option<f32> {
        let (table, slider) = (self.sliders()?, slider_id(field)?);
        table.sequence.contains(&slider).then(|| table.range(slider).map_or(0.0, |range| range.value(byte)))
    }

    /// What the bytes 0 and 255 of a field stand for: a coefficient, a slider, or an amount (gloss, makeup) whose range the game
    /// has in `FaceRangeParam`. `None` if only the byte can be shown, as for hidden sliders.
    pub fn game_range(&self, param: &Param, field: &str) -> Option<Range> {
        if stores_modes(param) {
            return parse_field(field).map(|_| COEFFICIENT);
        }
        if let (Some(table), Some(slider)) = (self.sliders(), slider_id(field)) {
            if table.sequence.contains(&slider) {
                return table.range(slider);
            }
        }
        self.amount_range(field).filter(|range| range.min != range.max)
    }

    /// Row 1 of `FaceRangeParam` has the least of each field, row 2 the most.
    pub fn amount_range(&self, field: &str) -> Option<Range> {
        let end = |id| self.characters.row(RANGES, id)?.value(field)?.to_f32().ok();
        Some(Range::new(end(1)?, end(2)?))
    }
}

fn limit(table: &SliderTable, side: Side) -> f32 {
    match side {
        Side::Shape => table.shape_clamp,
        Side::Texture => table.texture_clamp,
    }
}

/// The fields hold the coefficients in the order of their numbers.
fn modes_to_bytes(param: &Param, shape: &[f32], texture: Option<&[f32]>) -> ByteFit {
    let mut fields = IndexMap::new();
    let mut write = |side, coefficients: &[f32]| {
        let of_side = |name| Some((parse_field(name).filter(|field| field.side == side)?.number, name));
        let mut names: Vec<_> = field_names(param).filter_map(of_side).collect();
        names.sort_by_key(|(number, _)| *number);
        let mut error = 0.0;
        for ((_, name), coefficient) in names.into_iter().zip(coefficients) {
            let byte = coefficient_to_byte(*coefficient);
            fields.insert(name.to_owned(), byte);
            let difference = byte_to_coefficient(byte) - coefficient;
            error += difference * difference;
        }
        f32::sqrt(error / coefficients.len().max(1) as f32)
    };
    let shape_error = write(Side::Shape, shape);
    let texture_error = texture.map(|texture| write(Side::Texture, texture));
    ByteFit { fields, shape_error, texture_error }
}
