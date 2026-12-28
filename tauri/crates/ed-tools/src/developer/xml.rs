//! Convert an unpacked folder of binary PARAMDEFs using ParamDefHelper's
//! field selection and defaults. Escape values in both text and attributes.
use super::{
    output::{existing, Output},
    report::Report,
};
use sb_contract::{AppError, InFile, Result, TaskContext};
use sb_params::{DefType, EditFlags, Field, ParamDef};
use std::{collections::HashSet, fmt::Write, fs};

fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn field_xml(text: &mut String, field: &Field) {
    let mut declaration = field.to_string();
    if let Some(value) = &field.default {
        let value = value.to_string();
        if value != "0" {
            write!(declaration, " = {value}").unwrap();
        }
    }
    writeln!(text, "    <Field Def=\"{}\">", escape(&declaration)).unwrap();
    let mut tag = |key: &str, value: &str| writeln!(text, "      <{key}>{}</{key}>", escape(value)).unwrap();
    tag("DisplayName", &field.display_name);
    let has_enum = !DefType::ALL.iter().any(|kind| kind.name() == field.internal_type);
    if has_enum {
        tag("Enum", &field.internal_type);
    }
    if let Some(description) = &field.description {
        tag("Description", description);
    }
    if field.display_type != DefType::Dummy8 && field.edit_flags == EditFlags::NONE {
        tag("EditFlags", "None");
    }
    if !has_enum {
        if let Some(minimum) = &field.minimum {
            tag("Minimum", &minimum.to_string());
        }
    }
    if let Some(maximum) = &field.maximum {
        tag("Maximum", &maximum.to_string());
    }
    if !has_enum {
        if let Some(increment) = &field.increment {
            let increment = increment.to_string();
            if increment != "1" {
                tag("Increment", &increment);
            }
        }
    }
    if field.sort_id != 0 {
        tag("SortID", &field.sort_id.to_string());
    }
    for (key, value) in [("UnkB8", &field.unk_b8), ("UnkC0", &field.unk_c0), ("UnkC8", &field.unk_c8)] {
        if let Some(value) = value {
            tag(key, value);
        }
    }
    text.push_str("    </Field>\n");
}

fn to_xml(def: &ParamDef) -> String {
    let flag = |v| if v { "True" } else { "False" };
    let mut text=format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<PARAMDEF XmlVersion=\"2\">\n  <ParamType>{}</ParamType>\n  <Index>65</Index>\n  <DataVersion>{}</DataVersion>\n  <BigEndian>{}</BigEndian>\n  <Unicode>{}</Unicode>\n  <FormatVersion>{}</FormatVersion>\n  <Fields>\n",
        escape(&def.param_type),def.data_version,flag(def.big_endian),flag(def.unicode),def.format_version);
    for field in &def.fields {
        field_xml(&mut text, field);
    }
    text.push_str("  </Fields>\n</PARAMDEF>\n");
    text
}

pub(super) fn convert(cx: &TaskContext, source: &str, to: &Output) -> Result<Report> {
    let directory = existing(source)?;
    if directory == to.root() {
        return Err(AppError::invalid("Choose a separate folder for the XML exports."));
    }
    let mut files = Vec::new();
    for item in fs::read_dir(&directory).in_file(&directory)? {
        let item = item.in_file(&directory)?;
        if item.file_type().in_file(item.path())?.is_file() {
            files.push(item.path());
        }
        cx.check()?;
    }
    files.sort();
    let mut names = HashSet::new();
    let mut report = Report::default();
    for path in &files {
        let name = path.to_string_lossy();
        report.checking(cx, &name, files.len())?;
        let mut export = || -> Result<()> {
            let stem =
                path.file_stem().and_then(|v| v.to_str()).ok_or_else(|| AppError::invalid("Invalid file name."))?;
            let (def, _) = sb_containers::read_file::<ParamDef>(&fs::read(path).in_file(path)?)?;
            if !names.insert(stem.to_lowercase()) {
                return Err(AppError::conflict(format!("Duplicate XML name {stem}.xml")));
            }
            to.bytes(cx, &mut report, &format!("{stem}.xml"), to_xml(&def).as_bytes())
        };
        if let Err(error) = export() {
            cx.check()?;
            report.failed(name, error);
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_params::Value;

    #[test]
    fn def_xml_round_trips_labels_descriptions_and_defaults() {
        let mut def = ParamDef { param_type: "MY_TEST_PARAM".to_owned(), ..Default::default() };
        let mut field = Field::new(&def, DefType::S32, "index");
        field.description = Some("x > y, \"quoted\" & <lit>".to_owned());
        field.display_name = "A & B".to_owned();
        field.default = Some(Value::F32(-3.));
        def.fields.push(field);
        let text = to_xml(&def);
        assert!(text.contains("<DisplayName>A &amp; B</DisplayName>"));
        assert!(text.contains("Def=\"s32 index = -3\""));
        let loaded = ParamDef::from_xml(text.as_bytes(), false).unwrap();
        assert_eq!(loaded.param_type, def.param_type);
        assert_eq!(loaded.fields[0].description, def.fields[0].description);
        assert_eq!(loaded.fields[0].default, def.fields[0].default);
    }
}
