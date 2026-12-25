use std::path::{Path, PathBuf};
use std::sync::Arc;

use ed_param::bank::{ParamBanks, ParamDoc};
use ed_preview::composition::{is_part_field, parse_field, stores_modes, FieldRow, Sex};
use sb_contract::{AppError, Changes, DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_facegen::solver::{Side, NEUTRAL};
use sb_io::random::Random;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::captions::Captions;
use super::check::{FaceCheck, IssueKind};
use super::edits::{add, copy_with, set_fields};
use super::file::{new_path, with_extension, FaceFile, Library, LibraryFile};
use super::import::{ImportOptions, ImportPlan};
use super::layout::{FieldGroup, FieldKind, LayoutField};
use super::params::{differs, row_label, FaceParams, FACE_FIELD};
use super::randomise::{randomise, RandomiseOptions};
use super::view::FaceView;

/// How many variations can be made at once.
const MOST_VARIATIONS: usize = 100;

pub(super) fn register(r: &mut Registry) {
    r.query("facegen/params", params);
    r.query("facegen/shown", shown);
    r.edit("facegen/select", |project, args: SelectFace| project.parts.get::<FaceView>()?.show(project, args.row));
    r.query("facegen/layout", layout);
    r.query("facegen/usage", usage);
    r.query("facegen/face", face);
    r.query("facegen/choices", choices);
    r.query("facegen/check", check);

    r.edit("facegen/set", |project, args: SetFace| {
        let rows: Vec<_> = args.rows.into_iter().map(|row| (row, args.values.clone())).collect();
        let name = edit_name(project, &args.kind, &rows)?;
        set_fields(project, &rows, name)
    });
    r.edit("facegen/revert", revert);
    r.edit("facegen/assign", assign);
    r.edit("facegen/create", create);
    r.edit("facegen/randomise", |project, args| randomise_faces(project, &args));
    r.edit("facegen/variations", |project, args| make_variations(project, &args));

    r.task("facegen/library", |cx, args: OfLibrary| list_library(&cx, args.library));
    r.task("facegen/library/folder", |cx, args: OfLibrary| {
        let folder = cx.read(|project| args.library.folder(project))?;
        std::fs::create_dir_all(&folder)?;
        Ok(folder.display().to_string())
    });
    r.task("facegen/file", |cx, args: OfFaceFile| {
        let file = LibraryFile::read(PathBuf::from(args.path), &cx.shared().get::<Localization>());
        cx.read(|project| Ok(FaceFileInfo::of(&file, game(project)?)))
    });
    r.task("facegen/save", |cx, args: SaveFace| save(&cx, &args));
    r.task("facegen/import", |cx, args: ImportFace| import(&cx, &args));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceParam {
    pub doc: DocId,
    pub name: String,
}

/// The params that the editor works with. Which these are changes with a `view-changed` of the editor `param`, when the params were
/// read again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceParamList {
    /// Those with faces. The one that characters point at comes first.
    pub faces: Vec<FaceParam>,
    /// Those whose rows can point at a face.
    pub characters: Vec<FaceParam>,
    /// The field that they do it with.
    pub field: &'static str,
    pub version: u32,
}

/// The face that the editor shows. It changes with every `view-changed` of the editor, with one of the editor `param` (the params
/// were read again), and when its row is deleted, with its `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ShownFaceRow {
    pub face: Option<FaceRow>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

/// A row of any param.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceRow {
    pub doc: DocId,
    pub param: String,
    pub row: u32,
    /// In the game.
    pub id: i32,
    /// The ID and the name.
    pub label: String,
}

/// Shows a face, or without one nothing.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectFace {
    pub row: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfFaceParam {
    pub doc: DocId,
}

