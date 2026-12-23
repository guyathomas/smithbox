use indexmap::IndexMap;
use serde::Serialize;
use ts_rs::TS;

use super::{key_of, EntryList, EntryRef, Material, Value};

/// How bad it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// The game can't read the file, or it can't be written.
    Error,
    /// No material of the game is like that.
    Warning,
}

/// Something wrong with a material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    /// The text is `MAT_Check_<code>`, filled with `args`.
    pub code: &'static str,
    /// The param, sampler, texture or field it is about, to search for. Can be empty.
    pub target: String,
    pub args: Vec<String>,
}

impl Finding {
    pub(crate) fn warning<const N: usize>(code: &'static str, target: &str, args: [&str; N]) -> Self {
        Self::new(Severity::Warning, code, target, args)
    }

    fn new<const N: usize>(severity: Severity, code: &'static str, target: &str, args: [&str; N]) -> Self {
        Self { severity, code, target: target.to_owned(), args: args.map(str::to_owned).into() }
    }

    fn stale_key(name: &str, key: u32, expected: u32) -> Self {
        Self::warning("Stale_Key", name, [name, &format!("{key:08X}"), &format!("{expected:08X}")])
    }
}

/// Looks for what makes a material invalid or unlike those of the game, which all give no findings
/// (`MaterialChecks.Check`).
pub fn check(material: &Material) -> Vec<Finding> {
    let mut findings = Vec::new();
    if is_blank(material.shader_path()) {
        findings.push(Finding::warning("Empty_Shader_Path", "ShaderPath", []));
    }
    if let Material::Matbin(matbin) = material {
        if is_blank(&matbin.source_path) {
            findings.push(Finding::warning("Empty_Source_Path", "SourcePath", []));
        }
        let expected = key_of(&matbin.source_path);
        if matbin.key != expected {
            findings.push(Finding::stale_key("SourcePath", matbin.key, expected));
        }
    }
    let texture_list = material.texture_list();
    let (empty, duplicate) = match texture_list {
        EntryList::Samplers => ("Sampler_Empty_Type", "Sampler_Duplicate"),
        _ => ("Texture_Empty_Type", "Texture_Duplicate"),
    };
    check_list(material.list(EntryList::Params), "Param_Empty_Name", "Param_Duplicate", &mut findings);
    check_list(material.list(texture_list), empty, duplicate, &mut findings);
    findings
}

fn check_list<'a>(
    entries: impl Iterator<Item = EntryRef<'a>>,
    empty: &'static str,
    duplicate: &'static str,
    findings: &mut Vec<Finding>,
) {
    let mut counts = IndexMap::<&str, usize>::new();
    for entry in entries {
        let name = entry.name();
        if entry.value() == Some(Value::None) {
            findings.push(Finding::new(Severity::Error, "Param_Type_None", name, [name]));
        }
        if is_blank(name) {
            findings.push(Finding::warning(empty, "", []));
        } else {
            *counts.entry(name).or_default() += 1;
        }
        if let Some((key, expected)) = entry.keys().filter(|(key, expected)| key != expected) {
            findings.push(Finding::stale_key(name, key, expected));
        }
    }
    let twice = counts.iter().filter(|(_, count)| **count > 1);
    findings.extend(twice.map(|(name, _)| Finding::warning(duplicate, name, [name])));
}

/// `string.IsNullOrWhiteSpace`
pub(crate) fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}
