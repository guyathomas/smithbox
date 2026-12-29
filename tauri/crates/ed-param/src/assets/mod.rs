//! Param layouts, metadata, annotations, enums and the other data beside the params. Package `param-assets`
//! (tauri/docs/wave-1.md).
//!
//! It comes with the program, in `Assets/PARAM/<game>`. A project can add its own files or replace those of the program, in
//! `.smithbox/Assets/PARAM/<game>`. A file that can't be read is a warning, and the others are used.

mod data;
mod meta;
pub(crate) mod source;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use sb_contract::{AppError, ErrorCode, Part, ProjectType, Registry, Result};
use sb_io::encoding::to_lower_invariant;
use sb_params::ParamDef;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, Text, VfsPath, Warning, WriteOptions};
use sb_settings::{Assets, ParamEditorSettings, Settings};
use serde::de::DeserializeOwned;

use data::{
    AnnotationFile, AnnotationLanguageFile, GraphAnnotationFile, RowFmgAnnotationFile, RowNameLanguageFile,
    TableNameFile, TableParamFile,
};
use source::{by_name, in_parallel, File, Kind, Loader};

pub use data::{
    read as read_json, ChanceLot, CommutativityGroup, EnumOption, FieldAnnotation, FieldLayout, FieldReference,
    FieldReferenceGroup, GraphAnnotation, IconConfiguration, ItemGivePrepare, Language, LanguageName, LanguageText,
    LayoutGroup, OldRowNameEntry, OldRowNameParam, OldRowNames, ParamCategory, ParamEnum, ParamTypeInfo, ReloaderBase,
    ReloaderOffsets, RowFmgAnnotation, RowNameEntry, RowNames, SpEffectGive,
};
pub use meta::{
    Alias, AliasCondition, CalcCorrectDef, ColorEditor, DisplayName, ExtRef, FieldMeta, FmgRef, ParamMeta, ParamRef,
    RefCondition, SoulCostDef, MAP_FMGS,
};

/// There are no commands: the pages get this data with the params and their fields.
pub fn register(_r: &mut Registry) {}

const DEFS: Kind = Kind("Defs", "PARAM_Data_Log_Failed_Deseralize_ParamDef");
const TYPE_INFO: Kind = Kind("", "PARAM_Data_Log_Failed_Deseralize_ParamTypeInfo");
const META: Kind = Kind("Param Meta", "PARAM_Data_Log_Failed_Deseralize_PARAM_META");
const ANNOTATION_LANGUAGES: Kind = Kind("", "PARAM_Data_Log_Failed_Deseralize_Param_Annotation_Languages");
const ANNOTATIONS: Kind = Kind("Param Annotations", "PARAM_Data_Log_Failed_Deseralize_Param_Annotation_Entry");
const ENUMS: Kind = Kind("Param Enums", "PARAM_Data_Log_Failed_Deseralize_Param_Enum_Entry");
const ROW_NAME_LANGUAGES: Kind = Kind("", "PARAM_Data_Log_Failed_Deseralize_Row_Name_Import_Languages");
const GRAPHS: Kind = Kind("Graph Annotations", "PARAM_Data_Log_Failed_Deseralize_Graph_Annotation");
const ROW_FMGS: Kind = Kind("Row FMG Annotations", "PARAM_Data_Log_Failed_Deseralize_Row_FMG_Annotation");
const ICONS: Kind = Kind("Icon Configurations", "PARAM_Data_Log_Failed_Deseralize_Icon_Configuration");
const TABLE_PARAMS: Kind = Kind("", "PARAM_Data_Log_Failed_Table_Param_List");
const RELOADER: Kind = Kind("Param Reloader", "PARAM_Data_Log_Failed_Deseralize_Param_Reloader_Offsets");
const CATEGORIES: Kind = Kind("Param Categories", "PARAM_Data_Log_Failed_Deseralize_Param_Categories");
const COMMUTATIVITY: Kind =
    Kind("Param Commutativity Groups", "PARAM_Data_Log_Failed_Deseralize_Param_Commutative_Groups");
const FIELD_REFERENCES: Kind =
    Kind("Field Reference Groups", "PARAM_Data_Log_Failed_Deseralize_Param_Field_Reference_Group");
const LAYOUTS: Kind = Kind("Field Layouts", "PARAM_Data_Log_Failed_Deseralize_Param_Field_Layouts");