/// The groups of the fields of a param. They change with the param's `docs`, whose menu has the captions, and the texts with the
/// language and the settings.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FaceLayout {
    pub groups: Vec<FaceGroup>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FaceGroup {
    pub title: String,
    pub fields: Vec<FaceFieldInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FaceFieldInfo {
    pub kind: FieldKind,
    /// Of the field, or of the red, green and blue one of a color.
    pub names: Vec<String>,
    /// Whether [`FaceChoices`] has the models that it can choose.
    pub is_part: bool,
    pub label: String,
    /// The name in the character creator.
    pub caption: Option<String>,
    /// What FaceGen calls it.
    pub control: Option<String>,
    pub description: Option<String>,
    /// What the bytes 0 and 255 are in the game.
    pub range: Option<[f32; 2]>,
    /// The byte in the middle, for a slider of the shape or the texture.
    pub neutral: Option<i32>,
}

/// How many characters have each face, by the ID of the face. It changes with the `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceUsage {
    pub counts: Vec<(i32, usize)>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum FaceSex {
    Male,
    Female,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfFace {
    pub row: u32,
    /// That of the first character with the face, if there is none.
    pub sex: Option<FaceSex>,
}

/// What a face is made of and who has it. It changes with the `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceInfo {
    pub face: FaceRow,
    pub sex: FaceSex,
    pub parts: Vec<FacePartInfo>,
    pub users: Vec<FaceRow>,
    /// The fields with another value than in the game's own row. Empty for a new face.
    pub modified: Vec<String>,
    /// Whether the game has the face.
    pub vanilla: bool,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FacePartInfo {
    /// Empty for a head that all faces share.
    pub field: String,
    pub value: i32,
    /// The model, with that of the body if the field chooses one too.
    pub label: Option<String>,
    /// Whether the value has no model, so that another one is shown.
    pub is_fallback: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfPartField {
    pub field: String,
    pub sex: FaceSex,
}

/// The values of a field that have a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceChoices {
    pub choices: Vec<FaceChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceChoice {
    pub value: i32,
    pub label: String,
}

/// What is wrong with the faces. It changes with the `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceIssues {
    pub issues: Vec<FaceIssue>,
    pub faces: usize,
    /// At how many of them no character points.
    pub unused: usize,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceIssue {
    pub kind: IssueKind,
    /// The face, or the character whose face is missing.
    pub row: FaceRow,
    pub detail: String,
    /// The ID of the missing face.
    pub face: Option<i32>,
}

/// Gives all of these rows the same values. Those that a row has no field for, or that don't fit, are left out.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetFace {
    pub rows: Vec<u32>,
    pub values: Vec<(String, f64)>,
    pub kind: SetKind,
}

/// What the history calls the edit.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "SetFaceKind")]
pub enum SetKind {
    Field,
    Color,
    /// The values of a group with this title that were copied from another face.
    Group {
        title: String,
    },
}

/// Gives fields the values that they have in the game.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct RevertFace {
    pub row: u32,
    pub fields: Vec<String>,
    /// The title of the group that these are, if it is one.
    pub group: Option<String>,
}

/// Gives characters a face.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct AssignFace {
    /// The ID of the face in the game.
    pub face: i32,
    pub rows: Vec<u32>,
}

/// Makes a face that a character points at and that is missing.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct CreateFace {
    /// The face to copy.
    pub source: u32,
    /// The character, which the new face has the name of.
    pub character: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct RandomiseFaces {
    pub rows: Vec<u32>,
    pub sex: Option<FaceSex>,
    pub options: RandomiseOptions,
    /// The same seed gives the same values.
    pub seed: i32,
}

