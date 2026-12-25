//! The texts that values and rows stand for (`TextReferenceHelper`, `ParamFmgUtils.cs`, `ParamRowDecorators.cs`).

use ed_text::text_core::{
    find_text, is_unused, language_name, primary_language_of, FmgDoc, FmgGroup, FoundText, SetTexts, TextBanks,
};
use sb_contract::{AppError, Decoration, DocId, Project, ProjectType, Result};
use sb_edit::Edit;
use sb_params::Value;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::json;
use ts_rs::TS;

use super::decorate::Field;
use super::names::rename;
use super::resolve::{as_id, holds};
use crate::assets::{FieldMeta, ParamAssets};
use crate::bank::ParamBanks;
use crate::edit_core::HISTORY;
use crate::search_engine::RowRef;

/// The link that goes to a text.
fn command(found: &FoundText) -> String {
    let language = language_name(found.container.language);
    format!("text/select/{language}/{}/{}/{}", found.container.file.name, found.fmg.name, found.id())
}

/// The texts that a value stands for, one for each kind that counts in this row.
pub fn of_field<'a>(project: &'a Project, field: &FieldMeta, row: &RowRef, value: &Value) -> Vec<FoundText<'a>> {
    let Some(id) = as_id(value) else { return Vec::new() };
    let refs = field.fmg_refs.iter().filter(|link| holds(row, link.condition.as_ref()));
    refs.filter_map(|link| find_text(project, &link.fmg, id, link.offset)).collect()
}

/// Dark Souls II has a file of such texts for each map.
fn of_maps<'a>(project: &'a Project, field: &FieldMeta, value: &Value) -> Vec<FoundText<'a>> {
    let Some(id) = as_id(value) else { return Vec::new() };
    field.map_fmg_refs.iter().filter_map(|fmg| find_text(project, fmg, id, 0)).collect()
}

/// `TextReferenceHelper`
pub fn decorations(of: &Field) -> Vec<Decoration> {
    let mut list = Vec::new();
    let label = |text: String, active| Decoration::Label { text, active };
    if !of.field.fmg_refs.is_empty() {
        // `[Title_Weapons` and below it `!Title_Armor]`: those that don't count now come last
        let is_active = |link: &&crate::assets::FmgRef| holds(&of.row, link.condition.as_ref());
        let (active, others): (Vec<_>, Vec<_>) = of.field.fmg_refs.iter().partition(is_active);
        let names = active.iter().map(|link| (link.fmg.clone(), true));
        let mut names: Vec<_> = names.chain(others.iter().map(|link| (format!("!{}", link.fmg), false))).collect();
        names[0].0.insert(0, '[');
        if let Some((last, _)) = names.last_mut() {
            last.push(']');
        }
        list.extend(names.into_iter().map(|(text, active)| label(text, active)));
        list.extend(places(of, &of_field(of.project, of.field, &of.row, &of.value)));
    }
    if !of.field.map_fmg_refs.is_empty() {
        list.push(label(format!("[{}]", of.text("PARAM_FieldDecorator_Label_Map_FMGs")), true));
        list.extend(places(of, &of_maps(of.project, of.field, &of.value)));
    }
    if !of.settings.ParamEditor_Field_List_Display_References {
        list.retain(|one| matches!(one, Decoration::Menu { .. } | Decoration::Action { .. }));
    }
    list
}

