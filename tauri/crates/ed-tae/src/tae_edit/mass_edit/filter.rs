use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::fields::{FieldKind, FormField, Purpose};
use crate::tae_data::{Animation, Event, TimeActDef};
use crate::tae_edit::event_label;
use crate::tae_edit::query::{animation_fits, Comparison, Field, Question, Reader, Subject, Wanted, Words};

/// What a mass edit changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MassEditTarget {
    #[default]
    Events,
    Animations,
}

/// One field that an event or animation must have. Without a field, any field counts. With neither a field nor a value, it
/// asks nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct Condition {
    pub field: String,
    /// The field was chosen from the list, and is that one alone. A typed one is looked for in the internal names and the
    /// annotations, so it can fit fields of several event types.
    pub is_picked: bool,
    pub comparison: Comparison,
    pub value: String,
    /// The upper end of a range.
    pub value2: String,
}

/// What a mass edit looks for (`TimeActMassEditFilter`). What is empty isn't looked at, and the rest must all fit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct MassEditFilter {
    pub target: MassEditTarget,
    /// The name, alias or a property of the animation.
    pub animation: String,
    /// The type that was chosen, or else `event` is looked at. An animation must have an event that fits.
    pub event_type: Option<i32>,
    /// The name or type of the event.
    pub event: String,
    pub conditions: Vec<Condition>,
    /// The texts must be the whole name.
    pub exact: bool,
}

pub(super) struct Filter {
    target: MassEditTarget,
    animation: Words,
    event_type: Option<i32>,
    event: Words,
    conditions: Vec<(FieldName, Wanted)>,
}

enum FieldName {
    Picked(String),
    Typed(Words),
}

impl MassEditFilter {
    pub(super) fn question(&self) -> Filter {
        let conditions = self.conditions.iter().map(|condition| {
            let field = condition.field.trim();
            let name = match condition.is_picked && !field.is_empty() {
                true => FieldName::Picked(field.to_owned()),
                false => FieldName::Typed(Words::new(field, self.exact)),
            };
            let (value, value2) = (condition.value.clone(), condition.value2.clone());
            (name, Wanted { comparison: condition.comparison, value, value2 })
        });
        Filter {
            target: self.target,
            animation: Words::new(&self.animation, self.exact),
            event_type: self.event_type,
            event: Words::new(&self.event, self.exact),
            conditions: conditions.filter(|(name, wanted)| !name.is_any() || !wanted.is_empty()).collect(),
        }
    }
}

impl FieldName {
    fn is_any(&self) -> bool {
        matches!(self, Self::Typed(words) if words.is_empty())
    }

    fn fits(&self, field: &Field) -> bool {
        match self {
            Self::Picked(name) => field.name.eq_ignore_ascii_case(name),
            Self::Typed(words) => words.fits(&field.name) || words.fits(&field.annotation),
        }
    }
}

impl Filter {
    fn has_type(&self, event: &Event, label: impl FnOnce() -> String) -> bool {
        match self.event_type {
            Some(event_type) => event.data.event_type == event_type,
            None if self.event.is_empty() => true,
            None => self.event.fits(&label()) || self.event.fits(&event.data.event_type.to_string()),
        }
    }

    /// The fields that meet the conditions, one for each. `None` when one isn't met.
    fn conditions(&self, fields: &[Field]) -> Option<Option<String>> {
        let met = self.conditions.iter().map(|(name, wanted)| {
            let fits = |field: &&Field| name.fits(field) && wanted.fits(&field.value, field.enum_name.as_deref());
            fields.iter().find(fits).map(Field::text)
        });
        let met = met.collect::<Option<Vec<_>>>()?;
        Some((!met.is_empty()).then(|| met.join(", ")))
    }
}

impl Question for Filter {
    fn is_about_events(&self) -> bool {
        self.target == MassEditTarget::Events
    }

    fn animation(&self, reader: &Reader, subject: Subject) -> Option<Option<String>> {
        let fit = animation_fits(&self.animation, reader, subject)?;
        if self.is_about_events() {
            return Some(fit);
        }
        let Animation { data, events, .. } = &**subject.animation;
        let has_type = |event: &Event| self.has_type(event, || event_label(subject.def, event.data.event_type));
        if (self.event_type.is_some() || !self.event.is_empty()) && !events.iter().any(has_type) {
            return None;
        }
        let met = self.conditions(&reader.animation_fields(data))?;
        Some(match (fit, met) {
            (Some(fit), Some(met)) => Some(format!("{fit}, {met}")),
            (fit, met) => fit.or(met),
        })
    }

    fn event_type(&self, event: &Event, label: &str) -> bool {
        self.has_type(event, || label.to_owned())
    }

    fn event(&self, fields: &dyn Fn() -> Vec<Field>) -> Option<Option<String>> {
        if self.conditions.is_empty() {
            return Some(None);
        }
        self.conditions(&fields())
    }
}

/// The fields to choose from for a condition: the times and the parameters of the chosen event type, or the properties that
/// say which animation it is.
pub(super) fn condition_fields(
    reader: &Reader,
    def: Option<&TimeActDef>,
    target: MassEditTarget,
    event_type: Option<i32>,
) -> Vec<FormField> {
    let text = &reader.text;
    if target == MassEditTarget::Animations {
        let fields = Reader::ANIMATION_FIELDS;
        return fields.map(|field| FormField::plain(field.name(), text(field.label_key(), &[]), FieldKind::Any)).into();
    }
    let mut fields = FormField::times(text, FieldKind::Any).to_vec();
    if let Some((def, layout)) = def.and_then(|def| Some((def, def.event(event_type?)?))) {
        fields.extend(FormField::parameters(reader, def, layout, Purpose::Condition));
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, annotation: &str, value: &str) -> Field {
        Field {
            name: name.to_owned(),
            annotation: annotation.to_owned(),
            display_name: name.to_owned(),
            value: value.to_owned(),
            enum_name: None,
        }
    }

    fn condition(field: &str, is_picked: bool, value: &str) -> Condition {
        let (field, value) = (field.to_owned(), value.to_owned());
        Condition { field, is_picked, comparison: Comparison::Equals, value, value2: String::new() }
    }

    fn met(conditions: &[Condition], exact: bool) -> Option<Option<String>> {
        let filter = MassEditFilter { conditions: conditions.to_vec(), exact, ..MassEditFilter::default() };
        filter.question().conditions(&[field("SoundType", "Kind of Sound", "3"), field("SoundID", "", "3")])
    }

    #[test]
    fn every_condition_needs_a_field() {
        assert_eq!(met(&[], false), Some(None));
        assert_eq!(met(&[Condition::default(), condition(" ", true, "")], false), Some(None));
        let both = [condition("sound", false, "3"), condition("SOUNDID", true, "3.0")];
        assert_eq!(met(&both, false), Some(Some("SoundType = 3, SoundID = 3".to_owned())));
        assert_eq!(met(&[condition("sound", false, "3"), condition("", false, "4")], false), None);
        assert_eq!(met(&[condition("Sound", true, "3")], false), None, "a picked one is the whole name");
        assert_eq!(met(&[condition("kind of sound", false, "")], true), Some(Some("SoundType = 3".to_owned())));
        assert_eq!(met(&[condition("kind", false, "")], true), None);
    }
}