/// Makes copies of a face, each changed at random from what it is.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct MakeVariations {
    pub row: u32,
    pub sex: Option<FaceSex>,
    pub options: RandomiseOptions,
    pub seed: i32,
    /// From 1 to 100.
    pub count: usize,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfLibrary {
    pub library: Library,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfFaceFile {
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FaceLibraryFiles {
    pub folder: String,
    pub files: Vec<FaceFileInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FaceFileInfo {
    pub path: String,
    /// Of the face, or of a file that can't be read.
    pub name: String,
    /// Where the face is from. `None` for a file that can't be read.
    pub source: Option<FaceSource>,
    /// Why it can't be read.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FaceSource {
    /// `ER`
    pub game: String,
    pub is_same_game: bool,
    pub param: String,
    pub id: i32,
    /// ISO 8601.
    pub saved: String,
}

/// Saves a face to a library, or to a path that the user chose.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct SaveFace {
    pub row: u32,
    pub name: String,
    pub to: SaveTo,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "SaveFaceTo")]
pub enum SaveTo {
    /// In a new file, named after the face.
    Library { library: Library },
    /// A file that is there is replaced.
    File { path: String },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportFace {
    pub path: String,
    /// The face that gets the values, or that is copied.
    pub row: u32,
    pub options: ImportOptions,
    /// Whether to make a copy of the row and change that.
    pub as_new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ImportedFace {
    /// The face with the values.
    pub row: u32,
    /// What was done and what wasn't.
    pub notes: Vec<String>,
}

impl From<FaceSex> for Sex {
    fn from(sex: FaceSex) -> Self {
        match sex {
            FaceSex::Male => Self::Male,
            FaceSex::Female => Self::Female,
        }
    }
}

impl From<Sex> for FaceSex {
    fn from(sex: Sex) -> Self {
        match sex {
            Sex::Male => Self::Male,
            Sex::Female => Self::Female,
        }
    }
}

impl FaceParam {
    fn of(doc: &ParamDoc) -> Self {
        Self { doc: doc.id, name: doc.name.clone() }
    }
}

impl FaceRow {
    pub(crate) fn of(doc: &ParamDoc, index: usize) -> Self {
        let row = FieldRow::new(doc.param(), index).expect("the index is of a row");
        Self { doc: doc.id, param: doc.name.clone(), row: doc.row_uid(index), id: row.id(), label: row_label(row) }
    }
}

impl FaceFileInfo {
    fn of(file: &LibraryFile, game: &str) -> Self {
        let source = file.face.as_ref().ok().map(|face| FaceSource {
            game: face.game.clone(),
            is_same_game: face.game.eq_ignore_ascii_case(game),
            param: face.param.clone(),
            id: face.source_id,
            saved: face.saved.clone(),
        });
        let error = file.face.as_ref().err().cloned();
        Self { path: file.path.display().to_string(), name: file.name(), source, error }
    }
}

/// The folder name of the project's game.
fn game(project: &Project) -> Result<&'static str> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type.folder())
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get()
}

/// The language that the user chose for what the params are called.
fn language(project: &Project) -> String {
    project.shared.get::<Settings>().param_editor.ParamEditor_Annotation_Language.clone()
}

fn groups(project: &Project, params: &FaceParams, doc: &ParamDoc) -> Vec<FieldGroup> {
    let words = words(project);
    params.groups(doc, &language(project), &words)
}

pub(crate) fn row_of(doc: &ParamDoc, index: usize) -> FieldRow<'_> {
    FieldRow::new(doc.param(), index).expect("the index is of a row")
}

/// The params that say who has a face, and in which the faces are.
pub(crate) fn docs_of_users(params: &FaceParams) -> Vec<DocId> {
    params.docs().chain(params.sources()).map(|doc| doc.id).collect()
}

fn params(project: &Project, (): ()) -> Result<FaceParamList> {
    let params = FaceParams::of(project)?;
    Ok(FaceParamList {
        faces: params.docs().map(FaceParam::of).collect(),
        characters: params.sources().into_iter().map(FaceParam::of).collect(),
        field: FACE_FIELD,
        version: project.version(),
    })
}

fn shown(project: &Project, (): ()) -> Result<ShownFaceRow> {
    let params = FaceParams::of(project)?;
    let shown = project.parts.get::<FaceView>()?.shown(&params);
    let found = shown.map(|face| params.find(face.row)).transpose()?;
    Ok(ShownFaceRow {
        face: found.map(|(doc, index)| FaceRow::of(doc, index)),
        version: project.version(),
        docs: found.map(|(doc, _)| doc.id).into_iter().collect(),
    })
}

fn layout(project: &Project, args: OfFaceParam) -> Result<FaceLayout> {
    let params = FaceParams::of(project)?;
    let doc = params.docs().find(|doc| doc.id == args.doc);
    let doc = doc.ok_or_else(|| AppError::not_found("The param has no faces, or isn't there any more"))?;
    Ok(FaceLayout {
        groups: group_infos(project, &params, doc),
        version: project.version(),
        docs: std::iter::once(doc.id).chain(Captions::doc(&params)).collect(),
    })
}

/// The groups of a param with what the fields are called.
pub(crate) fn group_infos(project: &Project, params: &FaceParams, doc: &ParamDoc) -> Vec<FaceGroup> {
    let labels = Labels {
        params,
        doc,
        captions: Captions::of(params),
        has_modes: stores_modes(doc.param()),
        words: &words(project),
        language: &language(project),
        internal: project.shared.get::<Settings>().face_gen_editor.FaceGenEditor_Show_Internal_Names,
    };
    let group = |group: FieldGroup| FaceGroup {
        title: group.title,
        fields: group.fields.iter().map(|field| labels.info(field)).collect(),
    };
    groups(project, params, doc).into_iter().map(group).collect()
}

struct Labels<'a> {
    params: &'a FaceParams<'a>,
    doc: &'a ParamDoc,
    captions: Captions,
    /// Whether the fields are the coefficients themselves.
    has_modes: bool,
    words: &'a Localization,
    /// That of the annotations.
    language: &'a str,
    /// Whether to show the names that the fields have in the param.
    internal: bool,
}