fn places(of: &Field, found: &[FoundText]) -> Vec<Decoration> {
    let mut list = Vec::new();
    for found in found {
        let text = found.text().map(str::trim_start).filter(|text| !text.is_empty());
        let text = text.map_or_else(|| of.text("PARAM_FieldDecorator_FmgRef_Null"), str::to_owned);
        list.push(Decoration::reference(text, command(found)));
    }
    let own_name = of.row.name.filter(|name| !name.trim().is_empty());
    for found in found {
        list.push(Decoration::Menu {
            label: of.text("PARAM_FieldDecorator_FmgRef_Go_to_Entry_Action"),
            tip: Some(of.text("PARAM_FieldDecorator_FmgRef_Go_to_Entry_Action_TT")),
            command: Some(command(found)),
        });
        let args = json!({ "row": of.row.uid(), "entry": found.entry() });
        let action = |key: &str, command: &str| Decoration::Action {
            label: of.text(key),
            tip: Some(of.text(&format!("{key}_TT"))),
            command: format!("param/references/{command}"),
            args: args.clone(),
        };
        if found.text().is_some_and(|text| !text.trim().is_empty()) {
            list.push(action("PARAM_FieldDecorator_FmgRef_Replace_Row_Name_Fmg_Entry_Text", "name-from-text"));
        }
        if own_name.is_some() {
            list.push(action("PARAM_FieldDecorator_FmgRef_Replace_Fmg_Entry_Text_Row_Name", "text-from-name"));
        }
    }
    list
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct TextOfRow {
    pub row: u32,
    /// The entry of the text.
    pub entry: u32,
}

/// The row gets the text as its name.
pub fn name_from_text(project: &mut Project, args: TextOfRow) -> Result<()> {
    project.take_back()?;
    let found = project.parts.get::<TextBanks>()?.find(args.entry);
    let text = found.and_then(|(fmg, index)| fmg.entries()[index].text.clone());
    let text = text.ok_or_else(|| gone(project))?;
    rename(project, vec![(args.row, text)])
}

/// The text becomes the name of the row. As in C#, the step is in the history of the Param Editor.
pub fn text_from_name(project: &mut Project, args: TextOfRow) -> Result<()> {
    project.take_back()?;
    let row = project.parts.get::<ParamBanks>()?.find(args.row).and_then(|(doc, index)| RowRef::new(doc, index));
    let name = row.ok_or_else(|| gone(project))?.name.unwrap_or_default().to_owned();
    if let Some(action) = SetTexts::new(project, vec![(args.entry, Some(name))])? {
        project.execute(HISTORY, Box::new(action))?;
    }
    Ok(())
}

fn gone(project: &Project) -> AppError {
    AppError::not_found(project.shared.get::<Localization>().get("PROPS_Gone"))
}

/// The texts that belong to the rows of a param by their ID, such as the names of weapons.
pub struct RowTexts<'a> {
    fmgs: Vec<Source<'a>>,
}

struct Source<'a> {
    found: FoundText<'a>,
    /// Its texts win over those of the FMGs before it.
    wins: bool,
}

impl<'a> RowTexts<'a> {
    /// Those that the list shows after the names (`GetRowDecoratorFmgEntries`). None when the setting is off.
    pub fn shown(project: &'a Project, param: &str) -> Self {
        let settings = project.shared.get::<Settings>();
        let settings = &settings.param_editor;
        let annotation = project.parts.get::<ParamAssets>().ok().and_then(|all| all.row_fmg_annotations.get(param));
        let Some(names) = annotation.filter(|_| settings.ParamEditor_Row_List_Display_Decorators) else {
            return Self { fmgs: Vec::new() };
        };
        let is_base = |fmg: &FmgDoc| is(fmg, &names.fmg_base);
        let is_dlc = |fmg: &FmgDoc| is(fmg, &names.fmg_dlc1) || is(fmg, &names.fmg_dlc2);
        let dlc_wins = !settings.ParamEditor_Row_List_Row_FMG_Prefer_Base;
        Self { fmgs: sources(project, false, &[(&is_base, true), (&is_dlc, dlc_wins)]) }
    }

    /// Those with the names of the rows, whether or not the list shows them.
    pub fn of_param(project: &'a Project, param: &str) -> Self {
        let annotation = project.parts.get::<ParamAssets>().ok().and_then(|all| all.row_fmg_annotations.get(param));
        let Some(names) = annotation else { return Self { fmgs: Vec::new() } };
        let is_base = |fmg: &FmgDoc| is(fmg, &names.fmg_base);
        let is_dlc = |fmg: &FmgDoc| is(fmg, &names.fmg_dlc1) || is(fmg, &names.fmg_dlc2);
        Self { fmgs: sources(project, false, &[(&is_base, true), (&is_dlc, true)]) }
    }

