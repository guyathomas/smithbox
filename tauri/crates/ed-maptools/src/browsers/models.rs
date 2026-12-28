//! ModelSelectorTool. Resolve a fresh file choice under the project lock.
use super::*;
use ed_map::{
    actions,
    entities::Role,
    havok_banks::{HavokFiles, Layer},
    scene,
    session::{EntityKind, FileKind, NewValue},
};
use ed_preview::browser::{models, Browse};
use sb_contract::DocId;
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::Vector3;
use sb_project::locators::{asset_map_id, is_map_id, textures};
use sb_project::project_model::{AliasType, FileKind as ProjectFileKind};
use sb_render::{
    preview::ModelPreviewKind,
    resources::{Kind, Kinds, LoadOptions},
};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
enum Category {
    Character,
    Asset,
    MapPiece,
    Collision,
}

impl Category {
    fn of(role: Role) -> Option<Self> {
        match role {
            Role::Enemy | Role::DummyEnemy => Some(Self::Character),
            Role::Asset | Role::DummyAsset => Some(Self::Asset),
            Role::MapPiece => Some(Self::MapPiece),
            Role::Collision => Some(Self::Collision),
            _ => None,
        }
    }

    fn class(self, map: &OpenMap) -> Option<&'static str> {
        let kinds: &[&str] = match self {
            Self::Character => &["Enemy"],
            Self::Asset => &["Asset", "Object"],
            Self::MapPiece => &["MapPiece"],
            Self::Collision => return None,
        };
        let classes = actions::classes(map, EntityKind::Part);
        kinds.iter().copied().find(|kind| classes.contains(kind))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
pub(crate) struct Stamp {
    view: u32,
    instance: u32,
    target: DocId,
    versions: Vec<(DocId, u32)>,
    selection: Vec<u32>,
}

#[derive(Serialize, TS)]
pub(super) struct Models {
    stamp: Stamp,
    map: String,
    folder: Option<String>,
    create: bool,
    categories: Vec<Category>,
    matching: Vec<u32>,
    update_number: bool,
    collisions: Vec<String>,
}

#[derive(Serialize, TS)]
pub(super) struct PieceFolder {
    map: String,
    alias: String,
}

/// ModelSelectorTool.DisplayMapPieceSourcePicker lists the folders containing model files.
/// Several MSBs can share one folder, and a folder need not have a matching MSB.
pub(super) fn piece_folders(p: &Project, (): ()) -> Result<Vec<PieceFolder>> {
    let model = p.parts.get::<ProjectModel>()?;
    let folders: BTreeSet<_> = model
        .locator
        .list(ProjectFileKind::MapPieces)
        .iter()
        .filter_map(|entry| entry.folder().trim_end_matches('/').rsplit('/').next())
        .map(str::to_ascii_lowercase)
        .filter(|folder| is_map_id(folder))
        .collect();
    Ok(folders
        .into_iter()
        .map(|map| {
            let alias =
                model.aliases.find(AliasType::MapNames, &map).map(|alias| alias.name.clone()).unwrap_or_default();
            PieceFolder { map, alias }
        })
        .collect())
}

fn stale() -> AppError {
    AppError::conflict("The selection or model list changed. Choose the model again.")
}

fn collisions(p: &Project, map: &OpenMap) -> Vec<String> {
    let Ok(files) = p.parts.get::<HavokFiles>() else { return vec![] };
    let prefix = format!("h{}_", map.name().trim_start_matches('m'));
    files
        .of(map.id(), FileKind::Collision)
        .filter(|f| Layer::of(f.name()) == Some(Layer::High))
        .map(|f| f.name().trim_end_matches(".hkx.dcx").replace(&prefix, "h"))
        .collect()
}

fn category(map: &OpenMap, object: u32) -> Option<Category> {
    map.entity(object).ok()?.role().and_then(Category::of)
}

pub(super) fn page(p: &Project, view: u32) -> Result<Option<Models>> {
    let model = p.parts.get::<ProjectModel>()?;
    let game = model.descriptor.project_type;
    let maps = p.parts.get::<MapSession>()?;
    let ui = p.parts.get::<MapViews>()?.get(view)?;
    let selection = ui.objects().to_vec();
    let source = selection
        .iter()
        .copied()
        .find(|&id| maps.map_of(id).and_then(|m| m.entity(id)).is_ok_and(|e| e.kind() != EntityKind::MapRoot));
    let map = match source {
        Some(id) => maps.map_of(id)?,
        None => {
            let Some(map) = current(p, view)?.or_else(|| maps.maps().iter().find(|m| m.view() == view)) else {
                return Ok(None);
            };
            map
        }
    };
    let mut matching = vec![];
    let version = |map: &OpenMap| p.documents().version(map.id()).map(|rev| (map.id(), rev)).ok_or_else(stale);
    let mut versions = BTreeSet::from([version(map)?]);
    let mut collision_names = vec![];
    let create = source.is_none();
    let mut categories = vec![];
    if let Some(object) = source {
        let kind = category(map, object).filter(|c| {
            *c != Category::Collision
                || matches!(
                    game,
                    ProjectType::ER | ProjectType::AC6 | ProjectType::NR | ProjectType::DB_NT | ProjectType::DB
                )
        });
        if let Some(kind) = kind {
            categories.push(kind);
            if kind == Category::Collision {
                collision_names = collisions(p, map)
            }
            for &id in &selection {
                let other = maps.map_of(id)?;
                if other.view() != view || category(other, id) != Some(kind) {
                    continue;
                }
                if matches!(kind, Category::MapPiece | Category::Collision) && other.id() != map.id() {
                    continue;
                }
                matching.push(id);
                versions.insert(version(other)?);
            }
        }
    } else {
        for kind in [Category::Character, Category::Asset, Category::MapPiece] {
            if kind.class(map).is_some() {
                categories.push(kind)
            }
        }
    }
    Ok(Some(Models {
        stamp: Stamp {
            view,
            instance: ui.instance(),
            target: map.id(),
            versions: versions.into_iter().collect(),
            selection,
        },
        map: map.name().into(),
        folder: asset_map_id(model, map.name()),
        create,
        categories,
        matching,
        update_number: matches!(game, ProjectType::ER | ProjectType::AC6),
        collisions: collision_names,
    }))
}

/// A foreign piece can only be assigned to pieces of a single map. The
/// browser's ordinary swap filters out other maps, but the port dialog must
/// tell the user about a mixed selection before creating a file.
pub(crate) fn port_selection(p: &Project, stamp: &Stamp, target: &str) -> Result<Vec<u32>> {
    let info = page(p, stamp.view)?
        .filter(|m| &m.stamp == stamp && m.map == target && !m.create && m.categories.contains(&Category::MapPiece))
        .ok_or_else(stale)?;
    if info.matching.is_empty() {
        return Err(stale());
    }
    let maps = p.parts.get::<MapSession>()?;
    for &id in &stamp.selection {
        let map = maps.map_of(id)?;
        if map.id() != stamp.target && category(map, id) == Some(Category::MapPiece) {
            let words = p.shared.get::<sb_settings::Localization>();
            return Err(AppError::refused(words.format("MAP_MapPiecePort_Multiple_Maps", &[&target])));
        }
    }
    Ok(info.matching)
}

#[derive(Deserialize, TS)]
pub(super) struct Choose {
    stamp: Stamp,
    category: Category,
    id: String,
    source: Option<String>,
}

#[derive(Serialize, TS)]
pub(super) struct Applied {
    created: Option<u32>,
    changed: usize,
    model: String,
}

fn lookup(p: &Project, request: &Choose, info: &Models) -> Result<String> {
    if !info.categories.contains(&request.category) {
        return Err(stale());
    }
    let kind = match request.category {
        Category::Character => ModelPreviewKind::Character,
        Category::Asset => ModelPreviewKind::Asset,
        Category::MapPiece => ModelPreviewKind::MapPiece,
        Category::Collision => {
            return info.collisions.contains(&request.id).then(|| request.id.clone()).ok_or_else(stale);
        }
    };
    let model = p.parts.get::<ProjectModel>()?;
    let cfg = p.shared.get::<Settings>();
    let opts = &cfg.map_editor;
    let map = if request.category == Category::MapPiece {
        let source = request.source.as_deref().unwrap_or(&info.map);
        if source != info.map
            && asset_map_id(model, source) != info.folder
            && (info.create
                || !opts.MapEditor_Model_Selector_Show_Other_Maps
                || opts.MapEditor_Model_Selector_Prompt_Map_Piece_Port)
        {
            return Err(AppError::refused("Review the map piece transfer first."));
        }
        Some(source.into())
    } else {
        None
    };
    let query = Browse { kind, map, filter: String::new(), exact: false };
    let choice = models(model, &query).into_iter().find(|item| item.id == request.id).ok_or_else(stale)?;
    if !opts.MapEditor_Model_Selector_Display_Low_Detail_Entries && choice.id.to_ascii_lowercase().ends_with("_l") {
        return Err(stale());
    }
    let mut name = choice.model_name;
    if name.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("aeg")) {
        name.replace_range(..3, "AEG");
    }
    Ok(name)
}