impl Labels<'_> {
    fn info(&self, field: &LayoutField) -> FaceFieldInfo {
        let name = &field.name;
        let caption = self.captions.get(self.params, name).filter(|_| !self.has_modes).map(str::to_owned);
        let control = self.control(name);
        let annotation = self.doc.param().param_type.as_deref();
        let annotation = annotation.and_then(|kind| self.params.assets.annotation(kind, name, self.language));
        let is_filled = |text: &&String| !text.trim().is_empty();
        // `Face - Geometry Data [19]` says no more than the name of the field
        let annotated = annotation.map(|field| &field.name).filter(is_filled).filter(|name| !name.contains("Data ["));
        let label = [caption.as_ref(), annotated, control.as_ref()].into_iter().flatten().next();
        let range = self.params.faces.game_range(self.doc.param(), name).filter(|_| field.kind == FieldKind::Slider);
        FaceFieldInfo {
            kind: field.kind,
            names: field.names().map(str::to_owned).collect(),
            is_part: field.kind == FieldKind::Other && is_part_field(name),
            label: label.filter(|_| !self.internal).unwrap_or(name).clone(),
            description: annotation.map(|field| &field.description).filter(is_filled).cloned(),
            range: range.map(|range| [range.min, range.max]),
            neutral: (field.kind == FieldKind::Slider && parse_field(name).is_some()).then_some(NEUTRAL),
            caption,
            control,
        }
    }

    fn control(&self, name: &str) -> Option<String> {
        let field = parse_field(name)?;
        if self.has_modes {
            let key = match field.side {
                Side::Shape => "FACEGEN_Field_Shape_Mode",
                Side::Texture => "FACEGEN_Field_Texture_Mode",
            };
            return Some(self.words.format(key, &[&field.number]));
        }
        let controls = self.params.faces.facegen().controls()?;
        let controls = match field.side {
            Side::Shape => &controls.geometry_symmetric_controls,
            Side::Texture => &controls.texture_symmetric_controls,
        };
        Some(controls.get(usize::try_from(field.number).ok()?)?.label.clone())
    }
}

fn usage(project: &Project, (): ()) -> Result<FaceUsage> {
    let params = FaceParams::of(project)?;
    Ok(FaceUsage { counts: params.users().counts(), version: project.version(), docs: docs_of_users(&params) })
}

fn face(project: &Project, args: OfFace) -> Result<FaceInfo> {
    let params = FaceParams::of(project)?;
    let (doc, index) = params.find(args.row)?;
    let row = row_of(doc, index);
    let sex = args.sex.map_or_else(|| params.sex_of(doc, row.id()), Sex::from);
    let part = |part: ed_preview::composition::FacePart| FacePartInfo {
        label: part.label(),
        is_fallback: part.is_fallback,
        value: part.value,
        field: part.field,
    };
    let is_referenced = params.referenced().is_some_and(|referenced| referenced.id == doc.id);
    let users = params.users();
    let users = if is_referenced { users.of(row.id()) } else { &[] };
    let vanilla = params.vanilla(doc, row.id());
    let names = super::params::field_names(doc.param());
    Ok(FaceInfo {
        face: FaceRow::of(doc, index),
        sex: sex.into(),
        parts: params.faces.parts(row, sex).into_iter().map(part).collect(),
        users: users.iter().map(|user| FaceRow::of(user.doc, user.index)).collect(),
        modified: names.filter(|name| differs(row, vanilla, name)).map(str::to_owned).collect(),
        vanilla: vanilla.is_some(),
        version: project.version(),
        docs: docs_of_users(&params),
    })
}

fn choices(project: &Project, args: OfPartField) -> Result<FaceChoices> {
    let choices = FaceParams::of(project)?.faces.choices(&args.field, args.sex.into()).into_iter();
    Ok(FaceChoices { choices: choices.map(|c| FaceChoice { value: c.value, label: c.models }).collect() })
}