    /// Those that a search for rows looks in (`GetFmgEntriesByAssociatedParam`). C# looks for some of them by a name that no
    /// FMG has ("Ashes of War"); those of [`shown`](Self::shown) are always here.
    pub fn searched(project: &'a Project, param: &str) -> Self {
        let game = project.parts.get::<ProjectModel>().map(|model| model.descriptor.project_type).unwrap_or_default();
        let subject = subject(game, param);
        let annotation = project.parts.get::<ParamAssets>().ok().and_then(|all| all.row_fmg_annotations.get(param));
        let is_it = |fmg: &FmgDoc| {
            let is_title = || matches!(fmg.naming.group(), FmgGroup::Common | FmgGroup::Title);
            subject.is_some_and(|subject| fmg.internal_name().contains(subject) && is_title())
                || annotation.is_some_and(|names| {
                    [&names.fmg_base, &names.fmg_dlc1, &names.fmg_dlc2].iter().any(|name| is(fmg, name))
                })
        };
        Self { fmgs: sources(project, true, &[(&is_it, true)]) }
    }

    pub fn is_empty(&self) -> bool {
        self.fmgs.is_empty()
    }

    pub fn docs(&self) -> impl Iterator<Item = DocId> + '_ {
        self.fmgs.iter().map(|source| source.found.fmg.id)
    }

    fn find(&self, row: i32) -> Option<FoundText<'a>> {
        let mut found = None;
        for source in &self.fmgs {
            if let Some(index) = source.found.fmg.with_id(row).last().filter(|_| source.wins || found.is_none()) {
                found = Some(FoundText { index, ..source.found });
            }
        }
        found
    }

    /// All texts for the ID of a row: those of the base game, then those of the DLCs.
    pub fn all(&self, row: i32) -> impl Iterator<Item = &'a str> + '_ {
        let of_source = move |source: &Source<'a>| {
            let index = source.found.fmg.with_id(row).last()?;
            FoundText { index, ..source.found }.text()
        };
        self.fmgs.iter().filter_map(of_source)
    }

    /// The text for the ID of a row, empty when there is an entry without one.
    pub fn text(&self, row: i32) -> Option<&'a str> {
        self.find(row).map(|found| found.text().unwrap_or_default())
    }
}

fn is(fmg: &FmgDoc, name: &str) -> bool {
    !name.is_empty() && fmg.internal_name() == name
}

/// Says whether an FMG counts.
type Test<'a> = &'a dyn Fn(&FmgDoc) -> bool;

/// The FMGs of the primary language that one of the tests is for, with whether they win: container by container, and in
/// each test by test.
fn sources<'a>(project: &'a Project, with_unused: bool, tests: &[(Test, bool)]) -> Vec<Source<'a>> {
    let (Ok(banks), Ok(model)) = (project.parts.get::<TextBanks>(), project.parts.get::<ProjectModel>()) else {
        return Vec::new();
    };
    let Ok(language) = primary_language_of(project) else { return Vec::new() };
    let game = model.descriptor.project_type;
    let mut sources = Vec::new();
    for container in banks.primary.of_language(language) {
        if !with_unused && is_unused(game, &container.file.name) {
            continue;
        }
        for (test, wins) in tests {
            let fmgs = container.fmgs().iter().filter(|fmg| test(fmg));
            sources.extend(fmgs.map(|fmg| Source { found: FoundText { container, fmg, index: 0 }, wins: *wins }));
        }
    }
    sources
}

/// `ParamFmgUtils.GetDomainName`, but for what [`RowTexts::shown`] has for the param too.
fn subject(game: ProjectType, param: &str) -> Option<&'static str> {
    Some(match param {
        "EquipParamAccessory" => "Accessories",
        "EquipParamGoods" => "Goods",
        "EquipParamWeapon" => "Weapons",
        "Magic" if game == ProjectType::DES => "Magic",
        "Magic" => "Goods",
        "EquipParamProtector" => "Armor",
        _ => return None,
    })
}

/// The link to the text that the list shows after a row. Null when there is none.
pub fn link_of_row(project: &Project, row: u32) -> Result<Option<String>> {
    let Some((doc, index)) = project.parts.get::<ParamBanks>()?.find(row) else { return Ok(None) };
    let found = RowTexts::shown(project, &doc.name).find(doc.param().rows()[index].id);
    Ok(found.as_ref().map(command))
}
