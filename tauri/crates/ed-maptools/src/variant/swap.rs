use ed_map::entities::{find_field, Role};
use ed_map::session::{EntityKind, MapSession, MapViews, NewValue};
use sb_contract::{AppError, DocId, Project, Result};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) struct Parts {
    doc: DocId,
    version: u32,
    map: String,
    objects: Vec<u32>,
}
pub(super) fn selection(project: &Project, view: Option<u32>, source: &str) -> Result<Vec<Parts>> {
    let Some(view) = view else { return Ok(Vec::new()) };
    let selected = project.parts.get::<MapViews>()?.get(view)?;
    let mut result = Vec::new();
    for map in project.parts.get::<MapSession>()?.maps().iter().filter(|m| m.view() == view) {
        let mut objects = Vec::new();
        for (id, part) in map.of_kind(EntityKind::Part) {
            if selected.is_selected(id)
                && matches!(part.role(), Some(Role::Asset | Role::DummyAsset))
                && map.value(id, "ModelName")?.as_str().is_some_and(|m| m.eq_ignore_ascii_case(source))
            {
                objects.push(id);
            }
        }
        if !objects.is_empty() {
            result.push(Parts {
                doc: map.id(),
                version: project.documents().version(map.id()).unwrap_or_default(),
                map: map.name().to_owned(),
                objects,
            });
        }
    }
    Ok(result)
}
pub(super) fn apply(project: &mut Project, parts: &[Parts], target: &str) -> Result<()> {
    if parts.is_empty() {
        return Ok(());
    }
    let mut values = Vec::new();
    for group in parts {
        let map = project.parts.get::<MapSession>()?.map(group.doc)?;
        for &object in &group.objects {
            let path = map
                .fields(object)
                .and_then(|fields| find_field(fields, "ModelName"))
                .ok_or_else(|| AppError::conflict("Model name no longer exists"))?;
            values.push(NewValue { object, path, value: sb_fields::Value::String(target.into()) });
        }
    }
    if let Some(step) = ed_map::actions::set_fields(project, values)? {
        step.run(project)?;
    }
    Ok(())
}

use super::{lineage::Lineage, names::Layout};
use sb_project::{project_model::ProjectModel, vfs::VfsPath};

#[derive(Deserialize, Serialize, PartialEq, Eq, TS)]
pub(super) struct Selected {
    view: u32,
    model: Option<String>,
    count: usize,
    choices: Vec<String>,
    original: Option<String>,
    parts: Vec<Parts>,
}

pub(super) fn supported(project: &Project, _: ()) -> Result<bool> {
    Ok(Layout::of(project.parts.get::<ProjectModel>()?.descriptor.project_type).is_some())
}

pub(super) fn selected(project: &Project, view: u32) -> Result<Selected> {
    let model = project.parts.get::<ProjectModel>()?;
    let layout = Layout::of(model.descriptor.project_type).ok_or_else(|| AppError::invalid("Unsupported game"))?;
    let current = project.parts.get::<MapViews>()?.get(view)?;
    let mut names = std::collections::BTreeSet::new();
    let mut count = 0;
    for &id in current.objects() {
        let Ok(map) = project.parts.get::<MapSession>()?.map_of(id) else { continue };
        if !matches!(map.entity(id)?.role(), Some(Role::Asset | Role::DummyAsset)) {
            continue;
        }
        if let Some(name) = map.value(id, "ModelName")?.as_str().and_then(|s| layout.normalize(s).ok()) {
            names.insert(name);
            count += 1;
        }
    }
    let mut data = Selected { view, model: None, count, choices: Vec::new(), original: None, parts: Vec::new() };
    if names.len() == 1 {
        let name = names.pop_first().unwrap();
        let lineage = Lineage::load(model)?;
        let original = lineage.find(&name).map_or(&*name, |r| r.source.as_str());
        let choices = std::iter::once(original.to_owned()).chain(lineage.children(original));
        for choice in choices {
            if let Ok(choice) = layout.target(&name, &choice) {
                if model.files.fs().exists(&VfsPath::new(&layout.model(&choice))?) {
                    data.choices.push(layout.display(&choice));
                }
            }
        }
        data.parts = selection(project, Some(view), &name)?;
        data.model = Some(layout.display(&name));
        data.original = Some(layout.display(original));
    }
    Ok(data)
}

#[derive(Deserialize, TS)]
pub(super) struct Switch {
    selected: Selected,
    model: String,
}
pub(super) fn switch(p: &mut Project, args: Switch) -> Result<()> {
    p.take_back()?;
    let now = selected(p, args.selected.view)?;
    if now != args.selected || !now.choices.contains(&args.model) {
        return Err(AppError::conflict("The selected model or its variants changed"));
    }
    apply(p, &now.parts, &args.model)
}