fn check(project: &Project, (): ()) -> Result<FaceIssues> {
    let params = FaceParams::of(project)?;
    let FaceCheck { issues, faces, unused } = FaceCheck::run(&params);
    let issue = |issue: super::check::Issue| FaceIssue {
        kind: issue.kind,
        row: FaceRow::of(issue.doc, issue.index),
        detail: issue.detail,
        face: issue.face,
    };
    let issues = issues.into_iter().map(issue).collect();
    Ok(FaceIssues { issues, faces, unused, version: project.version(), docs: docs_of_users(&params) })
}

/// The ID of a row of any param.
fn id_of(project: &Project, row: u32) -> Result<i32> {
    let gone = || AppError::not_found("The row isn't there any more");
    let (doc, index) = project.parts.get::<ParamBanks>()?.find(row).ok_or_else(gone)?;
    Ok(doc.param().rows()[index].id)
}

pub(crate) fn edit_name(project: &Project, kind: &SetKind, rows: &[(u32, Vec<(String, f64)>)]) -> Result<String> {
    let words = words(project);
    let Some((row, values)) = rows.first() else { return Ok(String::new()) };
    let id = id_of(project, *row)?;
    let field = values.first().map_or("", |(field, _)| field);
    Ok(match kind {
        SetKind::Field => words.format("FACEGEN_Action_Edit_Field", &[&field, &id]),
        SetKind::Color => words.format("FACEGEN_Action_Edit_Color", &[&field, &id]),
        SetKind::Group { title } if rows.len() == 1 => words.format("FACEGEN_Action_Paste_Group", &[title, &id]),
        SetKind::Group { title } => words.format("FACEGEN_Action_Paste_Group_Rows", &[title, &rows.len()]),
    })
}

fn revert(project: &mut Project, args: RevertFace) -> Result<Option<Changes>> {
    let params = FaceParams::of(project)?;
    let (doc, index) = params.find(args.row)?;
    let id = doc.param().rows()[index].id;
    let Some(vanilla) = params.vanilla(doc, id) else { return Ok(None) };
    let value = |field: &String| Some((field.clone(), vanilla.value(field)?.to_f64().ok()?));
    let values = args.fields.iter().filter_map(value).collect();
    let words = words(project);
    let name = match (&args.group, args.fields.first()) {
        (Some(title), _) => words.format("FACEGEN_Action_Revert_Group", &[title, &id]),
        (None, Some(field)) => words.format("FACEGEN_Action_Revert_Field", &[field, &id]),
        (None, None) => return Ok(None),
    };
    set_fields(project, &[(args.row, values)], name)
}

fn assign(project: &mut Project, args: AssignFace) -> Result<Option<Changes>> {
    let name = words(project).format("FACEGEN_Action_Assign", &[&args.face, &args.rows.len()]);
    let value = || vec![(FACE_FIELD.to_owned(), f64::from(args.face))];
    let rows: Vec<_> = args.rows.iter().map(|row| (*row, value())).collect();
    set_fields(project, &rows, name)
}

fn create(project: &mut Project, args: CreateFace) -> Result<u32> {
    project.take_back()?;
    let params = FaceParams::of(project)?;
    let missing = params.users().missing.into_iter().find(|user| user.uid() == args.character);
    let missing = missing.ok_or_else(|| AppError::not_found("The face of the character isn't missing any more"))?;
    let (doc, index) = params.find(args.source)?;
    if params.referenced().is_none_or(|referenced| referenced.id != doc.id) {
        return Err(AppError::invalid("Characters don't point at the param of this face"));
    }
    let mut row = copy_with(doc, index, &[])?;
    row.id = missing.face;
    row.name = Some(missing.row().name().unwrap_or_default().to_owned());
    let doc = doc.id;
    show_first(project, doc, vec![row])
}

/// Adds the rows and shows the first one, which is returned.
fn show_first(project: &mut Project, doc: DocId, rows: Vec<sb_params::DetachedRow>) -> Result<u32> {
    let added = add(project, doc, rows)?;
    let first = *added.first().ok_or_else(|| AppError::internal("No row was added"))?;
    project.parts.get::<FaceView>()?.show(project, Some(first))?;
    Ok(first)
}

