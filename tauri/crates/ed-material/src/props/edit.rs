use sb_contract::{AppError, Project, PropertyEdit, Result};
use sb_core::props::{parse, step};
use sb_fields::{FieldType, Value as FieldText};
use sb_settings::Localization;

use super::rows::speed;
use crate::bank::{MaterialBank, VanillaMaterials};
use crate::edit::{revert_entry, EditMaterials};
use crate::material::{
    indexed, short_name, Change, Entry, EntryField, EntryList, Field, FieldValue, Material, Value, ValueType,
};

/// What a row is for.
enum Place {
    /// A field, or one part of its value.
    Field(Field, Option<usize>),
    Entries(EntryList),
    Entry(EntryList, usize),
    /// The numbers of a texture.
    Floats(usize),
}

impl Place {
    fn parse(path: &str) -> Option<Self> {
        if let Ok(field) = path.parse() {
            return Some(Self::Field(field, None));
        }
        if let Ok(list) = path.parse() {
            return Some(Self::Entries(list));
        }
        if let Some(texture) = path.strip_suffix(".UnkFloats") {
            let (list, index) = indexed(texture)?;
            return (list.parse() == Ok(EntryList::Textures)).then_some(Self::Floats(index));
        }
        let (start, index) = path.strip_suffix(']')?.rsplit_once('[')?;
        let index = index.parse().ok()?;
        if let Ok(list) = start.parse() {
            return Some(Self::Entry(list, index));
        }
        let field = start.parse().ok()?;
        matches!(field, Field::Entry(.., EntryField::Value)).then_some(Self::Field(field, Some(index)))
    }
}

/// The action for an edit in the grid. `None` when it changes nothing.
pub fn action(project: &Project, file: u32, edit: &PropertyEdit) -> Result<Option<EditMaterials>> {
    let words = project.shared.get::<Localization>();
    let (binder, found, material) = project.parts.get::<MaterialBank>()?.material(file)?;
    let vanilla = project.parts.get::<VanillaMaterials>()?.modified(binder, found);
    let gone = || AppError::not_found(words.format("PROPS_No_Field", &[&edit.path()]));
    let place = Place::parse(edit.path()).ok_or_else(gone)?;

    let changes = match (&place, edit) {
        (Place::Entry(list, index), PropertyEdit::Revert { .. }) => return revert_entry(project, file, *list, *index),
        (Place::Entries(list), PropertyEdit::Insert { index, .. }) => {
            let entry = Entry::new(material.source(), *list).ok_or_else(gone)?;
            vec![Change::Insert(*list, *index as usize, entry)]
        }
        (Place::Entries(list), PropertyEdit::Remove { index, .. }) => vec![Change::Remove(*list, *index as usize)],
        (Place::Floats(texture), PropertyEdit::Insert { index, .. }) => {
            vec![Change::InsertFloat(*texture, *index as usize, 0.0)]
        }
        (Place::Floats(texture), PropertyEdit::Remove { index, .. }) => {
            vec![Change::RemoveFloat(*texture, *index as usize)]
        }
        (Place::Field(field, part), _) => {
            let input = Input { material, vanilla: vanilla.map(|material| &**material), words: &words };
            input.changes(*field, *part, edit)?
        }
        _ => return Err(AppError::invalid(words.get("PROPS_Read_Only"))),
    };
    // One that doesn't fit is refused before it is a step
    let mut changed = Material::clone(material);
    if changes.iter().any(|change| changed.change(change).is_none()) {
        return Err(gone());
    }
    let name = match &place {
        Place::Field(Field::Entry(list, index, field), _) => {
            let entry = material.entry(*list, *index).ok_or_else(gone)?;
            format!("{} {}", entry.name(), field.name()).trim().to_owned()
        }
        Place::Floats(index) => format!("{}[{index}].UnkFloats", EntryList::Textures.name()),
        _ => edit.path().to_owned(),
    };
    let step = match edit {
        PropertyEdit::Insert { .. } => "MAT_Action_Add_To",
        PropertyEdit::Remove { .. } => "MAT_Action_Remove_From",
        _ => "MAT_Action_Edit",
    };
    Ok(EditMaterials::of(words.format(step, &[&name, &short_name(&found.key)]), file, changes))
}

struct Input<'a> {
    material: &'a Material,
    /// The game's, when the project changed it.
    vanilla: Option<&'a Material>,
    words: &'a Localization,
}

