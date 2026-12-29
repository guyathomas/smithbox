//! Selection in a behavior file, before any graphics resources are involved.
use crate::{
    bank::{HavokBank, BEHAVIOR},
    behavior_core::{category_size, parse_animation_name},
    behavior_ui::Shown,
    doc_model::{find_all, Place},
    editor_ui::HavokViews,
};
use sb_contract::{AppError, DocId, Project, ProjectType, Result};
use sb_edit::Edit;
use sb_project::{
    project_model::{AliasType, ProjectModel},
    vfs::VfsPath,
};
use sb_resources::animation_data::AnimationPackage;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use ts_rs::TS;

#[derive(Serialize, TS)]
#[ts(rename = "ViewerCharacter")]
pub(super) struct Character {
    name: String,
    alias: String,
}

fn all(model: &ProjectModel) -> impl Iterator<Item = (&str, &VfsPath)> {
    model
        .locator
        .files()
        .iter()
        .filter(|e| e.extension.eq_ignore_ascii_case("chrbnd") && e.name.len() == 5 && e.name.starts_with(['c', 'C']))
        .map(|e| (e.name.as_str(), &e.path))
}

pub(super) fn list(project: &Project, (): ()) -> Result<Vec<Character>> {
    let model = project.parts.get::<ProjectModel>()?;
    let names: BTreeMap<_, _> = all(model).map(|(name, path)| (name.to_ascii_lowercase(), path)).collect();
    Ok(names
        .into_keys()
        .map(|name| Character {
            alias: model.aliases.name(AliasType::Characters, &name).unwrap_or_default().to_owned(),
            name,
        })
        .collect())
}

pub(super) fn model_path(project: &Project, name: &str) -> Result<VfsPath> {
    let model = project.parts.get::<ProjectModel>()?;
    all(model)
        .find(|(entry, _)| entry.eq_ignore_ascii_case(name))
        .map(|(_, path)| path.clone())
        .ok_or_else(|| AppError::not_found(format!("No character model for {name}")))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ViewerClip")]
pub(super) struct Clip {
    pub animation: String,
    clip: String,
}

/// Document edits refresh the list, but only a new selected object starts playing.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) struct Selection {
    view: u32,
    pub binder: Option<String>,
    doc: Option<DocId>,
    revision: Option<u32>,
    place: Option<Place>,
}
impl Selection {
    pub fn of(project: &Project) -> Result<Self> {
        let history = project.parts.get::<HavokViews>()?.active(BEHAVIOR)?;
        let view = history.view;
        let shown = project.parts.get::<HavokViews>()?.get(history)?;
        let model = project.parts.get::<ProjectModel>()?;
        let bank = project.parts.get::<HavokBank>()?;
        let binder = shown.binder_path().and_then(|path| {
            model
                .locator
                .find(path)
                .map(|entry| entry.name.to_ascii_lowercase())
                .or_else(|| bank.binder(path).map(|entry| entry.name.to_ascii_lowercase()))
        });
        let item = Shown::of(project, view)?;
        let doc = item.as_ref().map(|item| item.doc.id);
        Ok(Self {
            view,
            binder,
            doc,
            revision: doc.and_then(|doc| project.documents().version(doc)),
            place: item.as_ref().and_then(Shown::for_viewer),
        })
    }
    pub fn changed(&self, last: &Self) -> bool {
        self.place.is_some() && (self.view != last.view || self.place != last.place || self.doc != last.doc)
    }

    pub fn clips(&self, project: &Project) -> Result<Vec<Clip>> {
        let Some(start) = &self.place else { return Ok(Vec::new()) };
        let shown = Shown::need(project, self.view)?;
        let behavior = shown.behavior();
        let targets = if behavior.class_name(start) == "hkbClipGenerator" {
            vec![start.clone()]
        } else {
            find_all(shown.doc.document(), start.clone(), "hkbClipGenerator")
        };
        let mut seen = HashSet::new();
        let mut result = vec![];
        for place in targets {
            let animation = behavior.text(&place, "animationName");
            if !animation.trim().is_empty() && seen.insert(animation.to_lowercase()) {
                result.push(Clip { animation: animation.to_owned(), clip: behavior.text(&place, "name").to_owned() })
            }
        }
        Ok(result)
    }
}

fn entry(animation: &str) -> &str {
    let file = animation.rsplit(['/', '\\']).next().unwrap_or(animation);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// Prefer the exact name, then the ID in the game's category scheme.
pub(super) fn choose(package: &AnimationPackage, game: ProjectType, animation: &str) -> Option<usize> {
    let name = entry(animation);
    package.animations().iter().position(|item| item.name.eq_ignore_ascii_case(name)).or_else(|| {
        let id = parse_animation_name(name, category_size(game))?;
        package.find_animation(i32::try_from(id).ok()?)
    })
}

#[test]
fn references_may_use_either_path_separator_or_no_extension() {
    assert_eq!(entry(r"N:\chr\c1234\A002_000782.HKX"), "A002_000782");
    assert_eq!(entry("chr/c0000/a00_0010"), "a00_0010");
    assert_eq!(entry("a000_000002"), "a000_000002");
}
