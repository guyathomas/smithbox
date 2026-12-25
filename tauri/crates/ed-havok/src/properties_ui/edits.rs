use sb_contract::{AppError, Description, Project, PropertyEdit, Result};
use sb_core::props::{format, parse, step};
use sb_fields::Value as Plain;
use sb_havok::reflection::{type_flags, ArrayShape, Type, TypeKind};
use sb_havok::{HavokDocument, Items, Value};
use sb_settings::Localization;

use super::paths::{self, Found};
use super::search::leads_to_objects;
use super::values::Kind;
use crate::bank::HavokBank;
use crate::doc_model::{class_of, is_fixed, Draft, HavokAction, HavokDoc, Place};

/// The step for an edit of a row. `None` when nothing changes.
pub(super) fn action(
    project: &Project,
    doc: &HavokDoc,
    base: &Place,
    edit: &PropertyEdit,
) -> Result<Option<HavokAction>> {
    let words = &*project.shared.get::<Localization>();
    let document = doc.document();
    let gone = || AppError::not_found(words.format("PROPS_No_Field", &[&edit.path()]));
    let found = paths::find(document, base, edit.path()).ok_or_else(gone)?;
    let mut draft = doc.draft();
    let key = match edit {
        PropertyEdit::Insert { index, .. } => {
            add(&mut draft, document, &found, *index as usize, words)?;
            "HAVOK_Properties_Step_Add"
        }
        PropertyEdit::Remove { index, .. } => {
            let list = list_of(document, &found, words)?;
            draft.remove(list, *index as usize)?;
            "HAVOK_Properties_Step_Remove"
        }
        _ => {
            let old = found.place.value(document).ok_or_else(gone)?;
            let Some(new) = changed(project, doc, &found, &old, edit, words)? else { return Ok(None) };
            draft.set(&found.place, new)?;
            "HAVOK_Properties_Step_Set"
        }
    };
    let name = edit.path().rsplit('.').next().unwrap_or_default();
    let description = Description::new(words.format(key, &[&name]));
    Ok(Some(HavokAction::new(description, doc.id, draft.finish()?)))
}

/// The new value, if it is another one.
fn changed(
    project: &Project,
    doc: &HavokDoc,
    found: &Found,
    old: &Value,
    edit: &PropertyEdit,
    words: &Localization,
) -> Result<Option<Value>> {
    let refuse = |key: &str| Err(AppError::refused(words.get(key)));
    if let PropertyEdit::Revert { .. } = edit {
        let bank = project.parts.get::<HavokBank>()?;
        let comparison = bank.file_of(doc.id).and_then(|(_, entry)| bank.comparison(project, entry.uid));
        return match comparison.and_then(|comparison| comparison.original(doc.document(), &found.place)) {
            Some(original) if !leads_to_objects(&original) && !leads_to_objects(old) => {
                Ok((original != *old).then_some(original))
            }
            _ => refuse("PROPS_No_Vanilla"),
        };
    }
    let ty = found.place.ty(doc.document()).ok_or_else(crate::doc_model::gone)?;
    let kind = match found.row {
        Some(_) => paths::matrix_size(ty).map(Kind::of_row),
        None => Kind::of(ty),
    };
    let Some((kind, parts)) =
        kind.and_then(|kind| Some((kind.read(old, found.row)?, kind))).map(|(parts, kind)| (kind, parts))
    else {
        return refuse("PROPS_Read_Only");
    };
    let wrong = |text: &str| AppError::invalid(words.format("PROPS_Invalid_Value", &[&text]));
    let mut new = parts.clone();
    match edit {
        PropertyEdit::Set { text, .. } => {
            if text.len() != parts.len() {
                return Err(wrong(""));
            }
            for (part, text) in new.iter_mut().zip(text) {
                if let Some(text) = text {
                    *part = parse(&kind.ty, text, words)?;
                }
            }
        }
        PropertyEdit::Step { part, steps, .. } => {
            let part = new.get_mut(*part as usize).ok_or_else(|| wrong(""))?;
            let size = kind.step.ok_or_else(|| wrong(&format(part)))?;
            *part = step(&kind.ty, part, *steps, size, None, words)?;
        }
        _ => return refuse("PROPS_Read_Only"),
    }
    if same(&new, &parts) {
        return Ok(None);
    }
    kind.write(old, found.row, &new)
        .map(Some)
        .ok_or_else(|| wrong(&new.iter().map(format).collect::<Vec<_>>().join(", ")))
}

/// Also two that aren't numbers, which would be a change each time otherwise.
fn same(a: &[Plain], b: &[Plain]) -> bool {
    let same = |(a, b): (&Plain, &Plain)| match (a, b) {
        (Plain::F32(a), Plain::F32(b)) => a == b || a.is_nan() && b.is_nan(),
        (Plain::F64(a), Plain::F64(b)) => a == b || a.is_nan() && b.is_nan(),
        _ => a == b,
    };
    a.iter().zip(b).all(same)
}

/// A list that entries can be added to and removed from.
fn list_of<'a>(document: &HavokDocument, found: &'a Found, words: &Localization) -> Result<&'a Place> {
    let ty = found.place.ty(document);
    let is_list = |ty: &Type| {
        let is_matrix = paths::matrix_size(*ty).is_some();
        let is_vector = matches!(ty.array_shape(), ArrayShape::Vector4 | ArrayShape::Quaternion);
        ty.kind() == TypeKind::Array && !is_fixed(*ty) && !is_matrix && !is_vector
    };
    match ty.filter(is_list) {
        Some(_) if found.place.items(document).is_some() => Ok(&found.place),
        _ => Err(AppError::refused(words.get("PROPS_Fixed_Length"))),
    }
}

/// Adds an entry with default values (`PropEditorGenericList`). One of an abstract class takes the class of the first entry.
fn add(draft: &mut Draft, document: &HavokDocument, found: &Found, index: usize, words: &Localization) -> Result<()> {
    let list = list_of(document, found, words)?;
    let ty = list.ty(document).and_then(Type::inherited_sub_type);
    let ty = ty.ok_or_else(|| AppError::refused(words.get("PROPS_Fixed_Length")))?;
    if index > list.items(document).map_or(0, Items::len) {
        return Err(crate::doc_model::gone());
    }
    let is_pointer = ty.kind() == TypeKind::Pointer;
    if !is_pointer {
        return draft.insert(list, index, Value::default_of(ty));
    }
    let class = ty.inherited_sub_type();
    let is_abstract =
        |ty: &Type| ty.flags & (type_flags::ABSTRACT | type_flags::INTERFACE) != 0 || ty.kind() != TypeKind::Record;
    let first = || {
        let count = list.items(document).map_or(0, Items::len);
        let place = (0..count).find_map(|index| list.item(index).target(document))?;
        Some(place.record(document)?.ty())
    };
    let Some(new) = class.filter(|ty| !is_abstract(ty)).or_else(first) else {
        let name = class.map_or_else(String::new, |ty| match ty.kind() {
            TypeKind::Record => class_of(ty).name.to_string(),
            _ => ty.identity.to_string(),
        });
        return Err(AppError::refused(words.format("HAVOK_PropertyView_Add_List_Entry_Abstract_TT", &[&name])));
    };
    let record = draft.record(&new.identity)?;
    let object = draft.add(record);
    draft.insert(list, index, object)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_number_stays() {
        let nan = [Plain::F32(f32::NAN), Plain::F32(1.0)];
        assert!(same(&nan, &nan));
        assert!(!same(&nan, &[Plain::F32(f32::NAN), Plain::F32(2.0)]));
    }
}
