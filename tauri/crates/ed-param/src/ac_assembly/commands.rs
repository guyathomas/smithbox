//! What the tool shows, and its edits. An edit names the design or the row it is for, because another row can be selected
//! by the time it arrives.

use std::collections::BTreeSet;

use sb_contract::{AppError, Changes, Description, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_params::{parse_integer, Value};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::binder::is_available;
use super::design::{Color, Design, Slot, AC_NAME, COLORS, DATA_NAME};
use super::designs::{Designs, SetDesign};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{FieldEdit, ParamField, ParamViews, SetFields, HISTORY};

/// The param whose rows are ACs.
const PARAM: &str = "CharaInitParam";
/// Its field with the ID of the design.
const LINK: &str = "assemDataID";
/// The most letters in a name.
const NAME_LENGTH: usize = 64;

pub fn register(r: &mut Registry) {
    r.query("param/ac-assembly/panel", panel);
    r.edit("param/ac-assembly/create", create);
    r.edit("param/ac-assembly/link", link);
    r.edit("param/ac-assembly/rename", rename);
    r.edit("param/ac-assembly/part", set_part);
    r.edit("param/ac-assembly/fill", fill);
    r.edit("param/ac-assembly/color", set_color);
    r.edit("param/ac-assembly/copy-record", copy_record);
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AcPanelOf")]
pub struct Of {
    pub view: u32,
    /// What the user typed as the ID of a new design. Without it, and for another row, one is suggested.
    pub typed: Option<TypedId>,
    /// The design that a new one is to be a copy of. If there is none with this ID, the first one is.
    pub template: i32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "TypedAcDesignId")]
pub struct TypedId {
    /// The row it was typed for, by its id in the project.
    pub row: u32,
    pub id: String,
}

/// What the tool shows for a view. It changes with its `docs`, with the view, and when the binder is saved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AcPanel {
    /// Only Armored Core VI has designs.
    pub is_available: bool,
    /// Whether `param/ac-assembly/load` has read them.
    pub is_loaded: bool,
    pub is_unsaved: bool,
    /// The active row, if it is one of `CharaInitParam`.
    pub row: Option<AcRow>,
    /// For a row whose design isn't there. Null when it has one, and when the row has no field for it.
    pub create: Option<AcNewDesign>,
    pub design: Option<AcDesign>,
    /// Why the design of the row can't be read.
    pub error: Option<String>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AcRow {
    /// Its id in the project.
    pub row: u32,
    pub id: i32,
    pub name: String,
    /// The ID of its design.
    pub assem_data_id: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AcNewDesign {
    /// The row has an ID of a design that isn't there, and the new one gets it. Otherwise the user chooses one.
    pub is_linked: bool,
    pub id: String,
    /// Why the design can't have this ID.
    pub problem: Option<String>,
    /// The design that has the ID already.
    pub existing: Option<String>,
    /// Null when there is no design at all.
    pub template: Option<AcTemplate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct AcTemplate {
    pub id: i32,
    pub label: String,
    /// Why it can't be read.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AcDesign {
    pub id: i32,
    /// The name of its entry in the binder.
    pub file: String,
    pub is_compressed: bool,
    pub assemble_version: i32,
    /// Null when the design has no place for it.
    pub ac_name: Option<String>,
    pub data_name: Option<String>,
    /// The slots whose use is known, as far as the design has them.
    pub parts: Vec<AcPart>,
    pub others: Vec<AcOtherSlot>,
    /// The colours of each record, red, green, blue and alpha: six main ones, then four that nobody knows the use of. Empty
    /// when the design has no paint.
    pub records: Vec<[Color; COLORS]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct AcPart {
    pub slot: usize,
    pub name: String,
    /// The param with the parts for this slot.
    pub param: String,
    /// Negative when the slot is empty.
    pub id: i32,
    /// The part. Null when the slot is empty or the param has no such row.
    pub row: Option<AcPartRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct AcPartRow {
    /// Its id in the project.
    pub row: u32,
    pub name: String,
}

/// A slot whose use isn't known.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct AcOtherSlot {
    pub slot: usize,
    /// As it is stored.
    pub value: i32,
}

fn panel(project: &Project, args: Of) -> Result<AcPanel> {
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let mut panel = AcPanel { version: project.version(), is_available: is_available(project)?, ..AcPanel::default() };
    let Ok(designs) = project.parts.get::<Designs>() else { return Ok(panel) };
    let params = [PARAM].into_iter().chain(Slot::KNOWN.iter().map(|slot| slot.param));
    let docs: BTreeSet<_> = params.filter_map(|name| banks.primary.get(name)).map(|doc| doc.id).collect();
    panel.docs = docs.into_iter().chain([designs.doc]).collect();
    panel.is_loaded = true;
    panel.is_unsaved = project.documents().is_unsaved(designs.doc);

    let doc = banks.primary.get(PARAM).filter(|doc| view.param() == Some(doc.id) && view.stay().is_none());
    let active = doc.and_then(|doc| Some((doc, doc.index(view.active_row()?)?)));
    let Some((doc, index)) = active else { return Ok(panel) };
    let assem_data_id = number_at(doc, index, LINK);
    let row = &doc.param().rows()[index];
    let (uid, name) = (doc.row_uid(index), row.name.clone().unwrap_or_default());
    panel.row = Some(AcRow { row: uid, id: row.id, name, assem_data_id });
    let Some(id) = assem_data_id else { return Ok(panel) };
    let words = project.shared.get::<Localization>();
    if id <= 0 || !designs.has(id) {
        let typed = args.typed.filter(|typed| typed.row == uid).map(|typed| typed.id);
        let wanted = if id > 0 { id.to_string() } else { typed.unwrap_or_else(|| designs.free_id(row.id).to_string()) };
        panel.create = Some(new_design(designs, id > 0, wanted, args.template, &words));
        return Ok(panel);
    }
    match designs.get(id, &words) {
        Ok(stored) => panel.design = Some(shown(banks, designs, id, &stored.design, &words)),
        Err(error) => panel.error = Some(error.message),
    }
    Ok(panel)
}

/// The value of a whole number in a row.
fn number_at(doc: &ParamDoc, index: usize, field: &str) -> Option<i32> {
    ParamField::of(doc.param(), field)?.value(doc.param(), index).ok()?.to_i32().ok()
}

fn new_design(designs: &Designs, is_linked: bool, id: String, template: i32, words: &Localization) -> AcNewDesign {
    let checked = design_id(&id, words);
    let existing = checked.as_ref().ok().filter(|id| designs.has(**id)).map(|id| designs.label(*id));
    let template = designs.template(template).map(|id| AcTemplate {
        id,
        label: designs.label(id),
        error: designs.get(id, words).err().map(|error| error.message),
    });
    AcNewDesign { is_linked, id, problem: checked.err().map(|error| error.message), existing, template }
}

fn shown(banks: &ParamBanks, designs: &Designs, id: i32, design: &Design, words: &Localization) -> AcDesign {
    let slots = design.slots();
    let part = |slot: &Slot| {
        let id = slot.id(*slots.get(slot.index)?);
        let row = banks.primary.get(slot.param).and_then(|doc| {
            let index = doc.rows_with_id(id).next().filter(|_| id >= 0)?;
            Some(AcPartRow {
                row: doc.row_uid(index),
                name: doc.param().rows()[index].name.clone().unwrap_or_default(),
            })
        });
        Some(AcPart { slot: slot.index, name: words.get(slot.key).to_owned(), param: slot.param.to_owned(), id, row })
    };
    let others = slots.iter().enumerate().filter(|(slot, _)| Slot::known(*slot).is_none());
    AcDesign {
        id,
        file: designs.name(id).to_owned(),
        is_compressed: design.is_compressed(),
        assemble_version: design.assemble_version(),
        ac_name: design.text(AC_NAME),
        data_name: design.text(DATA_NAME),
        parts: Slot::KNOWN.iter().filter_map(part).collect(),
        others: others.map(|(slot, value)| AcOtherSlot { slot, value: *value }).collect(),
        records: design.colors(),
    }
}

/// A whole number that the user typed.
fn typed(text: &str, words: &Localization) -> Result<i32> {
    parse_integer(text).map_err(|_| {
        AppError::invalid(words.format("PARAM_FieldInput_Invalid_Value_TT", &[&"Int32", &i32::MIN, &i32::MAX]))
    })
}

fn design_id(text: &str, words: &Localization) -> Result<i32> {
    let id = typed(text, words)?;
    match id > 0 {
        true => Ok(id),
        false => Err(AppError::invalid(words.get("PARAM_AcAssembly_New_ID_Invalid"))),
    }
}

fn row_of(project: &Project, row: u32) -> Result<(&ParamDoc, usize)> {
    let doc = project.parts.get::<ParamBanks>()?.primary.get(PARAM);
    let found = doc.and_then(|doc| Some((doc, doc.index(row)?)));
    found.ok_or_else(|| AppError::not_found("The row isn't there any more"))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CreateAcDesign")]
pub struct Create {
    /// The row that the design is for, by its id in the project.
    pub row: u32,
    /// The design to copy. If there is none with this ID, the first one is.
    pub template: i32,
    pub id: String,
}

/// Adds a copy of a design with the parts of the row, and gives the row its ID if it has another one.
fn create(project: &mut Project, args: Create) -> Result<Changes> {
    project.take_back()?;
    let words = project.shared.get::<Localization>();
    let id = design_id(&args.id, &words)?;
    let designs = project.parts.get::<Designs>()?;
    if designs.has(id) {
        return Err(AppError::conflict(words.format("PARAM_AcAssembly_New_ID_Exists", &[&designs.label(id)])));
    }
    let template = designs.template(args.template).unwrap_or(args.template);
    let mut design = designs.get(template, &words)?.design.clone();
    let (doc, index) = row_of(project, args.row)?;
    fill_from(&mut design, doc, index, &words)?;
    let link = linking(project, args.row, id)?;
    let description = Description::new(words.format("PARAM_AcAssembly_Action_Create", &[&id]));
    let action = Box::new(SetDesign::new(id, design, description.clone()));
    let Some(link) = link else { return project.execute(HISTORY, action) };
    let both = project.group(HISTORY, description, |project| {
        project.execute(HISTORY, action)?;
        project.execute(HISTORY, Box::new(link))
    })?;
    Ok(both.1)
}

/// The edit that gives a row the ID of a design. `None` when it has it.
fn linking(project: &Project, row: u32, id: i32) -> Result<Option<SetFields>> {
    let (doc, _) = row_of(project, row)?;
    let field = ParamField::of(doc.param(), LINK);
    let field = field.ok_or_else(|| AppError::not_found(format!("The row has no {LINK}")))?;
    SetFields::new(project, vec![FieldEdit { row, field, value: Value::I32(id) }])
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "LinkAcDesign")]
pub struct Link {
    /// By its id in the project.
    pub row: u32,
    pub id: String,
}

/// Lets a row use a design that is there.
fn link(project: &mut Project, args: Link) -> Result<Option<Changes>> {
    project.take_back()?;
    let words = project.shared.get::<Localization>();
    let id = design_id(&args.id, &words)?;
    if !project.parts.get::<Designs>()?.has(id) {
        return Err(AppError::not_found(words.format("PARAM_AcAssembly_No_Design", &[&id])));
    }
    let Some(link) = linking(project, args.row, id)? else { return Ok(None) };
    let (doc, index) = row_of(project, args.row)?;
    let name = words.format("PARAM_AcAssembly_Action_Link", &[&doc.param().rows()[index].id, &id]);
    project.execute(HISTORY, Box::new(link.described(Description::new(name)))).map(Some)
}

/// Changes a copy of a design and puts it in its place. No step when nothing is different, as for what the design has no
/// section for. A live change is only shown.
fn edit(
    project: &mut Project,
    id: i32,
    name: &str,
    is_live: bool,
    change: impl FnOnce(&mut Design, &Project, &Localization) -> Result<()>,
) -> Result<Option<Changes>> {
    project.take_back()?;
    let words = project.shared.get::<Localization>();
    let old = project.parts.get::<Designs>()?.get(id, &words)?;
    let mut design = old.design.clone();
    change(&mut design, project, &words)?;
    if design == old.design {
        return Ok(None);
    }
    let action = Box::new(SetDesign::new(id, design, Description::new(words.format(name, &[&id]))));
    if is_live { project.live(HISTORY, action) } else { project.execute(HISTORY, action) }.map(Some)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RenameAcDesign")]
pub struct Rename {
    pub design: i32,
    pub name: AcName,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub enum AcName {
    AcName,
    DataName,
}

fn rename(project: &mut Project, args: Rename) -> Result<Option<Changes>> {
    edit(project, args.design, "PARAM_AcAssembly_Action_Name", false, |design, _, words| {
        if args.text.encode_utf16().count() > NAME_LENGTH {
            return Err(AppError::invalid(words.format("PARAM_AcAssembly_Name_Too_Long", &[&NAME_LENGTH])));
        }
        let section = match args.name {
            AcName::AcName => AC_NAME,
            AcName::DataName => DATA_NAME,
        };
        design.set_text(section, &args.text);
        Ok(())
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetAcPart")]
pub struct SetPart {
    pub design: i32,
    pub slot: usize,
    /// The ID of the part, negative for none. For a slot whose use isn't known, the number to store.
    pub value: String,
}

fn set_part(project: &mut Project, args: SetPart) -> Result<Option<Changes>> {
    edit(project, args.design, "PARAM_AcAssembly_Action_Part", false, |design, _, words| {
        let value = typed(&args.value, words)?;
        let Some(old) = design.slots().get(args.slot).copied() else { return Ok(()) };
        let stored = match Slot::known(args.slot) {
            // What is of another kind than the slot is shown as it is stored, and stays when it is entered again
            Some(slot) if slot.id(old) == value => old,
            Some(slot) => stored(slot, value, words)?,
            None => value,
        };
        design.set_slot(args.slot, stored);
        Ok(())
    })
}

fn stored(slot: &Slot, id: i32, words: &Localization) -> Result<i32> {
    let too_great = || {
        let name = words.get(slot.key);
        AppError::invalid(words.format("PARAM_AcAssembly_Part_Too_Great", &[&name, &id, &Slot::MAX_ID]))
    };
    slot.stored(id).ok_or_else(too_great)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FillAcDesign")]
pub struct Fill {
    pub design: i32,
    /// By its id in the project.
    pub row: u32,
}

fn fill(project: &mut Project, args: Fill) -> Result<Option<Changes>> {
    edit(project, args.design, "PARAM_AcAssembly_Action_Fill", false, |design, project, words| {
        let (doc, index) = row_of(project, args.row)?;
        fill_from(design, doc, index, words)
    })
}

/// Takes the parts from the fields of a row that mean the same, for the slots that the design has.
fn fill_from(design: &mut Design, doc: &ParamDoc, index: usize, words: &Localization) -> Result<()> {
    let count = design.slots().len();
    for slot in Slot::KNOWN.iter().filter(|slot| slot.index < count) {
        if let Some(id) = number_at(doc, index, slot.field) {
            design.set_slot(slot.index, stored(slot, if id == 0 { -1 } else { id }, words)?);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetAcColor")]
pub struct SetColor {
    pub design: i32,
    pub record: usize,
    /// Its place in the record.
    pub color: usize,
    /// Red, green, blue and alpha.
    pub value: Color,
    /// While it is picked.
    pub live: bool,
}

fn set_color(project: &mut Project, args: SetColor) -> Result<Option<Changes>> {
    edit(project, args.design, "PARAM_AcAssembly_Action_Coloring", args.live, |design, _, _| {
        design.set_color(args.record, args.color, args.value);
        Ok(())
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CopyAcRecord")]
pub struct CopyRecord {
    pub design: i32,
    pub record: usize,
}

fn copy_record(project: &mut Project, args: CopyRecord) -> Result<Option<Changes>> {
    edit(project, args.design, "PARAM_AcAssembly_Action_Coloring", false, |design, _, _| {
        design.copy_record_to_all(args.record);
        Ok(())
    })
}
