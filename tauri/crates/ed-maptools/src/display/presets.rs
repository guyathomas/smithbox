//! Cross-editor project views. The file stays separate from map history.
use sb_contract::{AppError, InFile, Project, Result};
use sb_project::project_model::ProjectModel;
use sb_settings::settings::stage_file;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Preset {
    pub name: String,
    pub groups: Vec<u32>,
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "PascalCase")]
pub(super) struct List {
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub last_used: String,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).in_file(path),
    }
}
fn parse(bytes: Option<&[u8]>) -> Result<List> {
    let Some(bytes) = bytes else { return Ok(List::default()) };
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let mut data: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| AppError::invalid(format!("Cannot read Display Groups.json: {e}")))?;
    if data.is_null() {
        return Ok(List::default());
    }
    if let Some(data) = data.as_object_mut() {
        data.retain(|_, v| !v.is_null());
        if let Some(rows) = data.get_mut("Presets").and_then(|v| v.as_array_mut()) {
            rows.retain(|p| !p.is_null() && !p.get("Groups").is_some_and(|g| g.is_null()));
        }
    }
    serde_json::from_value(data).map_err(|e| AppError::invalid(format!("Invalid display group preset: {e}")))
}
fn file(p: &Project) -> Result<PathBuf> {
    Ok(p.parts.get::<ProjectModel>()?.files.root().join(".smithbox/MSB/Display Groups.json"))
}
pub(super) fn list(p: &Project, (): ()) -> Result<List> {
    parse(read(&file(p)?)?.as_deref())
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
pub(super) enum Operation {
    Store { name: String },
    Remove { name: String },
    Use { name: String },
    Last,
}

impl List {
    fn index(&self, name: &str) -> Option<usize> {
        let lower = name.to_lowercase();
        self.presets.iter().position(|p| p.name.to_lowercase() == lower)
    }
    fn apply(&mut self, op: Operation, groups: &[u32]) -> Result<Option<Vec<u32>>> {
        match op {
            Operation::Store { name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(AppError::invalid("Enter a preset name"));
                }
                let index = self.index(name).unwrap_or_else(|| {
                    self.presets.push(Preset { name: name.into(), groups: Vec::new() });
                    self.presets.len() - 1
                });
                self.presets[index].groups = groups.to_vec();
                self.last_used.clone_from(&self.presets[index].name);
                Ok(None)
            }
            Operation::Remove { name } => {
                let index = self.index(&name).ok_or_else(missing)?;
                self.presets.remove(index);
                if self.last_used.to_lowercase() == name.to_lowercase() {
                    self.last_used.clear();
                }
                Ok(None)
            }
            other => {
                let name = if let Operation::Use { name } = other { name } else { self.last_used.clone() };
                let i = self.index(&name).ok_or_else(missing)?;
                let row = &self.presets[i];
                let mut selected = vec![0; groups.len()];
                for (t, v) in selected.iter_mut().zip(&row.groups) {
                    *t = *v;
                }
                self.last_used.clone_from(&row.name);
                Ok(Some(selected))
            }
        }
    }
}
fn missing() -> AppError {
    AppError::not_found("Display group preset not found")
}

pub(super) fn update(p: &Project, old: Option<&List>, op: Operation, groups: &[u32]) -> Result<Option<Vec<u32>>> {
    let path = file(p)?;
    let before = read(&path)?;
    let mut list = parse(before.as_deref())?;
    if old.is_some_and(|v| v != &list) {
        return Err(AppError::conflict("The display group presets changed"));
    }
    let original = list.clone();
    let result = list.apply(op, groups)?;
    if list != original {
        let bytes = serde_json::to_vec_pretty(&list).map_err(|e| AppError::invalid(e.to_string()))?;
        let staged = stage_file(&path, &bytes)?;
        if read(&path)? != before {
            return Err(AppError::conflict("The display group presets changed"));
        }
        staged.commit(before.is_some())?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dotnet_presets_keep_unsigned_bits_case_and_order() {
        let mut data = parse(Some(include_bytes!("../../tests/fixtures/display/presets.json"))).unwrap();
        assert_eq!(data.apply(Operation::Last, &[0; 4]).unwrap().unwrap(), [u32::MAX, 2, 3, 4]);
        data.apply(Operation::Store { name: "door".into() }, &[8, 1, 4, 2]).unwrap();
        assert_eq!(data.last_used, "Door");
        assert_eq!(data.presets.len(), 2);
        assert_eq!(data.apply(Operation::Last, &[0; 4]).unwrap().unwrap(), [8, 1, 4, 2]);
        assert_eq!(parse(Some(&serde_json::to_vec(&data).unwrap())).unwrap(), data);
        data.apply(Operation::Remove { name: "DOOR".into() }, &[]).unwrap();
        assert!(data.last_used.is_empty());
        assert!(parse(Some(b"{")).is_err());
    }
}