/// Everything about params that isn't in the game's files. The lists are in the order of the files, those of the project
/// first, by their key or name.
#[derive(Debug, Clone, Default)]
pub struct ParamAssets {
    /// By param type.
    pub defs: IndexMap<String, Arc<ParamDef>>,
    pub type_info: ParamTypeInfo,
    /// By param type. There is one for each of `defs`.
    pub meta: HashMap<String, ParamMeta>,
    pub annotation_languages: Vec<Language>,
    pub annotations: Annotations,
    pub enums: IndexMap<String, ParamEnum>,
    pub row_name_languages: Vec<Language>,
    pub categories: IndexMap<String, ParamCategory>,
    pub commutativity_groups: IndexMap<String, CommutativityGroup>,
    pub field_reference_groups: IndexMap<String, FieldReferenceGroup>,
    pub layouts: IndexMap<String, FieldLayout>,
    pub icon_configurations: IndexMap<String, IconConfiguration>,
    pub graph_annotations: Vec<GraphAnnotation>,
    /// By param.
    pub row_fmg_annotations: IndexMap<String, RowFmgAnnotation>,
    /// Params whose rows with the same ID are one group.
    pub table_params: IndexSet<String>,
    /// The names of those groups, by param and ID, in the language `ParamEditor_Import_Language`.
    pub table_names: IndexMap<String, IndexMap<i32, String>>,
    /// What that setting was when they were read.
    pub table_names_language: String,
    /// By the version of the game's program.
    pub reloader_offsets: IndexMap<String, ReloaderOffsets>,
}

impl Part for ParamAssets {}

/// By the name of the language, then by param type.
pub type Annotations = HashMap<String, HashMap<String, ParamAnnotation>>;

/// The names of a param and its fields in one language.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParamAnnotation {
    pub param: String,
    pub name: String,
    pub description: String,
    /// By internal name.
    pub fields: IndexMap<String, FieldAnnotation>,
}

impl ParamAssets {
    pub fn def(&self, param_type: &str) -> Option<&Arc<ParamDef>> {
        self.defs.get(param_type)
    }

    pub fn meta(&self, param_type: &str) -> Option<&ParamMeta> {
        self.meta.get(param_type)
    }

    /// `language` is the setting `ParamEditor_Annotation_Language`.
    pub fn param_annotation(&self, param_type: &str, language: &str) -> Option<&ParamAnnotation> {
        self.annotations.get(language)?.get(param_type)
    }

    pub fn annotation(&self, param_type: &str, field: &str, language: &str) -> Option<&FieldAnnotation> {
        self.param_annotation(param_type, language)?.fields.get(field)
    }

    /// For an open project. Reads many files, so call it in a task, outside any lock.
    pub fn load(model: &ProjectModel, settings: &Settings, text: &Text) -> (Self, Vec<Warning>) {
        let game = model.descriptor.project_type;
        Self::load_from(game, &Assets::path("PARAM"), Some(&model.files), &settings.param_editor, text)
    }

