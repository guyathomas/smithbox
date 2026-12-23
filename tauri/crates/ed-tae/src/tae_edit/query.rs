//! What searches and mass edits look at in animations and events (`TimeActQueryMatcher.cs`). They work on copies, outside of
//! the project's lock.

use std::sync::Arc;

use sb_contract::{Project, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::Text;
use sb_scripts::tae;
use sb_settings::settings::TimeActFieldNameMode;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::AnimationField;
use super::numbers::{float_text, parse_number};
use super::{same_value, value_text};
use crate::tae_data::{text_of, Animation, TimeActDef};

/// What names and texts are taken from.
#[derive(Clone)]
pub(super) struct Reader {
    pub text: Text,
    model: ProjectModel,
    names: TimeActFieldNameMode,
}

/// A field of an animation or event as it is matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Field {
    /// The internal name.
    pub name: String,
    /// The name people gave it, which is matched too, whichever is on show. Empty without one.
    pub annotation: String,
    pub display_name: String,
    pub value: String,
    /// What an enum calls the value.
    pub enum_name: Option<String>,
}

impl Field {
    /// `Flag Type = Weapon (5)`
    pub fn text(&self) -> String {
        let Self { display_name, value, .. } = self;
        match &self.enum_name {
            Some(name) => format!("{display_name} = {name} ({value})"),
            None => format!("{display_name} = {value}"),
        }
    }
}

impl Reader {
    pub fn new(project: &Project) -> Result<Self> {
        Ok(Self {
            text: text_of(project.shared.get::<Localization>()),
            model: project.parts.get::<ProjectModel>()?.clone(),
            names: project.shared.get::<Settings>().time_act_editor.TimeActEditor_Field_Name_Mode,
        })
    }

    /// The properties that say which animation it is, and which one it plays.
    pub const ANIMATION_FIELDS: [AnimationField; 4] =
        [AnimationField::Id, AnimationField::FileName, AnimationField::ImportHkxSource, AnimationField::ImportFrom];

    /// The values of [`Self::ANIMATION_FIELDS`] that say something.
    pub fn animation_fields(&self, animation: &tae::Animation) -> Vec<Field> {
        let imports = Animation::import_of(&animation.mini_header).is_some();
        let field = |field: AnimationField| {
            let value = field.get(animation)?.text();
            let is_said = match field {
                AnimationField::FileName => !value.is_empty(),
                AnimationField::ImportHkxSource => imports,
                _ => true,
            };
            let (name, display_name) = (field.name().to_owned(), (self.text)(field.label_key(), &[]));
            is_said.then(|| Field { name, annotation: String::new(), display_name, value, enum_name: None })
        };
        Self::ANIMATION_FIELDS.into_iter().filter_map(field).collect()
    }

    /// The times of an event, and its parameters if its layout fits, without those that are always the same.
    pub fn event_fields(&self, def: Option<&TimeActDef>, event: &tae::Event, big_endian: bool) -> Vec<Field> {
        let time = |name: &str, label: &str, value| Field {
            name: name.to_owned(),
            annotation: String::new(),
            display_name: (self.text)(label, &[]),
            value: float_text(value),
            enum_name: None,
        };
        let mut fields = vec![
            time(START_TIME, "TAE_PropertiesWindow_Start_Time", event.start_time),
            time(END_TIME, "TAE_PropertiesWindow_End_Time", event.end_time),
        ];
        let Some((def, (layout, values))) = def.and_then(|def| Some((def, def.parameters(event, big_endian)?))) else {
            return fields;
        };
        for (key, parameter) in &layout.parameters {
            let Some(value) = values.get(key).filter(|_| parameter.value_to_assert.is_none()) else { continue };
            let annotation = def.annotation(event.event_type, &parameter.name);
            let entries = parameter.enum_entries.iter().flatten();
            fields.push(Field {
                name: parameter.name.clone(),
                annotation: annotation.map(|annotation| annotation.name.clone()).unwrap_or_default(),
                display_name: self.display_name(def, event.event_type, &parameter.name).to_owned(),
                value: value_text(value),
                enum_name: { entries }.find(|(_, other)| same_value(other, value)).map(|(name, _)| name.clone()),
            });
        }
        fields
    }

    pub fn display_name<'a>(&self, def: &'a TimeActDef, event_type: i32, parameter: &'a str) -> &'a str {
        def.display_name(event_type, parameter, self.names)
    }

    /// What people call an animation. `name` is `a000_003000`.
    fn alias(&self, source: &str, name: &str) -> Option<&str> {
        self.model.aliases.animation(Some(source), name)
    }
}

pub(super) const START_TIME: &str = "StartTime";
pub(super) const END_TIME: &str = "EndTime";

/// How a value is compared with the one that is looked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Comparison {
    /// The text of the value, or the name that an enum has for it, contains it.
    #[default]
    Contains,
    Equals,
    NotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// With both ends. Either can be left out, and they can be given either way round.
    Between,
}