impl Input<'_> {
    fn refuse(&self, key: &str) -> AppError {
        AppError::invalid(self.words.get(key))
    }

    /// Nothing when the field has the value already.
    fn changes(&self, field: Field, part: Option<usize>, edit: &PropertyEdit) -> Result<Vec<Change>> {
        if let Field::Entry(list, index, EntryField::Type) = field {
            if let Some(old) = self.material.entry(list, index).and_then(|entry| entry.value()) {
                return self.change_type(Field::Entry(list, index, EntryField::Value), &old, edit);
            }
        }
        let gone = || AppError::not_found(self.words.format("PROPS_No_Field", &[&edit.path()]));
        let old = self.material.get(field).ok_or_else(gone)?;
        if let PropertyEdit::Revert { .. } = edit {
            let vanilla = self.vanilla_value(field).ok_or_else(|| self.refuse("PROPS_No_Vanilla"))?;
            return Ok(match (&old, vanilla, part) {
                (FieldValue::Text(old), FieldValue::Text(text), _) if *old != text => {
                    self.material.text_changes(field, &text)
                }
                (FieldValue::Value(old), FieldValue::Value(vanilla), _) if !old.is_same(&vanilla) => {
                    let value = part.map_or(Some(vanilla.clone()), |part| with_part(old, part, &vanilla));
                    let value = value.ok_or_else(|| self.refuse("PROPS_No_Vanilla"))?;
                    vec![Change::Set(field, FieldValue::Value(value))]
                }
                (FieldValue::Key(_), ..) => return Err(self.refuse("PROPS_Read_Only")),
                _ => Vec::new(),
            });
        }
        let old = match old {
            FieldValue::Text(old) => {
                let PropertyEdit::Set { text, .. } = edit else { return Err(self.refuse("PROPS_Read_Only")) };
                let new = text.first().and_then(Option::as_ref).filter(|text| **text != old);
                return Ok(new.map(|text| self.material.text_changes(field, text)).unwrap_or_default());
            }
            // It follows from its text
            FieldValue::Key(_) => return Err(self.refuse("PROPS_Read_Only")),
            FieldValue::Value(old) => old,
        };
        let new = match edit {
            PropertyEdit::Set { text, .. } => self.set(&old, part, text)?,
            PropertyEdit::Step { part: moved, steps, .. } => {
                let moved = part.unwrap_or(*moved as usize);
                self.step(&old, moved, *steps, part.is_some())?
            }
            _ => return Err(self.refuse("PROPS_Fixed_Length")),
        };
        Ok(if new.is_same(&old) { Vec::new() } else { vec![Change::Set(field, FieldValue::Value(new))] })
    }

    /// The value of the same field in the game's material. An entry is found by its name.
    fn vanilla_value(&self, field: Field) -> Option<FieldValue> {
        let vanilla = self.vanilla?;
        let Field::Entry(list, index, field) = field else { return vanilla.get(field) };
        let name = self.material.entry(list, index)?.name();
        let same = vanilla.list(list).position(|entry| entry.name() == name)?;
        vanilla.get(Field::Entry(list, same, field))
    }

    /// A param with another type gets the value 0 or false (`MatParamTypeChange.cs`).
    fn change_type(&self, field: Field, old: &Value, edit: &PropertyEdit) -> Result<Vec<Change>> {
        let source = self.material.source();
        let new = match edit {
            PropertyEdit::Set { text, .. } => {
                let Some(text) = text.first().and_then(Option::as_ref) else { return Ok(Vec::new()) };
                let refuse = || AppError::invalid(self.words.format("PROPS_Invalid_Option", &[text]));
                ValueType::parse(text, source).ok_or_else(refuse)?
            }
            PropertyEdit::Revert { .. } => {
                let vanilla = self.vanilla_value(field);
                let Some(FieldValue::Value(vanilla)) = vanilla else { return Err(self.refuse("PROPS_No_Vanilla")) };
                vanilla.value_type().ok_or_else(|| self.refuse("PROPS_No_Vanilla"))?
            }
            _ => return Err(self.refuse("PROPS_Read_Only")),
        };
        if Some(new) == old.value_type() {
            return Ok(Vec::new());
        }
        Ok(vec![Change::Set(field, FieldValue::Value(new.default_value()))])
    }

    /// The value with the texts that are there, one for each part, or for the one part of the row.
    fn set(&self, old: &Value, part: Option<usize>, text: &[Option<String>]) -> Result<Value> {
        let mut new = old.clone();
        let first = part.unwrap_or(0);
        for (part, text) in text.iter().enumerate() {
            let Some(text) = text else { continue };
            self.set_part(&mut new, first + part, |ty, _| parse(ty, text, self.words))?;
        }
        Ok(new)
    }

    fn step(&self, old: &Value, part: usize, steps: f64, is_intensity: bool) -> Result<Value> {
        let mut new = old.clone();
        let size = match old {
            Value::Floats(values) if is_intensity => speed(&values[part.min(values.len())..]),
            // The row of a colour's intensity has its own step
            Value::Floats(values) => speed(values),
            _ => 1.0,
        };
        self.set_part(&mut new, part, |ty, value| step(ty, value, steps, size, None, self.words))?;
        if let (true, Value::Floats(values)) = (is_intensity, &mut new) {
            if let Some(value) = values.get_mut(part) {
                *value = value.max(0.0);
            }
        }
        Ok(new)
    }

    fn set_part(
        &self,
        value: &mut Value,
        part: usize,
        new: impl FnOnce(&FieldType, &FieldText) -> Result<FieldText>,
    ) -> Result<()> {
        let gone = || self.refuse("PROPS_Read_Only");
        match value {
            Value::None => return Err(gone()),
            Value::Bool(value) if part == 0 => {
                *value = matches!(new(&FieldType::Bool, &FieldText::Bool(*value))?, FieldText::Bool(true));
            }
            Value::Bool(_) => return Err(gone()),
            Value::Ints(values) => {
                let value = values.get_mut(part).ok_or_else(gone)?;
                if let FieldText::I32(new) = new(&FieldType::I32, &FieldText::I32(*value))? {
                    *value = new;
                }
            }
            Value::Floats(values) => {
                let value = values.get_mut(part).ok_or_else(gone)?;
                if let FieldText::F32(new) = new(&FieldType::F32, &FieldText::F32(*value))? {
                    *value = new;
                }
            }
        }
        Ok(())
    }
}

/// The value with one part of another one.
fn with_part(value: &Value, part: usize, other: &Value) -> Option<Value> {
    let (Value::Floats(values), Value::Floats(others)) = (value, other) else { return None };
    let mut values = values.clone();
    *values.get_mut(part)? = *others.get(part)?;
    Some(Value::Floats(values))
}