    /// `assets` is the folder `Assets/PARAM`. Takes under a second, but reads many files, so call it in a task.
    ///
    /// With `Param_Editor_Enable_Param_Meta_Override` it first copies the META files the project doesn't have into it.
    pub fn load_from(
        game: ProjectType,
        assets: &Path,
        project: Option<&ProjectFiles>,
        settings: &ParamEditorSettings,
        text: &Text,
    ) -> (Self, Vec<Warning>) {
        let mut loader = Loader {
            app: assets.join(game.folder()),
            project,
            project_folder: format!(".smithbox/Assets/PARAM/{}", game.folder()),
            text,
            warnings: Vec::new(),
        };
        let loader = &mut loader;
        let (defs, meta) = load_defs(loader, settings.Param_Editor_Enable_Param_Meta_Override);
        let annotation_languages =
            languages::<AnnotationLanguageFile>(loader, ANNOTATION_LANGUAGES, assets.join("Annotation Languages.json"));
        let row_name_languages =
            languages::<RowNameLanguageFile>(loader, ROW_NAME_LANGUAGES, loader.app.join("Row Import Languages.json"));

        let s = settings;
        let graphs: Vec<GraphAnnotationFile> = loader.read_both(
            GRAPHS,
            Some("Annotations.json"),
            s.Param_Editor_Enable_Graph_Annotation_Addition,
            s.Param_Editor_Enable_Graph_Annotation_Override,
        );
        let row_fmgs: Vec<RowFmgAnnotationFile> = loader.read_both(
            ROW_FMGS,
            Some("Annotations.json"),
            s.Param_Editor_Enable_Row_FMG_Annotation_Addition,
            s.Param_Editor_Enable_Row_FMG_Annotation_Override,
        );
        let mut graph_keys = HashSet::new();

        let assets = Self {
            defs,
            type_info: load_type_info(loader),
            meta,
            annotations: load_annotations(loader, &annotation_languages),
            annotation_languages,
            enums: first_by(
                loader.read_both(
                    ENUMS,
                    None,
                    s.Param_Editor_Enable_Param_Enum_Addition,
                    s.Param_Editor_Enable_Param_Enum_Override,
                ),
                |entry: &ParamEnum| entry.key.clone(),
            ),
            row_name_languages,
            categories: visible_categories(loader.read_both(
                CATEGORIES,
                None,
                s.Param_Editor_Enable_Param_Category_Addition,
                s.Param_Editor_Enable_Param_Category_Override,
            )),
            commutativity_groups: first_by(
                loader.read_both(
                    COMMUTATIVITY,
                    None,
                    s.Param_Editor_Enable_Param_Commutativity_Group_Addition,
                    s.Param_Editor_Enable_Param_Commutativity_Group_Override,
                ),
                |entry: &CommutativityGroup| entry.name.clone(),
            ),
            field_reference_groups: first_by(
                loader.read_both(
                    FIELD_REFERENCES,
                    None,
                    s.Param_Editor_Enable_Param_Field_Reference_Group_Addition,
                    s.Param_Editor_Enable_Param_Field_Reference_Group_Override,
                ),
                |entry: &FieldReferenceGroup| entry.name.clone(),
            ),
            layouts: first_by(
                loader.read_both(
                    LAYOUTS,
                    None,
                    s.Param_Editor_Enable_Field_Layout_Addition,
                    s.Param_Editor_Enable_Param_Field_Layout_Override,
                ),
                |entry: &FieldLayout| entry.name.clone(),
            ),
            icon_configurations: first_by(
                loader.read_both(
                    ICONS,
                    None,
                    s.Param_Editor_Enable_Icon_Configuration_Addition,
                    s.Param_Editor_Enable_Icon_Configuration_Override,
                ),
                |entry: &IconConfiguration| entry.name.clone(),
            ),
            // C# lets the app's file replace the project's
            graph_annotations: graphs
                .into_iter()
                .flat_map(|file| file.groups)
                .filter(|entry| graph_keys.insert((entry.param.clone(), entry.row_id.clone())))
                .collect(),
            row_fmg_annotations: first_by(row_fmgs.into_iter().flat_map(|file| file.entries), |entry| {
                entry.param.clone()
            }),
            table_params: load_table_params(loader),
            table_names: load_table_names(loader, &s.ParamEditor_Import_Language),
            table_names_language: s.ParamEditor_Import_Language.clone(),
            reloader_offsets: first_by(loader.read_both(RELOADER, None, false, false), |entry: &ReloaderOffsets| {
                entry.exe_version.clone()
            }),
        };
        (assets, std::mem::take(&mut loader.warnings))
    }

    /// The row names that come with the program, by param. `folder` is that of one of `row_name_languages`; `param` picks
    /// a single file. For the names of another folder see [`read_json`] with [`RowNames`].
    pub fn read_row_names(
        game: ProjectType,
        assets: &Path,
        folder: &str,
        param: Option<&str>,
        text: &Text,
    ) -> (IndexMap<String, RowNames>, Vec<Warning>) {
        let app = assets.join(game.folder()).join("Param Row Names").join(folder);
        let mut loader = Loader { app, project: None, project_folder: String::new(), text, warnings: Vec::new() };
        let kind = Kind("", "PARAM_RowNames_Failed_to_Load_Row_Name_Import");
        let mut files = loader.app_files(kind, ".json");
        if let Some(param) = param {
            let name = to_lower_invariant(&format!("{param}.json"));
            files.retain(|file| to_lower_invariant(file.name()) == name);
        }
        let names = first_by(loader.read(kind, &files), |names: &RowNames| names.name.clone());
        (names, loader.warnings)
    }
}