/// A value to look for. With nothing in it, it fits every value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Wanted {
    pub comparison: Comparison,
    pub value: String,
    /// The upper end of a range.
    pub value2: String,
}

impl Wanted {
    pub fn is_empty(&self) -> bool {
        self.value.trim().is_empty() && (self.comparison != Comparison::Between || self.value2.trim().is_empty())
    }

    /// Numbers are compared as numbers, so that 1 is not 10 but 1.0. What isn't one is compared as text.
    pub fn fits(&self, value: &str, enum_name: Option<&str>) -> bool {
        if self.is_empty() {
            return true;
        }
        let wanted = self.value.trim();
        let texts = || std::iter::once(value).chain(enum_name);
        let number = parse_number(value);
        let numbers = number.zip(parse_number(wanted));
        let is_equal = || match numbers {
            Some((a, b)) => a == b,
            None => texts().any(|text| to_lower_invariant(text.trim()) == to_lower_invariant(wanted)),
        };
        match self.comparison {
            Comparison::Contains => texts().any(|text| to_lower_invariant(text).contains(&to_lower_invariant(wanted))),
            Comparison::Equals => is_equal(),
            Comparison::NotEquals => !is_equal(),
            Comparison::Less => numbers.is_some_and(|(a, b)| a < b),
            Comparison::LessOrEqual => numbers.is_some_and(|(a, b)| a <= b),
            Comparison::Greater => numbers.is_some_and(|(a, b)| a > b),
            Comparison::GreaterOrEqual => numbers.is_some_and(|(a, b)| a >= b),
            Comparison::Between => {
                let (Some(number), ends) = (number, (parse_number(wanted), parse_number(&self.value2))) else {
                    return false;
                };
                match ends {
                    (None, None) => false,
                    (Some(low), None) => number >= low,
                    (None, Some(high)) => number <= high,
                    (Some(a), Some(b)) => {
                        let (low, high) = if a > b { (b, a) } else { (a, b) };
                        number >= low && number <= high
                    }
                }
            }
        }
    }
}

/// A text to look for in names, in any case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Words {
    text: String,
    is_exact: bool,
}

impl Words {
    /// Exact: the whole name.
    pub fn new(text: &str, is_exact: bool) -> Self {
        Self { text: to_lower_invariant(text.trim()), is_exact }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn fits(&self, text: &str) -> bool {
        self.is_empty()
            || !text.is_empty()
                && match self.is_exact {
                    true => to_lower_invariant(text.trim()) == self.text,
                    false => to_lower_invariant(text).contains(&self.text),
                }
    }

    fn fits_any(&self, texts: &[&str]) -> bool {
        self.is_empty() || texts.iter().any(|text| self.fits(text))
    }
}

/// An animation that is looked at.
#[derive(Clone, Copy)]
pub(super) struct Subject<'a> {
    pub source: &'a str,
    /// `a000_003000`
    pub name: &'a str,
    pub animation: &'a Arc<Animation>,
    pub def: Option<&'a TimeActDef>,
}

/// What is asked of each animation and event. The inner `Option` of an answer is what fits, for the label of the match, if it
/// isn't the name.
pub(super) trait Question: Send {
    /// Each event that fits is a match. If not, each animation is.
    fn is_about_events(&self) -> bool;

    /// With a question about events, only those of an animation that fits are looked at.
    fn animation(&self, reader: &Reader, subject: Subject) -> Option<Option<String>>;

    /// With a question about events, whether the animation is a match too, and by what.
    fn animation_too(&self, _reader: &Reader, _animation: &Animation) -> Option<String> {
        None
    }

    /// Asked first, because the fields take longer to read.
    fn event_type(&self, event: &crate::tae_data::Event, label: &str) -> bool;

    fn event(&self, fields: &dyn Fn() -> Vec<Field>) -> Option<Option<String>>;
}

/// Matches the name and alias of an animation, or else the values of its properties.
pub(super) fn animation_fits(words: &Words, reader: &Reader, subject: Subject) -> Option<Option<String>> {
    let alias = || reader.alias(subject.source, subject.name).is_some_and(|alias| words.fits(alias));
    if words.is_empty() || words.fits(subject.name) || alias() {
        return Some(None);
    }
    let fields = reader.animation_fields(&subject.animation.data);
    let field = fields.into_iter().find(|field| words.fits(&field.value))?;
    Some(Some(format!("{}: {}", field.display_name, field.value)))
}

/// What the search tool looks for. What is empty isn't looked at, and the rest must all fit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct SearchQuery {
    /// The name, alias or a property of the animation.
    pub animation: String,
    /// The name or type of the event.
    pub event: String,
    /// The internal name or the annotation of a field. Without an event, those of the animation count too.
    pub field: String,
    /// The value, in the field if there is one.
    pub value: String,
    pub comparison: Comparison,
    /// The upper end of a range.
    pub value2: String,
    /// The texts must be the whole name or value. Numbers are compared as numbers then.
    pub exact: bool,
}

pub(super) struct Search {
    animation: Words,
    event: Words,
    field: Words,
    wanted: Wanted,
}

