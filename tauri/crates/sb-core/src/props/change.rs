use sb_contract::{AppError, PropertyEdit, Result};
use sb_fields::{Access, FieldDesc, FieldPath, FieldType, Object, ObjectValue, Step, TypeRef, Value};
use sb_settings::settings::Localization;

use super::text::{self, part_type};

/// An edit of one object that is checked and ready. An action keeps one for each object of the target and calls
/// [`swap`](Self::swap) to do, undo and redo it.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldChange {
    path: FieldPath,
    what: What,
}

#[derive(Debug, Clone, PartialEq)]
enum What {
    Set(Value),
    Insert { index: usize, value: Option<Value> },
    Remove { index: usize },
}

impl FieldChange {
    /// What the edit means for this object, or `None` when it has that value already. `vanilla` is the same object in the
    /// game's own data, for a revert.
    pub fn of(
        object: &dyn Object,
        edit: &PropertyEdit,
        vanilla: Option<&dyn Object>,
        words: &Localization,
    ) -> Result<Option<Self>> {
        let gone = || AppError::not_found(words.format("PROPS_No_Field", &[&edit.path()]));
        let path: FieldPath = edit.path().parse().map_err(|_| gone())?;
        let current = path.get(object).map_err(|_| gone())?;
        let found = find(object, &path).ok_or_else(gone)?;
        let refuse = |key: &str| Err(AppError::refused(words.get(key)));
        let is_list = || matches!(found.ty.required(), FieldType::List(_)) && current.len().is_some();

        let new = match edit {
            PropertyEdit::Insert { index, .. } | PropertyEdit::Remove { index, .. } if !is_list() => {
                let _ = index;
                return refuse("PROPS_Fixed_Length");
            }
            PropertyEdit::Insert { index, entry, .. } => {
                let index = *index as usize;
                if current.len().is_none_or(|count| index > count) {
                    return Err(gone());
                }
                let value = match entry {
                    Some(entry) => Some(entry_of(&found.ty, entry).ok_or_else(gone)?),
                    None => None,
                };
                return Ok(Some(Self { path, what: What::Insert { index, value } }));
            }
            PropertyEdit::Remove { index, .. } => {
                let index = *index as usize;
                if current.len().is_none_or(|count| index >= count) {
                    return Err(gone());
                }
                return Ok(Some(Self { path, what: What::Remove { index } }));
            }
            _ if !found.can_set => return refuse("PROPS_Read_Only"),
            PropertyEdit::Set { text, .. } => set(&found.ty, &current, text, words)?,
            PropertyEdit::Step { part, steps, .. } => step(&found.ty, &current, *part, *steps, words)?,
            PropertyEdit::Revert { .. } => match vanilla.and_then(|vanilla| path.get(vanilla).ok()) {
                Some(value) => value,
                None => return refuse("PROPS_No_Vanilla"),
            },
        };
        Ok((new != current).then_some(Self { path, what: What::Set(new) }))
    }

    /// Makes the change and becomes its opposite. After an error the object and this are as they were.
    pub fn swap(&mut self, object: &mut dyn Object) -> Result<()> {
        self.what = match self.what.clone() {
            What::Set(value) => What::Set(self.path.set(object, value)?),
            What::Insert { index, value } => {
                self.path.insert(object, index, value)?;
                What::Remove { index }
            }
            What::Remove { index } => {
                let value = self.path.remove(object, index)?;
                What::Insert { index, value: Some(value) }
            }
        };
        Ok(())
    }

    pub fn path(&self) -> &FieldPath {
        &self.path
    }
}

/// Every part that has a text, put into the value that is there.
fn set(ty: &FieldType, current: &Value, texts: &[Option<String>], words: &Localization) -> Result<Value> {
    let wrong = || AppError::invalid(words.format("PROPS_Invalid_Value", &[&""]));
    let ty = ty.required();
    // An object of another type, such as the shape of a region
    if let (FieldType::AnyOf(..), [Some(name)]) = (ty, texts) {
        let is_it = matches!(current, Value::Object(object) if text::short_name(&object.ty.name) == name);
        return if is_it { Ok(current.clone()) } else { new_of(ty, name).ok_or_else(wrong) };
    }
    let Some((part_type, count)) = part_type(ty) else {
        return match texts {
            [Some(text)] => text::parse(ty, text, words),
            [None] => Ok(current.clone()),
            _ => Err(wrong()),
        };
    };
    // A colour without its alpha has three
    if texts.is_empty() || texts.len() > count {
        return Err(wrong());
    }
    if texts.iter().all(Option::is_none) {
        return Ok(current.clone());
    }
    let mut value = if matches!(current, Value::Null) { ty.default_value() } else { current.clone() };
    for (at, text) in texts.iter().enumerate() {
        if let Some(text) = text {
            set_part(&mut value, at, text::parse(&part_type, text, words)?).ok_or_else(wrong)?;
        }
    }
    Ok(value)
}

