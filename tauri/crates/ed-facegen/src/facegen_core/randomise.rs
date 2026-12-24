//! Random values for a face.

use ed_preview::composition::{is_part_field, slider_id, stores_modes, FieldRow, Sex};
use sb_facegen::solver::NEUTRAL;
use sb_io::random::Random;
use serde::Deserialize;
use ts_rs::TS;

use super::import::is_facegen_field;
use super::layout::{FieldGroup, FieldKind, LayoutField};
use super::params::FaceParams;

// How far a byte moves at full strength, as a standard deviation
const FROM_NEUTRAL: f32 = 64.0;
const FROM_CURRENT: f32 = 32.0;
const AMOUNT: f32 = 40.0;

// The same for colors, whose hue goes from 0 to 1
const HUE: f32 = 0.04;
const SATURATION: f32 = 0.12;
const BRIGHTNESS: f32 = 0.12;

#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FaceRandomiseOptions")]
pub struct RandomiseOptions {
    /// From 0 to 1.
    pub strength: f32,
    /// Sliders change from what they are, and not from the middle.
    pub around_current: bool,
    /// Whether hair, beard and so on can change.
    pub parts: bool,
    pub colors: bool,
    /// The titles of the groups that stay as they are.
    #[serde(default)]
    pub locked_groups: Vec<String>,
}

/// New values for a face, by field. Only parts that have a model are chosen. Sliders that the character creator doesn't show, IDs
/// and flags stay as they are.
pub fn randomise(
    params: &FaceParams,
    row: FieldRow,
    sex: Sex,
    groups: &[FieldGroup],
    options: &RandomiseOptions,
    random: &mut Random,
) -> Vec<(String, f64)> {
    let strength = options.strength.clamp(0.0, 1.0);
    if strength.is_nan() || strength <= 0.0 {
        return Vec::new();
    }
    let maker = Maker { params, row, sex, strength, around_current: options.around_current };
    let mut values = Vec::new();
    let mut add = |field: &str, value: i32| {
        if maker.byte(field) != value {
            values.push((field.to_owned(), value.into()));
        }
    };
    let groups = groups.iter().filter(|group| !options.locked_groups.contains(&group.title));
    for field in groups.flat_map(|group| &group.fields) {
        match field.kind {
            FieldKind::Slider => {
                if let Some(value) = maker.slider(&field.name, random) {
                    add(&field.name, value);
                }
            }
            FieldKind::Color if options.colors => {
                for (name, value) in field.names().zip(maker.color(field, random)) {
                    add(name, value);
                }
            }
            FieldKind::Other if options.parts && is_part_field(&field.name) => {
                if let Some(value) = maker.part(&field.name, random) {
                    add(&field.name, value);
                }
            }
            _ => {}
        }
    }
    values
}

struct Maker<'a> {
    params: &'a FaceParams<'a>,
    row: FieldRow<'a>,
    sex: Sex,
    strength: f32,
    around_current: bool,
}

impl Maker<'_> {
    fn byte(&self, field: &str) -> i32 {
        self.row.value(field).and_then(|value| value.to_i32().ok()).unwrap_or(NEUTRAL)
    }

    /// `None` for one that the character creator doesn't show, as faces have the same value there.
    fn slider(&self, field: &str, random: &mut Random) -> Option<i32> {
        let current = self.byte(field);
        // An amount has no middle that would mean nothing
        let (center, spread) = match (is_facegen_field(field), self.around_current) {
            (false, _) => (current, AMOUNT),
            (true, true) => (current, FROM_CURRENT),
            (true, false) => (NEUTRAL, FROM_NEUTRAL),
        };
        if let (Some(id), Some(table)) = (slider_id(field), self.params.faces.sliders()) {
            let is_shown = table.sequence.contains(&id) && table.get(id).is_some();
            if !is_shown && !stores_modes(self.row.param()) {
                return None;
            }
        }
        Some(to_byte(center as f32 + normal(random) * spread * self.strength))
    }

    fn color(&self, field: &LayoutField, random: &mut Random) -> [i32; 3] {
        let mut rgb = field.names().map(|name| self.byte(name) as f32 / 255.0);
        let rgb = std::array::from_fn(|_| rgb.next().unwrap_or(0.0));
        let [hue, saturation, brightness] = to_hsv(rgb);
        let mut moved = |value: f32, spread: f32| value + normal(random) * spread * self.strength;
        let hue = (moved(hue, HUE) + 1.0) % 1.0;
        let saturation = moved(saturation, SATURATION).clamp(0.0, 1.0);
        let brightness = moved(brightness, BRIGHTNESS).clamp(0.0, 1.0);
        from_hsv([hue, saturation, brightness]).map(|value| to_byte(value * 255.0))
    }

    /// Mostly `None`: a variation of a face changes fewer parts than a new one.
    fn part(&self, field: &str, random: &mut Random) -> Option<i32> {
        let chance = if self.around_current { self.strength * 0.5 } else { self.strength };
        if random.next_f32() >= chance {
            return None;
        }
        let choices = self.params.faces.choices(field, self.sex);
        (!choices.is_empty()).then(|| choices[random.below(choices.len())].value)
    }
}

fn to_byte(value: f32) -> i32 {
    (value.round_ties_even() as i32).clamp(0, 255)
}

/// A number of the standard normal distribution (Box-Muller).
fn normal(random: &mut Random) -> f32 {
    let distance = 1.0 - random.next_f64();
    let angle = random.next_f64();
    ((-2.0 * distance.ln()).sqrt() * (2.0 * std::f64::consts::PI * angle).cos()) as f32
}

fn to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let max = r.max(g.max(b));
    let range = max - r.min(g.min(b));
    let mut hue = 0.0;
    if range > 1e-6 {
        hue = if max == r {
            (g - b) / range / 6.0
        } else if max == g {
            ((b - r) / range + 2.0) / 6.0
        } else {
            ((r - g) / range + 4.0) / 6.0
        };
        hue = (hue + 1.0) % 1.0;
    }
    [hue, if max > 1e-6 { range / max } else { 0.0 }, max]
}

fn from_hsv([h, s, v]: [f32; 3]) -> [f32; 3] {
    let sector = (h * 6.0).floor();
    let part = h * 6.0 - sector;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - part * s), v * (1.0 - (1.0 - part) * s));
    match sector as i32 % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}
