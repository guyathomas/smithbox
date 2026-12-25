use sb_contract::list::VanillaStatus;
use sb_contract::props::{Choice, Options};
use sb_contract::{
    Action, AppError, Decoration, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Result, Target, Widget,
};
use sb_settings::Localization;

use super::grid::Grid;
use super::{only, typed, view_of};
use crate::tae_data::{Animation, TimeActBanks, TimeActSource};
use crate::tae_edit::actions::{AnimationField, AnimationValue, EditAnimations};

/// An animation: its ID, its file name, and the mini header, which says whose motion it plays.
pub(super) struct AnimationProvider;

impl PropertyProvider for AnimationProvider {
    fn rows(&self, project: &Project, target: &Target, _: &[String]) -> Result<Vec<PropertyRow>> {
        let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(only(target)?)?;
        let words = project.shared.get::<Localization>();
        let mut grid = Grid::new(project, &words, target);

        let vanilla = source.vanilla_animation(entry, animation);
        let diff = source.animation_diff(entry, animation);
        let mut details = Vec::new();
        if let Some(diff) = diff.as_ref().filter(|diff| diff.status == VanillaStatus::Modified) {
            if diff.mini_header_changed {
                details.push(grid.text("TAE_Vanilla_Detail_Mini_Header"));
            }
            if let Some(vanilla) = vanilla.filter(|_| diff.file_name_changed) {
                details.push(grid.format("TAE_Vanilla_Detail_File_Name", &[&vanilla.anim_file_name]));
            }
            if diff.groups_changed {
                details.push(grid.text("TAE_Vanilla_Detail_Groups"));
            }
            if diff.events_changed {
                let matched = diff.events(animation, vanilla);
                let counts = [
                    (matched.modified_count(), "TAE_Vanilla_Detail_Events_Modified"),
                    (matched.added_count(), "TAE_Vanilla_Detail_Events_Added"),
                    (matched.removed.len(), "TAE_Vanilla_Detail_Events_Removed"),
                ];
                let counts = counts.iter().filter(|(count, _)| *count > 0);
                details.extend(counts.map(|(count, key)| grid.format(key, &[count])));
            }
        }
        grid.vanilla(source, diff.map(|diff| diff.status), &details);

        let count = animation.events.len().to_string();
        grid.read_only("EventCount", "TAE_PropertiesWindow_Animation_Event_Count", count);
        let Some(time_act) = &entry.time_act else { return Ok(grid.rows) };
        for field in AnimationField::ALL.into_iter().filter(|field| field.is_stored(time_act.data.format)) {
            let Some(value) = field.get(&animation.data) else { continue };
            let widget = match value {
                AnimationValue::Bool(_) => Widget::Bool,
                AnimationValue::MiniHeader(_) => Widget::Enum { options: Options::Inline(header_types(&grid)) },
                _ => Widget::Text { multiline: false },
            };
            grid.add(grid.row(field.name(), field.label_key(), widget, value.text()));
            if field == AnimationField::ImportFrom {
                import_link(&mut grid, source, animation);
            }
        }
        Ok(grid.rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (name, text) = typed(edit)?;
        let field = AnimationField::ALL.into_iter().find(|field| field.name() == name);
        let field = field.ok_or_else(|| AppError::not_found(format!("There is no \"{name}\"")))?;
        let action = EditAnimations::new(project, view_of(project, target)?, only(target)?, field, text)?;
        Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(project.parts.get::<TimeActBanks>()?.doc_of(only(target)?).into_iter().collect())
    }
}

fn header_types(grid: &Grid) -> Vec<Choice> {
    let types = [
        ("Standard", "TAE_PropertiesWindow_Animation_Mini_Header_Standard"),
        ("ImportOtherAnim", "TAE_PropertiesWindow_Animation_Mini_Header_Import"),
    ];
    types.map(|(value, label)| Choice { value: value.to_owned(), label: grid.text(label) }).to_vec()
}

/// The animation that this one imports, to go there.
fn import_link(grid: &mut Grid, source: &TimeActSource, animation: &Animation) {
    let Some(import) = animation.import() else { return };
    let name = source.rules.animation_name(import.id);
    let target = source.find_animation(import.id);
    let text = match target {
        Some(_) => name.clone(),
        None => grid.format("TAE_PropertiesWindow_Animation_Import_Source_Missing", &[&name]),
    };
    let widget = Widget::Text { multiline: false };
    let label = grid.text("TAE_PropertiesWindow_Animation_Import_Source_Link");
    let mut row = PropertyRow { label, read_only: true, ..PropertyRow::new("ImportSource", widget, text) };
    row.decorations.extend(target.map(|(entry, _)| Decoration::Reference {
        text: grid.format("TAE_GraphWindow_Go_To_Source", &[&name]),
        tip: Some(grid.format("TAE_PropertiesWindow_Link_TT", &[&entry.file.name])),
        command: Some(format!("tae/select/{}/{}", source.name, import.id)),
        new_view: None,
    }));
    grid.add(row);
}
