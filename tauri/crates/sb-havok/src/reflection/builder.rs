//! Turns types that only hold what they declare themselves into a [`TypeTable`], with identities and inherited values.

use super::types::{optional, TemplateValue, TypeData, TypeTable};
use sb_io::{Error, Result};
use std::sync::Arc;

/// Builds the types in index order. The order matters for the registries' output: a type takes every value it doesn't
/// declare from a parent that is already built, but only declared values from one that isn't.
pub(crate) fn build(mut types: Vec<TypeData>) -> Result<TypeTable> {
    check_references(&types)?;
    let identities = identities_of_checked(&types)?;
    for (ty, identity) in types.iter_mut().zip(identities) {
        ty.identity = identity;
    }

    let mut field_count = 0;
    for index in 0..types.len() {
        let mut ancestors = Vec::new();
        let mut next = types[index].parent;
        while let Some(parent) = next.map(|p| p as usize) {
            if parent == index || ancestors.contains(&parent) {
                return Err(Error::invalid_data(format!("The type {} inherits from itself.", types[index].identity)));
            }
            ancestors.push(parent);
            next = if parent < index { None } else { types[parent].parent };
        }
        if ancestors.is_empty() {
            continue;
        }

        let mut ty = std::mem::take(&mut types[index]);
        let mut fields = Vec::new();
        let mut interfaces = Vec::new();
        for &ancestor in ancestors.iter().rev() {
            let (built, parent) = (ancestor < index, &types[ancestor]);
            fields.extend_from_slice(&parent.fields);
            interfaces.extend_from_slice(&parent.interfaces);

            let takes = |component| ty.optionals & component == 0 && (built || parent.optionals & component != 0);
            let (format, size_align, sub_type) =
                (takes(optional::FORMAT), takes(optional::SIZE_ALIGN), takes(optional::SUB_TYPE));
            if format {
                ty.format = parent.format;
            }
            if size_align {
                ty.size = parent.size;
                ty.alignment = parent.alignment;
            }
            if sub_type {
                ty.sub_type = parent.sub_type;
            }
        }
        field_count += fields.len() + interfaces.len();
        if field_count > MAX_FIELDS {
            return Err(Error::invalid_data("The types inherit too much from each other."));
        }
        fields.append(&mut ty.fields);
        interfaces.append(&mut ty.interfaces);
        ty.fields = fields;
        ty.interfaces = interfaces;
        types[index] = ty;
    }

    Ok(TypeTable::new(types))
}

/// The identities of types: the name with its template arguments.
pub(crate) fn identities(types: &[TypeData]) -> Result<Vec<Arc<str>>> {
    check_references(types)?;
    identities_of_checked(types)
}

/// A few types of a damaged file could take up any amount of memory by taking over from each other: the identities and
/// fields of all types together are limited to many times what the largest registry has.
const MAX_TOTAL: usize = 1 << 25;
const MAX_FIELDS: usize = 1 << 21;

fn identities_of_checked(types: &[TypeData]) -> Result<Vec<Arc<str>>> {
    let mut identities = vec![None; types.len()];
    let mut length = 0;
    for index in 0..types.len() {
        length += set_identity(types, index, &mut identities, 0)?.len();
        if length > MAX_TOTAL {
            return Err(Error::invalid_data("The template arguments of the types refer to each other too much."));
        }
    }
    Ok(identities.into_iter().flatten().collect())
}

fn set_identity(types: &[TypeData], index: usize, identities: &mut [Option<Arc<str>>], depth: u32) -> Result<Arc<str>> {
    /// Far deeper than any real template, and longer than any real identity: template arguments that refer to each
    /// other in a damaged file would otherwise recurse forever or grow without end.
    const MAX_DEPTH: u32 = 64;
    const MAX_LENGTH: usize = 1 << 13;

    if let Some(identity) = &identities[index] {
        return Ok(identity.clone());
    }
    let ty = &types[index];
    let identity: Arc<str> = if ty.template_parameters.is_empty() {
        ty.name.clone()
    } else {
        let mut identity = format!("{}<", ty.name);
        for (i, parameter) in ty.template_parameters.iter().enumerate() {
            if i > 0 {
                identity.push_str(", ");
            }
            match parameter.value {
                TemplateValue::Value(value) => identity.push_str(&value.to_string()),
                TemplateValue::Type(argument) if depth < MAX_DEPTH && identity.len() < MAX_LENGTH => {
                    identity.push_str(&set_identity(types, argument as usize, identities, depth + 1)?)
                }
                TemplateValue::Type(_) => {
                    return Err(Error::invalid_data(format!("The template arguments of {} are too deep.", ty.name)))
                }
            }
        }
        identity.push('>');
        identity.into()
    };
    identities[index] = Some(identity.clone());
    Ok(identity)
}

fn check_references(types: &[TypeData]) -> Result<()> {
    for ty in types {
        let arguments = ty.template_parameters.iter().filter_map(|p| match p.value {
            TemplateValue::Type(i) => Some(i),
            TemplateValue::Value(_) => None,
        });
        let references = (ty.parent.into_iter())
            .chain(ty.sub_type)
            .chain(arguments)
            .chain(ty.fields.iter().map(|f| f.ty))
            .chain(ty.properties.iter().flatten().map(|p| p.ty))
            .chain(ty.interfaces.iter().map(|i| i.ty));
        for reference in references {
            if reference as usize >= types.len() {
                return Err(Error::invalid_data(format!(
                    "The type {} refers to type {reference}, but there are only {}.",
                    ty.name,
                    types.len()
                )));
            }
        }
    }
    Ok(())
}