/// Leaves the other parts bit for bit as they are.
fn set_part(value: &mut Value, at: usize, part: Value) -> Option<()> {
    if let (Value::Color(color), &Value::U8(part)) = (&mut *value, &part) {
        *[&mut color.r, &mut color.g, &mut color.b, &mut color.a].into_iter().nth(at)? = part;
        return Some(());
    }
    let Value::F32(part) = part else { return None };
    let slot = match value {
        Value::Vector2(v) => [&mut v.x, &mut v.y].into_iter().nth(at),
        Value::Vector3(v) => [&mut v.x, &mut v.y, &mut v.z].into_iter().nth(at),
        Value::Vector4(v) => [&mut v.x, &mut v.y, &mut v.z, &mut v.w].into_iter().nth(at),
        Value::Quaternion(v) => [&mut v.x, &mut v.y, &mut v.z, &mut v.w].into_iter().nth(at),
        _ => None,
    };
    *slot? = part;
    Some(())
}

fn step(ty: &FieldType, current: &Value, part: u32, steps: f64, words: &Localization) -> Result<Value> {
    let wrong = || AppError::invalid(words.format("PROPS_Invalid_Value", &[&text::format(current)]));
    let ty = ty.required();
    let size = text::step_size(ty).ok_or_else(wrong)?;
    let Some((part_type, count)) = part_type(ty) else {
        return if part == 0 { text::step(ty, current, steps, size, None, words) } else { Err(wrong()) };
    };
    let part = part as usize;
    let value = text::parts(current).get(part).and_then(|text| part_type.parse(text).ok()).ok_or_else(wrong)?;
    let moved = text::step(&part_type, &value, steps, size, None, words)?;
    let mut texts = vec![None; count];
    texts[part] = Some(text::format(&moved));
    set(ty, current, &texts, words)
}

/// A new entry of a list that has several kinds of them.
fn entry_of(list: &FieldType, name: &str) -> Option<Value> {
    new_of(list.element()?.required(), name)
}

/// An object as it is made, of the one of several types that has this name.
fn new_of(ty: &FieldType, name: &str) -> Option<Value> {
    let FieldType::AnyOf(_, types) = ty else { return None };
    let ty = types.iter().find(|ty| text::short_name(&ty.name) == name)?;
    Some(ObjectValue::new(ty.clone()).into())
}

struct Found {
    ty: FieldType,
    can_set: bool,
}

/// The type at a path and whether the user may set it. The object itself is asked where the types don't say what is there.
fn find(object: &dyn Object, path: &FieldPath) -> Option<Found> {
    let mut found = Found { ty: FieldType::Object(object.object_type()), can_set: true };
    for (at, step) in path.steps().iter().enumerate() {
        found = match step {
            Step::Index(_) => Found { ty: found.ty.element()?.clone(), can_set: true },
            Step::Field(name) => {
                if let Some((part, _)) = part_type(found.ty.required()) {
                    Found { ty: part, can_set: found.can_set }
                } else {
                    let ty = match found.ty.required() {
                        FieldType::Object(ty) => ty.clone(),
                        _ => object_type(object, &path.steps()[..at])?,
                    };
                    let field = ty.field(name)?;
                    Found { ty: field.ty.clone(), can_set: can_set(field) }
                }
            }
        };
    }
    Some(found)
}

fn object_type(object: &dyn Object, steps: &[Step]) -> Option<TypeRef> {
    match FieldPath::from(steps.to_vec()).get(object).ok()? {
        Value::Object(object) => Some(object.ty),
        _ => None,
    }
}

pub(super) fn can_set(field: &FieldDesc) -> bool {
    field.access == Access::ReadWrite
}
