use sb_contract::list::VanillaStatus;
use sb_contract::{
    Action, AppError, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Result, Target, Widget,
};
use sb_settings::Localization;

use super::grid::Grid;
use super::{only, typed, view_of};
use crate::tae_data::TimeActBanks;
use crate::tae_edit::actions::{EditTimeAct, TimeActField};

/// The header of a time act.
pub(super) struct TimeActProvider;

fn path(field: TimeActField) -> String {
    format!("{field:?}")
}

impl PropertyProvider for TimeActProvider {
    fn rows(&self, project: &Project, target: &Target, _: &[String]) -> Result<Vec<PropertyRow>> {
        let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(only(target)?)?;
        let Some(time_act) = &entry.time_act else { return Ok(Vec::new()) };
        let words = project.shared.get::<Localization>();
        let mut grid = Grid::new(project, &words, target);

        let diff = source.entry_diff(entry, true);
        let mut details = Vec::new();
        if let Some(diff) = diff.as_ref().filter(|diff| diff.status == VanillaStatus::Modified) {
            if diff.header_changed {
                details.push(grid.text("TAE_Vanilla_Detail_Header"));
            }
            let counts = [
                (diff.modified_animations, "TAE_Vanilla_Detail_Animations_Modified"),
                (diff.added_animations, "TAE_Vanilla_Detail_Animations_Added"),
                (diff.removed_animations.len(), "TAE_Vanilla_Detail_Animations_Removed"),
            ];
            let counts = counts.iter().filter(|(count, _)| *count > 0);
            details.extend(counts.map(|(count, key)| grid.format(key, &[count])));
        }
        grid.vanilla(source, diff.map(|diff| diff.status), &details);

        let data = &time_act.data;
        let format = format!("{:?}", data.format);
        let format = match data.big_endian {
            true => grid.format("TAE_PropertiesWindow_TimeAct_Format_Big_Endian", &[&format]),
            false => format,
        };
        grid.read_only("Format", "TAE_PropertiesWindow_TimeAct_Format", format);
        let count = time_act.animations.len().to_string();
        grid.read_only("AnimationCount", "TAE_PropertiesWindow_TimeAct_Animation_Count", count);

        for field in TimeActField::ALL.into_iter().filter(|field| field.is_stored(data.format)) {
            let widget = match field {
                TimeActField::Flags => Widget::Bytes,
                _ => Widget::Text { multiline: false },
            };
            grid.add(grid.row(&path(field), field.label_key(), widget, field.get(data).text()));
        }
        Ok(grid.rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (name, text) = typed(edit)?;
        let field = TimeActField::ALL.into_iter().find(|field| path(*field) == name);
        let field = field.ok_or_else(|| AppError::not_found(format!("There is no \"{name}\"")))?;
        let action = EditTimeAct::new(project, view_of(project, target)?, only(target)?, field, text)?;
        Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(project.parts.get::<TimeActBanks>()?.doc_of(only(target)?).into_iter().collect())
    }
}