fn load_textures(p: &Project, info: &Models, kind: Category, name: &str) {
    let Ok(assets) = scene::resources(p, info.stamp.view) else { return };
    let pool = assets.resources.default_pool();
    let model = pool.project();
    let files = match kind {
        Category::Character => vec![textures::character_textures(model, name)],
        Category::Asset if name.starts_with("AEG") => vec![textures::asset_textures(name)],
        Category::Asset => vec![textures::object_textures(name)],
        Category::MapPiece => textures::map_textures(model, info.folder.as_deref().unwrap_or(&info.map)),
        Category::Collision => return,
    };
    pool.load_assets(&files, &LoadOptions { kinds: Kinds::of(Kind::Texture), ..Default::default() }, false);
}

pub(super) fn apply(p: &mut Project, request: Choose) -> Result<Applied> {
    p.take_back()?;
    let view = request.stamp.view;
    let info = page(p, view)?.filter(|info| info.stamp == request.stamp).ok_or_else(stale)?;
    let model = lookup(p, &request, &info)?;
    if info.create {
        let map = p.parts.get::<MapSession>()?.map(request.stamp.target)?;
        let class = request.category.class(map).ok_or_else(stale)?;
        let entry = actions::new_object(map, EntityKind::Part, class)?;
        let at = if scene::stage(p, view).is_ok() { scene::placement(p, view)? } else { Vector3::ZERO };
        let values = vec![("ModelName".parse()?, model.clone().into())];
        let added = actions::create(p, map.id(), entry, values, None, Some(at))?.ok_or_else(stale)?;
        let id = *added.objects.first().ok_or_else(stale)?;
        added.step.without_selection().run(p)?;
        if p.shared.get::<Settings>().map_editor.MapEditor_Model_Selector_Load_Textures_On_Create {
            load_textures(p, &info, request.category, &model);
        }
        return Ok(Applied { created: Some(id), changed: 1, model });
    }
    let edit = switch(p, &info.matching, &model)?;
    let changed = if edit.run(p)? { info.matching.len() } else { 0 };
    Ok(Applied { created: None, changed, model })
}

