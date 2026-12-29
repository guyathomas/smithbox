//! The project folder contains one category per JSON file. Old C# exports next to
//! the folder are inputs only. Never use a name taken from an edit as a path.

use std::collections::HashSet;

use base64::prelude::{Engine, BASE64_URL_SAFE_NO_PAD};
use indexmap::IndexMap;
use sb_contract::{AppError, Result};
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::json::{self, Encoder};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::{Action, Context, Position};
use crate::assets::{read_json, LanguageName, ParamCategory};

const FOLDER: &str = "Param Categories";
const EXPORT: &str = "Param Categories.json";

struct File {
    path: VfsPath,
    category: ParamCategory,
    original: String,
}

pub(super) struct Catalog {
    project: IndexMap<String, File>,
    pub revision: String,
    pub legacy: Vec<ParamCategory>,
    pub legacy_problem: Option<String>,
    source: Option<Vec<u8>>,
}

fn include(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

#[derive(Deserialize)]
struct Export {
    #[serde(rename = "Categories")]
    categories: Vec<ParamCategory>,
}

fn exported(ctx: &Context, bytes: &[u8]) -> Result<Vec<ParamCategory>> {
    let Export { categories } = read_json(bytes)?;
    let mut seen = HashSet::new();
    if categories.is_empty() || categories.iter().any(|c| c.key.trim().is_empty() || !seen.insert(&c.key)) {
        return Err(ctx.invalid("PARAM_Category_Invalid_Export"));
    }
    Ok(categories)
}

impl Catalog {
    pub fn read(ctx: &Context) -> Result<Self> {
        let folder = ctx.root.join(FOLDER)?;
        let legacy = ctx.root.join(EXPORT)?;
        ctx.files.check_unlinked(&folder)?;
        ctx.files.check_unlinked(&legacy)?;
        let fs = ctx.files.project();
        let mut hash = Sha256::new();
        include(&mut hash, ctx.root.as_str().as_bytes());
        include(&mut hash, ctx.language.as_bytes());
        hash.update([ctx.additions as u8, ctx.overrides as u8]);
        include(&mut hash, &serde_json::to_vec(&ctx.bundled)?);
        let mut paths = Vec::new();
        for file in fs.list(&folder)?.into_iter().filter(|entry| !entry.is_folder) {
            let path = folder.join(&file.name)?;
            if path.has_extension(".json") {
                paths.push(path);
            }
        }
        // Keep the same order as assets::source on every platform.
        paths.sort_by_cached_key(|path| path.file_name().to_uppercase().encode_utf16().collect::<Vec<_>>());
        let mut project = IndexMap::new();
        for path in paths {
            ctx.files.check_unlinked(&path)?;
            let bytes = fs.read(&path)?;
            include(&mut hash, path.as_str().as_bytes());
            include(&mut hash, &bytes);
            let category: ParamCategory = read_json(&bytes).map_err(|error| {
                AppError::invalid((ctx.text)("PARAM_Category_Invalid_File", &[path.as_str()]))
                    .with_details(error.message)
            })?;
            if category.key.trim().is_empty() || project.contains_key(&category.key) {
                return Err(AppError::invalid((ctx.text)("PARAM_Category_Invalid_File", &[path.as_str()])));
            }
            let original = json::decode(&bytes).into_owned();
            project.insert(category.key.clone(), File { path, category, original });
        }
        let source = fs.try_read(&legacy)?.map(|bytes| bytes.to_vec());
        let (legacy, legacy_problem) = match source.as_deref() {
            None => (Vec::new(), None),
            Some(bytes) => {
                include(&mut hash, legacy.as_str().as_bytes());
                include(&mut hash, bytes);
                match exported(ctx, bytes) {
                    Ok(entries) => (entries, None),
                    Err(error) => (Vec::new(), Some(error.message)),
                }
            }
        };
        Ok(Self { project, revision: BASE64_URL_SAFE_NO_PAD.encode(hash.finalize()), legacy, legacy_problem, source })
    }

    pub fn entries(&self) -> impl Iterator<Item = &ParamCategory> {
        self.project.values().map(|file| &file.category)
    }

    pub fn has(&self, key: &str) -> bool {
        self.project.contains_key(key)
    }

    pub fn count(&self) -> u32 {
        self.project.len() as u32
    }

    /// Review the targets before the last inventory check. The VFS checks them again when publishing.
    fn remove(&self, ctx: &Context, paths: &[VfsPath]) -> Result<()> {
        let review = ctx.files.review_write(paths)?;
        if Self::read(ctx)?.revision != self.revision {
            return Err(ctx.changed());
        }
        ctx.files.remove_all_reviewed(review, paths)?;
        Ok(())
    }

    fn write(&self, ctx: &Context, entries: &[ParamCategory], import: bool) -> Result<()> {
        let mut paths = Vec::new();
        let mut contents = Vec::new();
        for entry in entries {
            let (path, text) = if let Some(file) = self.project.get(&entry.key) {
                let text = json::update(&file.original, &file.category, entry, Encoder::Default)?;
                (file.path.clone(), text)
            } else {
                let id = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(entry.key.as_bytes()));
                let path = ctx.root.join(FOLDER)?.join(&format!("Category-{id}.json"))?;
                ctx.files.check_unlinked(&path)?;
                if ctx.files.project().exists(&path) {
                    return Err(ctx.changed());
                }
                (path, json::to_string(entry, Encoder::Default)?)
            };
            if read_json::<ParamCategory>(text.as_bytes())? != *entry {
                return Err(ctx.invalid("PARAM_ListCat_Failed_Write"));
            }
            paths.push(path);
            contents.push(text);
        }
        let mut review = ctx.files.review_write(&paths)?;
        if Self::read(ctx)?.revision != self.revision {
            return Err(ctx.changed());
        }
        if import {
            let source = self.source.as_deref().ok_or_else(|| ctx.changed())?;
            ctx.files.protect_copy(&mut review, &ctx.root.join(EXPORT)?, source)?;
        }
        let data: Vec<_> = paths.iter().zip(contents.iter().map(|s| s.as_bytes())).collect();
        ctx.files.write_reviewed(review, &data, &WriteOptions { prev: false, backup: true })
    }

    pub fn apply(&self, ctx: &Context, action: Action) -> Result<()> {
        if matches!(action, Action::Restore) {
            let paths: Vec<_> = self.project.values().map(|file| file.path.clone()).collect();
            return if paths.is_empty() { Ok(()) } else { self.remove(ctx, &paths) };
        }
        if !ctx.additions {
            return Err(ctx.invalid("PARAM_Category_Additions_Disabled"));
        }
        let available = ctx.categories(self);
        let category = match action {
            Action::Save { key, name, params, position } => {
                let name = name.trim();
                if name.is_empty() || name.chars().count() > 255 || name.chars().any(char::is_control) {
                    return Err(ctx.invalid("PARAM_Category_Name_Required"));
                }
                let mut entry = match key {
                    Some(key) => available.get(&key).ok_or_else(|| ctx.changed())?.clone(),
                    None if available.contains_key(name) => return Err(ctx.invalid("PARAM_Category_Duplicate")),
                    None => ParamCategory { key: name.to_owned(), ..Default::default() },
                };
                if let Some(label) = entry.display_names.iter_mut().find(|v| v.language == ctx.language) {
                    label.name = name.to_owned();
                } else {
                    entry.display_names.push(LanguageName {
                        language: ctx.language.clone(),
                        name: name.to_owned(),
                        ..Default::default()
                    });
                }
                entry.force_top = position == Position::Top;
                entry.force_bottom = position == Position::Bottom;
                let mut seen = HashSet::new();
                entry.params = params
                    .into_iter()
                    .map(|p| p.trim().to_owned())
                    .filter(|p| !p.is_empty() && seen.insert(p.clone()))
                    .collect();
                entry
            }
            Action::Delete { key } => {
                let entry = available.get(&key).ok_or_else(|| ctx.changed())?;
                if !ctx.bundled.iter().any(|base| base.key == key) || ctx.overrides {
                    let file = self.project.get(&key).ok_or_else(|| ctx.changed())?;
                    return self.remove(ctx, std::slice::from_ref(&file.path));
                }
                // An empty override masks the base file, without modifying the installed assets.
                ParamCategory { hidden: true, params: Vec::new(), ..entry.clone() }
            }
            Action::Import if !self.legacy.is_empty() => return self.write(ctx, &self.legacy, true),
            Action::Import => return Err(ctx.invalid("PARAM_Category_Invalid_Export")),
            Action::Restore => unreachable!(),
        };
        self.write(ctx, &[category], false)
    }
}
