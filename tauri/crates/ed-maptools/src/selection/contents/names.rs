use std::collections::HashMap;

use ed_map::actions::rename;
use ed_map::session::EntityKind;
use sb_contract::{AppError, Changes, DocId, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::Assets;
use serde::Deserialize;
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct DeveloperNames {
    view: u32,
    map: DocId,
    japanese: bool,
}

/// The delivered file is a comma-delimited table with one header. Columns 0..4, first matching
/// index per section. Like EntityRenameAction, "Point" names regions and index means file order.
fn read<'a>(csv: &'a str, map: &str, japanese: bool) -> HashMap<(EntityKind, usize), &'a str> {
    let mut names = HashMap::new();
    for line in csv.lines().skip(1) {
        let mut row = line.split(',');
        if row.next() != Some(map) {
            continue;
        }
        let kind = match row.next() {
            Some("Part") => EntityKind::Part,
            Some("Point") => EntityKind::Region,
            Some("Event") => EntityKind::Event,
            _ => continue,
        };
        let Some(index) = row.next().and_then(|s| s.parse::<usize>().ok()) else { continue };
        if let Some(name) = row.nth(usize::from(!japanese)) {
            names.entry((kind, index)).or_insert(name);
        }
    }
    names
}

pub(super) fn apply(cx: TaskContext, args: DeveloperNames) -> Result<Option<Changes>> {
    let (name, version) = cx.read(|project| {
        if project.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::AC6 {
            return Err(AppError::invalid("Developer names are available in Armored Core VI"));
        }
        let map = super::of_view(project, args.view, args.map)?;
        Ok((map.name().to_owned(), map.changes()))
    })?;
    let csv = std::fs::read_to_string(Assets::path("MSB/AC6/namelist.csv"))?;
    let names = read(&csv, &name, args.japanese);
    cx.edit(|project| {
        project.take_back()?;
        let map = super::of_view(project, args.view, args.map)?;
        if version != map.changes() || map.name() != name {
            return Err(AppError::invalid("The map changed while reading the names"));
        }
        let mut changed = Vec::new();
        for kind in [EntityKind::Part, EntityKind::Region, EntityKind::Event] {
            for (index, (id, _)) in map.of_kind(kind).enumerate() {
                if let Some(label) = names.get(&(kind, index)) {
                    changed.push((id, format!("{} -- {label}", map.name_of(id))))
                }
            }
        }
        rename(project, changed, true)?.map(|step| step.run(project)).transpose()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn name_indices_belong_to_one_section_of_one_map() {
        let csv = "File,Param,Index,Name,Machine Translated\r\nm1,Part,0,兵士,Soldier\r\nm2,Part,0,敵,Enemy\nm1,Point,0,床,Floor\nm1,Part,0,部品,Part\nm1,Event,1,会話,Talk";
        let names = read(csv, "m1", false);
        assert_eq!(names.len(), 3);
        assert_eq!(names[&(EntityKind::Part, 0)], "Soldier");
        assert_eq!(names[&(EntityKind::Region, 0)], "Floor");
        assert_eq!(read(csv, "m1", true)[&(EntityKind::Event, 1)], "会話");
    }
}
