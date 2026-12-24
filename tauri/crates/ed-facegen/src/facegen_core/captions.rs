//! What the character creator calls its sliders. The rows of its menu (`CharMakeMenuTopParam`) name the place that they edit, and
//! the table of the sliders says which one is there.

use std::collections::HashMap;

use ed_preview::composition::{slider_id, FieldRow};
use sb_contract::DocId;

use super::params::FaceParams;

const MENU: &str = "CharMakeMenuTopParam";

/// The command of the rows with a slider.
const SLIDER: i32 = 1;

/// The captions of the sliders. Only games whose table has the places have some, which is Elden Ring.
pub struct Captions(HashMap<i32, String>);

impl Captions {
    /// The param that they come from.
    pub fn doc(params: &FaceParams) -> Option<DocId> {
        params.bank.get(MENU).map(|menu| menu.id)
    }

    pub fn of(params: &FaceParams) -> Self {
        let mut captions = HashMap::new();
        for row in params.bank.get(MENU).into_iter().flat_map(|menu| FieldRow::all(menu.param())) {
            let number = |field| row.value(field)?.to_i32().ok();
            let name = row.name().unwrap_or_default().trim();
            if name.is_empty() || number("commandType") != Some(SLIDER) {
                continue;
            }
            if let Some(place) = number("faceParamId") {
                captions.entry(place).or_insert_with(|| name.to_owned());
            }
        }
        Self(captions)
    }

    /// The caption for a field of `FaceParam`.
    pub fn get(&self, params: &FaceParams, field: &str) -> Option<&str> {
        let place = params.faces.sliders()?.get(slider_id(field)?)?.slot?;
        self.0.get(&place).map(String::as_str)
    }
}