/// Apply project overrides before filtering empty entries used to suppress a bundled category.
pub(crate) fn visible_categories(items: impl IntoIterator<Item = ParamCategory>) -> IndexMap<String, ParamCategory> {
    let mut entries = first_by(items, |entry| entry.key.clone());
    entries.retain(|_, entry| !entry.hidden);
    entries
}

pub(crate) fn bundled_categories(game: ProjectType, text: &Text) -> Vec<ParamCategory> {
    let app = Assets::path("PARAM").join(game.folder());
    let mut loader = Loader { app, project: None, project_folder: String::new(), text, warnings: Vec::new() };
    let entries = loader.read_both(CATEGORIES, None, false, false);
    for warning in loader.warnings {
        tracing::warn!("{}", warning.message);
    }
    entries
}

/// Of equal keys the first one stays.
fn first_by<T>(items: impl IntoIterator<Item = T>, key: impl Fn(&T) -> String) -> IndexMap<String, T> {
    let mut map = IndexMap::new();
    for item in items {
        map.entry(key(&item)).or_insert(item);
    }
    map
}

type Defs = (IndexMap<String, Arc<ParamDef>>, HashMap<String, ParamMeta>);

fn load_defs(loader: &mut Loader, meta_from_project: bool) -> Defs {
    let files = loader.app_files(DEFS, ".xml");
    if files.is_empty() {
        let folder = loader.app.join(DEFS.0).display().to_string();
        let error = AppError::new(ErrorCode::Io, format!("There are no files in {folder}"));
        loader.warn("PARAM_Data_Setup_ParamDefs_FAIL", &[], Some(error));
    }
    let mut meta_files = by_name(loader.app_files(META, ".xml"));
    if meta_from_project {
        meta_files = project_meta(loader, meta_files);
    }

    let read_only = &*loader;
    let read = in_parallel(&files, |file| -> Result<_> {
        let def = ParamDef::from_xml(&read_only.bytes(file)?, true)?;
        // Named as the paramdef's file, not as the param type
        let meta = match meta_files.get(&to_lower_invariant(file.name())) {
            Some(file) => read_only.bytes(file).and_then(|data| Ok(ParamMeta::from_xml(&data, &def)?)),
            None => Ok((ParamMeta::blank(&def), Vec::new())),
        };
        Ok((def, meta))
    });

    let (mut defs, mut metas) = (IndexMap::new(), HashMap::new());
    for (file, read) in files.iter().zip(read) {
        let path = loader.display(file);
        let (def, meta) = match read {
            Ok(read) => read,
            Err(error) => {
                loader.warn(DEFS.1, &[&path], Some(error));
                continue;
            }
        };
        if defs.contains_key(&def.param_type) {
            let error = AppError::invalid(format!("Another file has the param type {} too", def.param_type));
            loader.warn(DEFS.1, &[&path], Some(error));
            continue;
        }
        let meta_path = meta_files.get(&to_lower_invariant(file.name())).map(|file| loader.display(file));
        let meta = match meta {
            Ok((meta, problems)) => {
                for problem in problems {
                    loader.warn(META.1, &[meta_path.as_deref().unwrap_or_default()], Some(problem.into()));
                }
                meta
            }
            Err(error) => {
                loader.warn(META.1, &[meta_path.as_deref().unwrap_or_default()], Some(error));
                ParamMeta::blank(&def)
            }
        };
        metas.insert(def.param_type.clone(), meta);
        defs.insert(def.param_type.clone(), Arc::new(def));
    }
    (defs, metas)
}

/// The project's META files. Those it doesn't have are copied into it, for the user to edit. C# means to do that too, once,
/// but looks for them in the wrong folder.
fn project_meta(loader: &mut Loader, app: HashMap<String, File>) -> HashMap<String, File> {
    let Some(project) = loader.project else { return app };
    let problems = loader.warnings.len();
    let mut files = by_name(loader.project_files(META, ".xml"));
    // When the folder couldn't be listed, the user's files may be there, and would be written over
    let mut failed = loader.warnings.len() > problems;
    for (name, file) in app {
        if files.contains_key(&name) {
            continue;
        }
        let copied = (!failed).then(|| -> Result<VfsPath> {
            let path = VfsPath::new(&format!("{}/{}/{}", loader.project_folder, META.0, file.name()))?;
            // Another program may have put it there since
            if !project.project().exists(&path) {
                project.write(&path, &loader.bytes(&file)?, &WriteOptions::NO_COPIES)?;
            }
            Ok(path)
        });
        let file = match copied {
            Some(Ok(path)) => File::Project(path),
            Some(Err(error)) => {
                failed = true;
                loader.warnings.push(Warning { message: error.message.clone(), error: Some(error) });
                file
            }
            None => file,
        };
        files.insert(name, file);
    }
    files
}

