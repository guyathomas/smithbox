//! What the value of a known field means, and the link to what it names (`BhvDisplay.Meaning`, `ReferenceLink`).

use sb_contract::Project;
use sb_params::format_f32_short;
use sb_scripts::bhv::Bhv;
use sb_settings::Localization;

use crate::bhv_backend::labels::{animation_label, state_label};
use crate::bhv_backend::{BhvEnums, BhvField, BhvFieldType, BhvRefKind};

pub(super) const CHANGE_STATE_MATRIX_PARAM: &str = "BehaviorChangeStateMatrixParam";
pub(super) const SP_EFFECT_PARAM: &str = "SpEffectParam";

pub(super) enum Meaning {
    /// Nothing is named, or it isn't known.
    Plain(String),
    /// The name of an enum value.
    Name(String),
    /// It names something that isn't there.
    Missing(String),
    /// It names something, which a link opens.
    Link { text: String, tip: String, command: String },
}

impl Meaning {
    pub fn text(&self) -> &str {
        match self {
            Self::Plain(text) | Self::Name(text) | Self::Missing(text) | Self::Link { text, .. } => text,
        }
    }
}

/// The file that a field is in.
pub(super) struct FieldsOf<'a> {
    pub project: &'a Project,
    pub words: &'a Localization,
    pub enums: &'a BhvEnums,
    pub bhv: &'a Bhv,
    pub binder: &'a str,
    pub file: &'a str,
}

impl FieldsOf<'_> {
    /// `None` when there is nothing to say.
    pub fn meaning(&self, field: &BhvField, value: f64) -> Option<Meaning> {
        // Fields that name something have no fractions
        let (words, number) = (self.words, value as i32);
        if let Some(of) = field.r#enum {
            return match self.enums.name(of, number) {
                Some(name) => Some(Meaning::Name(name.to_owned())),
                None if number == 0 => None,
                None => Some(Meaning::Plain(words.get("BHV_Label_Unknown_Enum_Value").to_owned())),
            };
        }
        let refers = field.refers?;
        let none = match refers {
            BhvRefKind::ChangeStateMatrixParam => number == 0,
            BhvRefKind::SpEffectParam => number <= 0,
            _ => number < 0,
        };
        if none {
            return Some(Meaning::Plain(words.get("BHV_Label_None").to_owned()));
        }
        let Self { binder, file, .. } = self;
        let in_file = |text: String, count: usize, tip: &str, place: &str| {
            if number >= super::number(count) {
                return Meaning::Missing(text);
            }
            let command = format!("behavior/select/{binder}/{file}/{place}{number}");
            Meaning::Link { text, tip: words.get(tip).to_owned(), command }
        };
        let row_of = |param: &str| match row_exists(self.project, param, number) {
            Some(false) => Meaning::Missing(words.format("BHV_Label_Param_Row_Missing", &[&param, &number])),
            _ => Meaning::Link {
                text: words.format("BHV_Label_Param_Row", &[&param]),
                tip: words.format("BHV_Link_Param_TT", &[&param, &number]),
                command: format!("param/select/-1/{param}/{number}"),
            },
        };
        Some(match refers {
            BhvRefKind::State => {
                in_file(state_label(self.bhv, number, words), self.bhv.states.len(), "BHV_Link_State_TT", "")
            }
            BhvRefKind::Animation => {
                let text = animation_label(self.bhv, number, words);
                in_file(text, self.bhv.animations.len(), "BHV_Link_Animation_TT", "animation/")
            }
            BhvRefKind::TaeAnimation => Meaning::Link {
                text: words.get("BHV_Label_Tae_Animation").to_owned(),
                tip: words.format("BHV_Link_Time_Act_TT", &[binder, &number]),
                command: format!("tae/select/{binder}/{number}"),
            },
            BhvRefKind::ChangeStateMatrixParam => row_of(CHANGE_STATE_MATRIX_PARAM),
            BhvRefKind::SpEffectParam => row_of(SP_EFFECT_PARAM),
        })
    }
}

pub(super) fn format_value(field: &BhvField, value: f64) -> String {
    match field.r#type {
        BhvFieldType::F32 => format_f32_short(value as f32, 3),
        _ => (value as i64).to_string(),
    }
}

/// `None` while the params aren't loaded.
fn row_exists(project: &Project, param: &str, id: i32) -> Option<bool> {
    let banks = project.parts.get::<ed_param::bank::ParamBanks>().ok()?;
    Some(banks.primary.get(param)?.param().rows().iter().any(|row| row.id == id))
}