fn randomise_faces(project: &mut Project, args: &RandomiseFaces) -> Result<Option<Changes>> {
    project.take_back()?;
    let params = FaceParams::of(project)?;
    let mut random = Random::new(args.seed);
    let mut rows = Vec::with_capacity(args.rows.len());
    for uid in &args.rows {
        let (doc, index) = params.find(*uid)?;
        let row = row_of(doc, index);
        let sex = args.sex.map_or_else(|| params.sex_of(doc, row.id()), Sex::from);
        let groups = groups(project, &params, doc);
        rows.push((*uid, randomise(&params, row, sex, &groups, &args.options, &mut random)));
    }
    let words = words(project);
    let name = match args.rows.as_slice() {
        [] => return Ok(None),
        [row] => words.format("FACEGEN_Action_Randomise", &[&id_of(project, *row)?]),
        rows => words.format("FACEGEN_Action_Randomise_Rows", &[&rows.len()]),
    };
    set_fields(project, &rows, name)
}

/// Returns the new faces, which are selected then. Unlike in C# this is one step, which takes the copies away again.
fn make_variations(project: &mut Project, args: &MakeVariations) -> Result<Vec<u32>> {
    if !(1..=MOST_VARIATIONS).contains(&args.count) {
        return Err(AppError::invalid(format!("Between 1 and {MOST_VARIATIONS} variations can be made at once")));
    }
    project.take_back()?;
    let params = FaceParams::of(project)?;
    let (doc, index) = params.find(args.row)?;
    let row = row_of(doc, index);
    let sex = args.sex.map_or_else(|| params.sex_of(doc, row.id()), Sex::from);
    let groups = groups(project, &params, doc);
    let options = RandomiseOptions { around_current: true, ..args.options.clone() };
    let mut random = Random::new(args.seed);
    let copy = |_| copy_with(doc, index, &randomise(&params, row, sex, &groups, &options, &mut random));
    let rows = (0..args.count).map(copy).collect::<Result<_>>()?;
    let doc = doc.id;
    let added = add(project, doc, rows)?;
    project.parts.get::<FaceView>()?.show_with(project, added.first().copied(), added.clone())?;
    Ok(added)
}

fn list_library(cx: &TaskContext, library: Library) -> Result<FaceLibraryFiles> {
    let (folder, game) = cx.read(|project| Ok((library.folder(project)?, game(project)?)))?;
    let files = LibraryFile::list(&folder, &cx.shared().get::<Localization>())?;
    let files = files.iter().map(|file| FaceFileInfo::of(file, game)).collect();
    Ok(FaceLibraryFiles { folder: folder.display().to_string(), files })
}

/// Returns the path.
fn save(cx: &TaskContext, args: &SaveFace) -> Result<String> {
    let (file, folder) = cx.read(|project| {
        let params = FaceParams::of(project)?;
        let (doc, index) = params.find(args.row)?;
        let groups = groups(project, &params, doc);
        let file = FaceFile::of_row(&params, doc, row_of(doc, index), game(project)?, args.name.trim(), &groups);
        let folder = match &args.to {
            SaveTo::Library { library } => Some(library.folder(project)?),
            SaveTo::File { .. } => None,
        };
        Ok((file, folder))
    })?;
    let path = match (&args.to, folder) {
        (SaveTo::File { path }, _) => with_extension(PathBuf::from(path)),
        (_, folder) => new_path(&folder.unwrap_or_default(), &args.name),
    };
    file.save(&path, &cx.shared().get::<Localization>())?;
    Ok(path.display().to_string())
}

fn import(cx: &TaskContext, args: &ImportFace) -> Result<ImportedFace> {
    let words = cx.shared().get::<Localization>();
    let file = FaceFile::load(Path::new(&args.path), &words)?;
    cx.edit(|project| {
        project.take_back()?;
        let params = FaceParams::of(project)?;
        let (doc, index) = params.find(args.row)?;
        let groups = groups(project, &params, doc);
        let plan = ImportPlan::new(&params, doc, &file, game(project)?, args.options, &groups, &words);
        let ImportPlan { values, mut notes } = plan;
        if args.as_new {
            let mut row = copy_with(doc, index, &values)?;
            row.name = Some(file.name.clone());
            let doc = doc.id;
            return Ok(ImportedFace { row: show_first(project, doc, vec![row])?, notes });
        }
        let id = doc.param().rows()[index].id;
        let name = words.format("FACEGEN_Action_Import", &[&file.name, &id]);
        if set_fields(project, &[(args.row, values)], name)?.is_none() {
            notes.push(words.get("FACEGEN_Import_Note_Nothing").to_owned());
        }
        Ok(ImportedFace { row: args.row, notes })
    })
}
