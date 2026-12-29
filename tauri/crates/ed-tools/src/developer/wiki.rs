//! Copy wiki text for the project in editor order. Fields that are absent
//! in this regulation keep their row in the table, with a blank offset.
use ed_param::{
    assets::{FieldMeta, ParamAssets, ParamMeta},
    bank::ParamBanks,
};
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_params::{Column, Param};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::Deserialize;
use std::fmt::Write;
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperWiki")]
pub(super) struct Wiki {
    pub param: Option<String>,
}

fn prefix(game: ProjectType) -> &'static str {
    use ProjectType::*;
    match game {
        DES => "des",
        DS1 | DS1R => "ds1",
        DS2 | DS2S => "ds2",
        DS3 => "ds3",
        SDT => "sdt",
        BB => "bb",
        ER => "er",
        AC6 => "ac6",
        _ => "XXX",
    }
}

fn notes(ns: &str, field: &FieldMeta) -> String {
    let mut notes = Vec::new();
    if !field.refs.is_empty() {
        let references =
            field.refs.iter().map(|r| format!("[[{ns}-refmat:param:{}]]", r.param)).collect::<Vec<_>>().join(", ");
        notes.push(format!("This field refers to the following params: {references}"));
    }
    if !field.fmg_refs.is_empty() {
        let references = field.fmg_refs.iter().map(|r| r.fmg.as_str()).collect::<Vec<_>>().join(", ");
        notes.push(format!("This field refers to the following text files: {references}"));
    }
    if let Some(key) = &field.enum_name {
        notes.push(format!("This field uses the following enum: {key}"));
    }
    if field.is_bool {
        notes.push("This field is a boolean.".to_owned());
    }
    if field.is_padding {
        notes.push("This field is padding.".to_owned());
    }
    if field.flag_alias.is_some() {
        notes.push(format!("This field takes an [[{ns}-refmat:event-flag-list|Event Flag ID]]."));
    }
    if field.particle_alias {
        notes.push(format!("This field takes an [[{ns}-refmat:particle-list|Particle ID]]."));
    }
    notes.join("\n\n")
}

fn offset(column: &Column) -> String {
    let byte = column.byte_offset();
    let start = column.bit_offset();
    match column.bit_size() {
        None => format!("{byte:x}"),
        Some(1) => format!("{byte:x} [{start}]"),
        Some(size) => format!("{byte:x} [{start}-{}]", start + size - 1),
    }
}

fn page(game: ProjectType, name: &str, param: &Param, meta: Option<&ParamMeta>, description: &str) -> Result<String> {
    let ns = prefix(game);
    let def = param.applied_paramdef().ok_or_else(|| AppError::invalid(format!("Missing PARAMDEF for {name}.")))?;
    let mut text =
        format!("====== {name} ======\n===== Fields =====\n^ Field ^ Type ^ Offset ^ Description ^ Notes ^\n");
    let description = description.replace('\n', " ").replace('|', "-").replace('^', "<nowiki>^</nowiki>");
    // Multiple versions can have the same name, so use the definition index.
    let mut columns = param.columns().iter().peekable();
    for (i, field) in def.fields.iter().enumerate() {
        let offset = columns.next_if(|c| c.field_index() == i).map(offset).unwrap_or_default();
        let notes = meta.and_then(|m| m.fields.get(i)).map(|m| notes(ns, m)).unwrap_or_default();
        writeln!(
            text,
            "| {} | ''{}'' | ''0x{offset}'' | {description} | {notes} |",
            field.internal_name, field.display_type
        )
        .unwrap();
    }
    if let Some(meta) = meta.filter(|m| !m.inline_enums.is_empty()) {
        text.push_str("\n\n\n===== Enums =====\n");
        for (name, options) in &meta.inline_enums {
            write!(text, "\n\n==== {name} ====\n^ Option ^ Description ^ Notes ^\n").unwrap();
            for (key, label) in options {
                writeln!(text, "| ''{key}'' | {label} | |").unwrap();
            }
        }
    }
    Ok(text)
}

pub(super) fn export(p: &Project, query: Wiki) -> Result<String> {
    super::enabled(&p.shared)?;
    let bank = &p.parts.get::<ParamBanks>()?.primary;
    let assets = p.parts.get::<ParamAssets>()?;
    let settings = p.shared.get::<Settings>();
    let language = &settings.param_editor.ParamEditor_Annotation_Language;
    let description = |param: &Param| {
        param
            .applied_paramdef()
            .and_then(|def| assets.param_annotation(&def.param_type, language))
            .map_or("", |a| a.description.as_str())
    };
    if let Some(name) = query.param {
        let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
        let doc = bank.get(&name).ok_or_else(|| AppError::invalid(format!("Unknown param {name}.")))?;
        let param = doc.param();
        let meta = param.applied_paramdef().and_then(|def| assets.meta(&def.param_type));
        return page(game, &name, param, meta, description(param));
    }
    let mut text = "^ Param ^ Description ^\n".to_owned();
    for doc in bank.docs() {
        let description = description(doc.param()).replace('\n', ", ").replace('|', "-");
        writeln!(text, "| [[XXX-refmat:param:{}]] | {description} |", doc.name).unwrap();
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_params::{DefType, Field, ParamDef};
    use std::sync::Arc;

    #[test]
    fn wiki_keeps_bit_ranges_references_and_inline_options_in_order() {
        let mut def = ParamDef::default();
        for (name, bits) in [("enable", 1), ("kind", 3)] {
            let mut field = Field::new(&def, DefType::U8, name);
            field.bit_size = bits;
            def.fields.push(field);
        }
        let xml =
            br#"<PARAMMETA XmlVersion="0"><Enums><Enum Name="Choice"><Option Value="7" Name="Seven"/></Enum></Enums>
            <Field><enable IsBool=""/><kind Refs="Set,Other" Enum="Choice"/></Field></PARAMMETA>"#;
        let (meta, _) = ParamMeta::from_xml(xml, &def).unwrap();
        let param = Param::from_paramdef(Arc::new(def), false, 0).unwrap();
        let text = page(ProjectType::DS1R, "Test", &param, Some(&meta), "Move|1\n^").unwrap();
        assert!(text.contains("''0x0 [0]'' | Move-1 <nowiki>^</nowiki> | This field is a boolean."));
        assert!(text.contains("''0x0 [1-3]''"));
        assert!(text.contains("[[ds1-refmat:param:Set]], [[ds1-refmat:param:Other]]"));
        assert!(text.ends_with("| ''7'' | Seven | |\n"));
    }
}