fn load_type_info(loader: &mut Loader) -> ParamTypeInfo {
    let path = loader.app.join("Param Type Info.json");
    if !path.exists() {
        return ParamTypeInfo::default();
    }
    loader.read(TYPE_INFO, &[File::App(path)]).pop().unwrap_or_default()
}

trait Languages {
    fn languages(self) -> Vec<Language>;
}

impl Languages for AnnotationLanguageFile {
    fn languages(self) -> Vec<Language> {
        self.languages
    }
}

impl Languages for RowNameLanguageFile {
    fn languages(self) -> Vec<Language> {
        self.options
    }
}

fn languages<T: Languages + DeserializeOwned + Send>(loader: &mut Loader, kind: Kind, path: PathBuf) -> Vec<Language> {
    if path.exists() {
        return loader.read::<T>(kind, &[File::App(path)]).pop().map(T::languages).unwrap_or_default();
    }
    let english = || "English".to_owned();
    vec![Language { key: "PARAM_Language_English".to_owned(), name: english(), folder: english() }]
}

fn load_annotations(loader: &mut Loader, languages: &[Language]) -> Annotations {
    let mut annotations = Annotations::new();
    for language in languages {
        let folder = format!("{}/{}", ANNOTATIONS.0, language.folder);
        let files = loader.app_files_in(ANNOTATIONS, &folder, ".json");
        let mut params = HashSet::new();
        let mut by_type = HashMap::new();
        for file in loader.read::<AnnotationFile>(ANNOTATIONS, &files) {
            if !params.insert(file.param.clone()) {
                continue;
            }
            by_type.entry(file.r#type).or_insert_with(|| ParamAnnotation {
                param: file.param,
                name: file.name,
                description: file.description,
                fields: first_by(file.fields, |field| field.field.clone()),
            });
        }
        annotations.entry(language.name.clone()).or_insert(by_type);
    }
    annotations
}

/// A list of the project takes the place of the app's.
fn load_table_params(loader: &mut Loader) -> IndexSet<String> {
    let mut files = loader.project_files_in(TABLE_PARAMS, ".smithbox/Project", ".json");
    files.retain(|file| file.name().eq_ignore_ascii_case("Table Params.json"));
    let app = loader.app.join("Table Params.json");
    let mut read: Vec<TableParamFile> = loader.read(TABLE_PARAMS, &files);
    if read.is_empty() && app.exists() {
        read = loader.read(TABLE_PARAMS, &[File::App(app)]);
    }
    read.into_iter().flat_map(|file| file.params).collect()
}

/// Names of the project replace those of the app. C# reads them only when the app has names for the game too, so names for
/// other games were lost at the next start. Here they count for every game.
fn load_table_names(loader: &mut Loader, language: &str) -> IndexMap<String, IndexMap<i32, String>> {
    let folder = format!("Param Table Names/{language}");
    // The setting is a text the user could have edited
    if VfsPath::new(&folder).is_err() {
        return IndexMap::new();
    }
    let app_kind = Kind("", "PARAM_Data_Log_Failed_Table_Group_Load");
    let project_kind = Kind("", "PARAM_Data_Log_Failed_Table_Group_Load_Project");
    let app = loader.app_files_in(app_kind, &folder, ".json");
    let project = loader.project_files_in(project_kind, &format!(".smithbox/Project/{folder}"), ".json");

    let mut names: IndexMap<String, IndexMap<i32, String>> = IndexMap::new();
    for file in loader.read::<TableNameFile>(app_kind, &app) {
        let of_param = names.entry(file.param).or_default();
        for entry in file.entries {
            of_param.entry(entry.id).or_insert(entry.name);
        }
    }
    let mut seen = HashSet::new();
    for file in loader.read::<TableNameFile>(project_kind, &project) {
        if !seen.insert(file.param.clone()) {
            continue;
        }
        let mut ids = HashSet::new();
        let of_param = names.entry(file.param).or_default();
        for entry in file.entries.into_iter().filter(|entry| ids.insert(entry.id)) {
            of_param.insert(entry.id, entry.name);
        }
    }
    names
}