impl SearchQuery {
    pub fn is_empty(&self) -> bool {
        self.search().is_empty()
    }

    pub(super) fn search(&self) -> Search {
        let comparison = match self.comparison {
            Comparison::Contains if self.exact => Comparison::Equals,
            comparison => comparison,
        };
        Search {
            animation: Words::new(&self.animation, self.exact),
            event: Words::new(&self.event, self.exact),
            field: Words::new(&self.field, self.exact),
            wanted: Wanted { comparison, value: self.value.clone(), value2: self.value2.clone() },
        }
    }
}

impl Search {
    fn is_empty(&self) -> bool {
        self.animation.is_empty() && !self.is_about_events()
    }

    fn fits(&self, fields: &[Field]) -> Option<String> {
        let fits = |field: &&Field| {
            self.field.fits_any(&[&field.name, &field.annotation])
                && self.wanted.fits(&field.value, field.enum_name.as_deref())
        };
        fields.iter().find(fits).map(Field::text)
    }
}

impl Question for Search {
    fn is_about_events(&self) -> bool {
        !self.event.is_empty() || !self.field.is_empty() || !self.wanted.is_empty()
    }

    fn animation(&self, reader: &Reader, subject: Subject) -> Option<Option<String>> {
        animation_fits(&self.animation, reader, subject)
    }

    /// A field or value on its own can be one of the animation's.
    fn animation_too(&self, reader: &Reader, animation: &Animation) -> Option<String> {
        self.event.is_empty().then(|| self.fits(&reader.animation_fields(&animation.data))).flatten()
    }

    fn event_type(&self, event: &crate::tae_data::Event, label: &str) -> bool {
        self.event.fits_any(&[label, &event.data.event_type.to_string()])
    }

    fn event(&self, fields: &dyn Fn() -> Vec<Field>) -> Option<Option<String>> {
        if self.field.is_empty() && self.wanted.is_empty() {
            return Some(None);
        }
        self.fits(&fields()).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(comparison: Comparison, ends: (&str, &str), value: &str, name: Option<&str>) -> bool {
        Wanted { comparison, value: ends.0.to_owned(), value2: ends.1.to_owned() }.fits(value, name)
    }

    #[test]
    fn numbers_are_compared_as_numbers() {
        assert!(fits(Comparison::Equals, ("1.0", ""), "1", None));
        assert!(!fits(Comparison::Equals, ("1", ""), "10", None));
        assert!(fits(Comparison::Contains, ("1", ""), "10", None));
        assert!(fits(Comparison::NotEquals, ("1", ""), "True", None));
        assert!(fits(Comparison::Equals, (" weapon ", ""), "5", Some("Weapon")));
        assert!(fits(Comparison::Less, ("2", ""), "-3", None));
        assert!(!fits(Comparison::Less, ("2", ""), "True", None));
        assert!(!fits(Comparison::Greater, ("two", ""), "3", None));
    }

    #[test]
    fn a_range_can_lack_an_end_or_be_turned_round() {
        assert!(fits(Comparison::Between, ("1", "3"), "3", None));
        assert!(fits(Comparison::Between, ("3", "1"), "2", None));
        assert!(fits(Comparison::Between, ("", "1"), "-5", None));
        assert!(!fits(Comparison::Between, ("1", ""), "0.5", None));
        assert!(!fits(Comparison::Between, ("a", "b"), "0.5", None));
        assert!(fits(Comparison::Between, ("", " "), "anything", None));
        assert!(fits(Comparison::Less, ("", "5"), "anything", None), "the upper end belongs to a range");
    }

    /// `parity-app/Generators/ScriptTaeEdit.cs` makes the fixture.
    #[test]
    fn values_are_compared_as_in_csharp() {
        let fixture = include_str!("../../tests/fixtures/tae_edit/values.json");
        let fixture: serde_json::Value = serde_json::from_str(fixture).unwrap();
        let values: Vec<(String, Option<String>)> = serde_json::from_value(fixture["Values"].clone()).unwrap();
        let compared: Vec<String> = serde_json::from_value(fixture["Compared"].clone()).unwrap();
        for line in &compared {
            let [comparison, value, value2, expected] = line.split('|').collect::<Vec<_>>()[..] else {
                panic!("{line}")
            };
            let comparison = serde_json::from_value(comparison.into()).unwrap();
            let fits =
                |(text, name): &(String, Option<String>)| fits(comparison, (value, value2), text, name.as_deref());
            let found: String = values.iter().map(|value| if fits(value) { '1' } else { '0' }).collect();
            assert_eq!(found, expected, "{line}");
        }
        assert_eq!(compared.len(), 8 * 15);
    }

    #[test]
    fn exact_words_are_the_whole_name() {
        assert!(Words::new(" sound ", false).fits("[128] PlaySound"));
        assert!(!Words::new("sound", true).fits("[128] PlaySound"));
        assert!(Words::new("PLAYSOUND", true).fits("PlaySound "));
        assert!(Words::new("", true).fits(""));
        assert!(!Words::new("a", false).fits(""));
    }
}