pub(crate) struct Switch {
    fields: Option<actions::MapStep>,
    renames: Option<actions::MapStep>,
}

impl Switch {
    pub(crate) fn run(self, project: &mut Project) -> Result<bool> {
        let steps = [self.fields, self.renames];
        let Some(first) = steps.iter().flatten().next() else { return Ok(false) };
        let history = first.history();
        let description = sb_contract::Description::new("Switch map models");
        project.group(history, description, |p| {
            for step in steps.into_iter().flatten() {
                step.run(p)?;
            }
            Ok(())
        })?;
        Ok(true)
    }
}

/// A single edit can change any number of parts across loaded maps. Names
/// must be unique across them all. Instances are allocated in their own map.
pub(crate) fn switch(p: &Project, objects: &[u32], name: &str) -> Result<Switch> {
    let settings = p.shared.get::<Settings>();
    let options = &settings.map_editor;
    let maps = p.parts.get::<MapSession>()?;
    let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
    let mut values = Vec::new();
    let mut renames = Vec::new();
    let mut names = HashSet::new();
    if options.MapEditor_Model_Selector_Update_Name {
        names.extend(maps.maps().iter().flat_map(|map| map.entries().map(|(_, _, e)| e.name().to_owned())));
    }
    let mut suffix = 0u32;
    let field = match game {
        ProjectType::ER => Some(("InstanceID", 9000i64)),
        ProjectType::AC6 => Some(("TypeIndex", 0)),
        _ => None,
    }
    .filter(|_| options.MapEditor_Model_Selector_Update_Instance_ID);
    let targets = objects.iter().copied().collect::<HashSet<_>>();
    for map in maps.maps() {
        let selected = objects.iter().filter(|&&id| map.entity(id).is_ok()).copied().collect::<Vec<_>>();
        if selected.is_empty() {
            continue;
        }
        let mut occupied = HashSet::new();
        if let Some((key, _)) = field {
            for (id, _) in map.of_kind(EntityKind::Part) {
                if targets.contains(&id) {
                    continue;
                }
                if game == ProjectType::ER
                    && !matches!(map.value(id,"ModelName"),Ok(Value::String(other)) if other.eq_ignore_ascii_case(name))
                {
                    continue;
                }
                if let Some(n) =
                    map.value(id, key).ok().and_then(|v| v.as_integer()).and_then(|n| i64::try_from(n).ok())
                {
                    occupied.insert(n);
                }
            }
        }
        let mut first = field.map_or(0, |(_, n)| n);
        for object in selected {
            let mut put = |key: &str, value: Value| -> Result<()> {
                let path = map.fields(object).and_then(|o| ed_map::entities::find_field(o, key)).ok_or_else(stale)?;
                values.push(NewValue { object, path, value });
                Ok(())
            };
            put("ModelName", name.to_owned().into())?;
            if options.MapEditor_Model_Selector_Update_Name {
                let new = loop {
                    let candidate = format!("{name}_{suffix:04}");
                    suffix += 1;
                    if names.insert(candidate.clone()) {
                        break candidate;
                    }
                };
                renames.push((object, new));
            }
            if let Some((key, _)) = field {
                while !occupied.insert(first) {
                    first += 1
                }
                put(key, Value::I64(first))?;
            }
        }
    }
    Ok(Switch {
        fields: actions::set_fields(p, values)?,
        renames: if renames.is_empty() { None } else { actions::rename(p, renames, true)? },
    })
}
