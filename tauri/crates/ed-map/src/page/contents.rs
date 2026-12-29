//! What is in the map that a view shows, as a tree (`MapContentView.cs`, `MapEntityTypeCache.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, ProjectType, Registry, Result};
use sb_edit::Edit;
use sb_maps::meta::MapData;
use sb_maps::read::map_alias;
use sb_project::project_model::{MapNavmesh, ProjectModel};
use sb_settings::{MapObjectNameDisplayType as Naming, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{args, flag, Found, Lists, Search};
use crate::actions::classes;
use crate::check_search::{is_compared, vanilla_status, MapSearch, SearchProblem};
use crate::entities::Places;
use crate::generators::LoadedGenerators;
use crate::session::{emit, EntityKind, FileKind, MapSession, MapView, MapViews, OpenMap};

pub(super) fn register(r: &mut Registry) {
    r.list("map/contents", Arc::new(Contents));
    r.query("map/contents/info", info);
    r.query("map/contents/group", group);
    r.edit("map/contents/fold", fold);
    r.edit("map/contents/reveal", reveal);
    r.edit("map/contents/set-visible", set_visible);
}

/// `map/contents` with [`OfContents`]: the map, the categories of objects by name, the types in each, and the objects of
/// those. Lights and the like are under their files, edges under their areas. The flat list has every object under the
/// map, in the order of its files.
///
/// Rows of objects have the numbers of those, and so have the map and its files. Cells: the label; what is known beside
/// it; `map`, `category`, `type`, `file` or `object`; the kind of the objects; whether it is hidden; whether the map isn't
/// saved; the number of objects in a group, and of those that can be deleted; and the name of an object or a type.
struct Contents;

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapContents")]
pub struct OfContents {
    pub view: u32,
    pub text: String,
    pub exact: bool,
    pub flat: bool,
}

impl OfContents {
    fn search(&self) -> Search {
        Search { text: self.text.clone(), exact: self.exact }
    }
}

/// The objects of a map by what they are listed under.
#[derive(Debug)]
struct Groups {
    types: HashMap<EntityKind, Vec<(String, Vec<u32>)>>,
}

impl Groups {
    fn new(map: &OpenMap) -> Self {
        let mut types: HashMap<EntityKind, Vec<(String, Vec<u32>)>> = HashMap::new();
        for id in map.objects() {
            let Ok(entity) = map.entity(*id) else { continue };
            let name = map.type_name(*id).unwrap_or_default();
            let of_kind = types.entry(entity.kind()).or_default();
            match of_kind.iter_mut().find(|(other, _)| *other == name) {
                Some((_, objects)) => objects.push(*id),
                None => of_kind.push((name, vec![*id])),
            }
        }
        types.values_mut().for_each(|types| types.sort_by(|a, b| a.0.cmp(&b.0)));
        Self { types }
    }

    fn of(&self, kind: EntityKind) -> &[(String, Vec<u32>)] {
        self.types.get(&kind).map_or(&[], Vec::as_slice)
    }
}

/// The kinds of objects that maps of a game can have, in the order of their names.
pub(crate) fn categories(model: &ProjectModel) -> Vec<EntityKind> {
    use EntityKind::*;
    use ProjectType as Game;
    let game = model.descriptor.project_type;
    let is_ds2 = matches!(game, Game::DS2 | Game::DS2S);
    let is_older = matches!(game, Game::DS3 | Game::BB) || is_ds2;
    let mut kinds = vec![Part, Region, Event];
    let mut add = |is_there: bool, more: &[EntityKind]| kinds.extend(more.iter().filter(|_| is_there));
    add(is_ds2 || game == Game::DS3, &[PartPose]);
    add(!matches!(game, Game::DES | Game::DS1 | Game::DS1R | Game::Undefined), &[Light]);
    add(game == Game::ER, &[AutoInvadePoint, MultiPlayerWall]);
    add(matches!(game, Game::ER | Game::NR | Game::AC6), &[FogVolume]);
    add(game == Game::AC6, &[MapLimitArea]);
    add(is_older, &[LightAtlas, LightProbeVolume]);
    add(is_ds2, &[AssetConfiguration, DS2Event, DS2EventLocation, DS2Generator, DS2GeneratorRegist]);
    add(!is_ds2 && model.profile.navmesh == MapNavmesh::NvmHktBnd && game != Game::Undefined, &[Navmesh]);
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    kinds
}

/// The files that objects of a kind are listed under.
fn files_of(map: &OpenMap, kind: EntityKind) -> Option<impl Iterator<Item = u32> + '_> {
    let file = match kind {
        EntityKind::Light => FileKind::BTL,
        EntityKind::LightAtlas => FileKind::BTAB,
        EntityKind::LightProbeVolume => FileKind::BTPB,
        _ => return None,
    };
    Some(map.files().iter().filter(move |other| other.kind == file).filter_map(|file| file.node))
}

struct Rows<'a> {
    project: &'a Project,
    settings: Arc<Settings>,
    lists: &'a Lists,
    view: &'a MapView,
    map: &'a OpenMap,
    game: ProjectType,
    kinds: Vec<EntityKind>,
    groups: Arc<Groups>,
    of: OfContents,
    /// `None` without a search.
    found: Option<Arc<HashSet<u32>>>,
}

fn shown(project: &Project, view: u32) -> Result<Option<&OpenMap>> {
    let name = project.parts.get::<MapViews>()?.get(view)?.map();
    Ok(name.and_then(|name| project.parts.get::<MapSession>().ok()?.find(name)))
}

impl<'a> Rows<'a> {
    /// `None` when the view shows no open map. A list that is made again also searches again: names can be other ones since.
    fn new(project: &'a Project, of: OfContents, searches_again: bool) -> Result<Option<Self>> {
        let Some(map) = shown(project, of.view)? else { return Ok(None) };
        let model = project.parts.get::<ProjectModel>()?;
        let lists = project.parts.get::<Lists>()?;
        let search = of.search();
        let found = (!search.text.trim().is_empty()).then(|| {
            let mut all = lists.found.lock();
            let known = all.get(&of.view).filter(|known| {
                (known.map, known.changes) == (map.id().0, map.changes()) && known.search == search && !searches_again
            });
            if let Some(known) = known {
                return known.objects.clone();
            }
            let objects = MapSearch::new(&search.text, search.exact).find(project, map);
            let objects = Arc::new(objects.into_iter().collect::<HashSet<_>>());
            let found = Found { map: map.id().0, changes: map.changes(), search: search.clone(), objects };
            all.entry(of.view).insert_entry(found).get().objects.clone()
        });
        Ok(Some(Self {
            project,
            settings: project.shared.get(),
            lists,
            view: project.parts.get::<MapViews>()?.get(of.view)?,
            map,
            game: model.descriptor.project_type,
            kinds: categories(model),
            groups: map.derived(Groups::new),
            of,
            found,
        }))
    }

    /// The map is open from the start, unlike in C#: nothing else is in the list. So is what a search found.
    fn is_open(&self, row: u32) -> bool {
        let page = &self.view.page;
        let known = match &self.found {
            Some(_) => {
                Some(&page.found_folds).filter(|(search, _)| *search == self.of.search()).map(|(_, folds)| folds)
            }
            None => Some(&page.folds),
        };
        let default = self.found.is_some()
            || row == self.map.root()
            || self.settings.map_editor.MapEditor_MapContentList_Auto_Open_Tree;
        known.and_then(|folds| folds.get(&row)).copied().unwrap_or(default)
    }

    fn is_found(&self, object: u32) -> bool {
        self.found.as_ref().is_none_or(|found| found.contains(&object))
    }

    fn found_in(&self, objects: &[u32]) -> Vec<u32> {
        objects.iter().copied().filter(|object| self.is_found(*object)).collect()
    }

    fn children(&self, object: u32) -> &'a [u32] {
        self.map.entity(object).map_or(&[], |entity| entity.children())
    }

    /// The edges of an area that are listed: with a search those that it found, or all if it found the area.
    fn edges(&self, area: u32) -> Vec<u32> {
        let edges = self.children(area);
        if self.is_found(area) {
            edges.to_vec()
        } else {
            self.found_in(edges)
        }
    }

    fn row_of(&self, kind: EntityKind, name: Option<&str>) -> u32 {
        self.lists.groups.id(self.project, &(kind, name.map(str::to_owned)))
    }

    /// The regions of these games have one type.
    fn has_types(&self, kind: EntityKind) -> bool {
        use ProjectType::{BB, DES, DS1, DS1R};
        kind != EntityKind::Region || !matches!(self.game, DES | DS1 | DS1R | BB)
    }

    fn all(&self) -> Vec<u32> {
        let root = self.map.root();
        let mut rows = vec![root];
        if !self.is_open(root) {
            return rows;
        }
        if self.of.flat {
            rows.extend(self.found_in(self.map.objects()));
            return rows;
        }
        for kind in &self.kinds {
            self.add_category(*kind, &mut rows);
        }
        rows
    }

    fn add_category(&self, kind: EntityKind, rows: &mut Vec<u32>) {
        let category = self.row_of(kind, None);
        let mut below = Vec::new();
        if let Some(files) = files_of(self.map, kind) {
            for file in files {
                let objects = self.found_in(self.children(file));
                if self.found.is_some() && objects.is_empty() {
                    continue;
                }
                below.push(file);
                if self.is_open(file) {
                    below.extend(objects);
                }
            }
        } else {
            for (name, objects) in self.groups.of(kind) {
                let row = self.has_types(kind).then(|| self.row_of(kind, Some(name)));
                let before = below.len();
                below.extend(row);
                if row.is_none_or(|row| self.is_open(row)) {
                    for object in objects {
                        self.add_object(kind, *object, &mut below);
                    }
                }
                let is_empty = || !objects.iter().any(|object| self.is_listed(kind, *object));
                if self.found.is_some() && is_empty() {
                    below.truncate(before);
                }
            }
        }
        if self.found.is_some() && below.is_empty() {
            return;
        }
        rows.push(category);
        if self.is_open(category) {
            rows.extend(below);
        }
    }

    fn is_listed(&self, kind: EntityKind, object: u32) -> bool {
        self.is_found(object) || kind == EntityKind::MapLimitArea && !self.edges(object).is_empty()
    }

    fn add_object(&self, kind: EntityKind, object: u32, rows: &mut Vec<u32>) {
        if !self.is_listed(kind, object) {
            return;
        }
        rows.push(object);
        if kind == EntityKind::MapLimitArea && self.is_open(object) {
            rows.extend(self.edges(object));
        }
    }

    /// Which objects a row stands for. `None` when it is no group.
    fn objects_of(&self, row: u32) -> Option<Vec<u32>> {
        if row == self.map.root() {
            return None;
        }
        if let Some((kind, name)) = self.lists.groups.of(row) {
            if let Some(files) = files_of(self.map, kind) {
                return Some(files.flat_map(|file| self.found_in(self.children(file))).collect());
            }
            let types = self.groups.of(kind).iter().filter(|(other, _)| name.as_ref().is_none_or(|name| name == other));
            return Some(types.flat_map(|(_, objects)| self.found_in(objects)).collect());
        }
        let is_file = self.map.entity(row).is_ok_and(|entity| entity.kind() == EntityKind::Editor);
        is_file.then(|| self.found_in(self.children(row)))
    }

    /// Models can't be deleted by themselves, nor can what holds a whole file.
    fn deletable(&self, objects: &[u32]) -> Vec<u32> {
        let holds_file = |object: &u32| self.map.files().iter().any(|file| file.node == Some(*object));
        let is_model = |object: &u32| self.map.entity(*object).is_ok_and(|entity| entity.kind() == EntityKind::Models);
        objects.iter().copied().filter(|object| !holds_file(object) && !is_model(object)).collect()
    }

    /// What an object is called, and what stands beside that, as the settings say.
    fn label(&self, places: &Places, object: u32) -> (String, String) {
        let name = places.shown_name(object);
        let data = self.project.parts.get::<MapData>().ok();
        let community = data.and_then(|data| data.object_names.get(self.map.name(), &name)).unwrap_or_default();
        let known = || places.alias(self.project, object).unwrap_or_default();
        let or_name = || if community.is_empty() { name.clone() } else { community.to_owned() };
        match self.settings.map_editor.MapEditor_MapObjectName_DisplayType {
            Naming::Community => (or_name(), String::new()),
            Naming::Community_FMG => (or_name(), known()),
            Naming::Internal_Community => (name.clone(), community.to_owned()),
            Naming::Internal_FMG => (name.clone(), known()),
            Naming::Internal_Community_FMG => {
                let known = known();
                let both = match (community, known.as_str()) {
                    (community, "") => community.to_owned(),
                    ("", known) => format!("[{known}]"),
                    (community, known) => format!("{community} [{known}]"),
                };
                (name.clone(), both)
            }
            _ => (name.clone(), String::new()),
        }
    }

    fn row(&self, places: &Places, active: Option<u32>, id: u32) -> ListRow {
        let depth = |depth: u8| if self.of.flat { depth.min(1) } else { depth };
        if id == self.map.root() {
            let model = self.project.parts.get::<ProjectModel>().ok();
            let alias = model.map(|model| map_alias(model, self.map.name())).unwrap_or_default();
            let is_unsaved = self.map.docs().any(|doc| self.project.documents().is_unsaved(doc));
            let kind = format!("{:?}", EntityKind::MapRoot);
            let mut cells = vec![self.map.name().to_owned(), alias.to_owned(), "map".to_owned(), kind];
            cells.extend([String::new(), flag(is_unsaved), String::new(), String::new(), self.map.name().to_owned()]);
            let (selected, active) = (self.view.is_selected(id), active == Some(id));
            return ListRow { open: Some(self.is_open(id)), selected, active, ..ListRow::new(id, cells) };
        }
        let what = self.lists.groups.of(id);
        let entity = self.map.entity(id).ok();
        if let Some(objects) = self.objects_of(id) {
            let (label, what, kind, name, level) = match what {
                Some((kind, Some(name))) => (name.clone(), "type", format!("{kind:?}"), name, 2),
                Some((kind, None)) => (format!("{kind:?}"), "category", format!("{kind:?}"), String::new(), 1),
                None => self.file_row(id),
            };
            let label = if self.found.is_some() { format!("{label} ({})", objects.len()) } else { label };
            let has_rows = match what {
                "category" => !objects.is_empty() || self.has_files(id),
                _ => !objects.is_empty(),
            };
            let deletable = self.deletable(&objects).len();
            let mut cells = vec![label, String::new(), what.to_owned(), kind];
            cells.extend([String::new(), String::new(), objects.len().to_string(), deletable.to_string(), name]);
            let open = has_rows.then(|| self.is_open(id));
            return ListRow { heading: true, depth: level, open, ..ListRow::new(id, cells) };
        }
        let Some(entity) = entity else { return ListRow::gone(id) };
        let (label, alias) = self.label(places, id);
        let mut cells = vec![label, alias, "object".to_owned(), format!("{:?}", entity.kind())];
        cells.extend([flag(self.lists.hidden.contains(&id)), String::new()]);
        cells.extend([String::new(), String::new(), places.shown_name(id)]);
        let is_area = entity.kind() == EntityKind::MapLimitArea && !self.of.flat;
        let level = match entity.kind() {
            EntityKind::MapLimitEdge => 4,
            kind if !self.has_types(kind) => 2,
            _ => 3,
        };
        ListRow {
            depth: depth(level),
            open: (is_area && !self.edges(id).is_empty()).then(|| self.is_open(id)),
            selected: self.view.is_selected(id),
            active: active == Some(id),
            vanilla: match self.settings.map_editor.MapEditor_Vanilla_Highlight {
                true => vanilla_status(self.project, self.map, id),
                false => Default::default(),
            },
            ..ListRow::new(id, cells)
        }
    }

    fn has_files(&self, row: u32) -> bool {
        let kind = self.lists.groups.of(row).map(|(kind, _)| kind);
        kind.and_then(|kind| files_of(self.map, kind)).is_some_and(|mut files| files.next().is_some())
    }

    fn file_row(&self, id: u32) -> (String, &'static str, String, String, u8) {
        let kind = self.map.files().iter().find(|file| file.node == Some(id)).map(|file| file.kind);
        let kind = match kind {
            Some(FileKind::BTAB) => EntityKind::LightAtlas,
            Some(FileKind::BTPB) => EntityKind::LightProbeVolume,
            _ => EntityKind::Light,
        };
        let file = self.map.name_of(id).into_owned();
        let of_child = self.children(id).first().and_then(|child| self.map.type_name(*child).ok());
        let label = of_child.map_or_else(|| file.clone(), |name| format!("{name} {file}"));
        (label, "file", format!("{kind:?}"), file, 2)
    }
}

impl ListSource for Contents {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Some(rows) = Rows::new(project, args(of)?, true)? else { return Ok(ListContent::default()) };
        let docs = rows.map.docs().chain(Places::of(project, rows.map).docs(project)).collect();
        Ok(ListContent { rows: rows.all(), docs })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let Some(rows) = Rows::new(project, args(of)?, false)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let places = Places::of(project, rows.map);
        let active = rows.view.objects().last().copied();
        Ok(ids.iter().map(|id| rows.row(&places, active, *id)).collect())
    }

    /// Only the map and objects can be selected.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<OfContents>(of)?.view;
        let lists = project.parts.get::<Lists>()?;
        let mut objects = selection.ids;
        objects.retain(|row| lists.groups.of(*row).is_none());
        // The last one is where the keys go on
        if let Some(at) = objects.iter().position(|object| Some(*object) == selection.active) {
            let active = objects.remove(at);
            objects.push(active);
        }
        MapViews::update(project, view, |view| view.select(&objects, selection.mode))
    }
}

/// Opens or closes a row of the contents of a view.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FoldMapContents")]
struct Fold {
    #[serde(flatten)]
    #[ts(flatten)]
    of: OfContents,
    row: u32,
    open: bool,
}

fn fold(project: &mut Project, args: Fold) -> Result<()> {
    MapViews::update(project, args.of.view, |view| {
        let (page, search) = (&mut view.page, args.of.search());
        if search.text.trim().is_empty() {
            page.folds.insert(args.row, args.open);
            return;
        }
        if page.found_folds.0 != search {
            page.found_folds = (search, HashMap::new());
        }
        page.found_folds.1.insert(args.row, args.open);
    })?;
    emit(project, args.of.view, ViewChange::Filter);
    Ok(())
}

/// Shows an object in the contents of a view.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RevealMapObject")]
struct Reveal {
    #[serde(flatten)]
    #[ts(flatten)]
    of: OfContents,
    /// Null for the last one that is selected.
    object: Option<u32>,
    #[ts(optional)]
    request: Option<u32>,
}

/// Shows the map of an object and opens what it is under. Gives the object, or null when there is none. With a search or a
/// kind that isn't listed it can still have no row.
fn reveal(project: &mut Project, args: Reveal) -> Result<Option<u32>> {
    let view = args.of.view;
    let views = project.parts.get::<MapViews>()?;
    if let Some(request) = args.request {
        let current = views.jump(view).is_some_and(|jump| jump.request == request && Some(jump.object) == args.object);
        if !current {
            return Ok(None);
        }
    }
    let last = views.get(view)?.objects().last().copied();
    let Some(object) = args.object.or(last) else { return Ok(None) };
    let map = project.parts.get::<MapSession>()?.map_of(object)?;
    if map.view() != view {
        return Err(AppError::conflict("The map of the object is open in another view"));
    }
    let name = map.name().to_owned();
    MapViews::update(project, view, |view| view.show_map(Some(&name)))?;
    let Some(rows) = Rows::new(project, args.of.clone(), false)? else { return Ok(None) };
    let entity = rows.map.entity(object)?;
    // An edge is under its area
    let top = match entity.kind() {
        EntityKind::MapLimitEdge => entity.parent().unwrap_or(object),
        _ => object,
    };
    let kind = rows.map.entity(top)?.kind();
    let mut above = vec![rows.map.root(), rows.row_of(kind, None)];
    if files_of(rows.map, kind).is_some() {
        above.extend(rows.map.entity(top)?.parent());
    } else if rows.has_types(kind) {
        above.push(rows.row_of(kind, Some(&rows.map.type_name(top)?)));
    }
    above.extend(Some(top).filter(|top| *top != object));
    let closed: Vec<u32> = above.into_iter().filter(|row| *row != object && !rows.is_open(*row)).collect();
    for row in closed {
        fold(project, Fold { of: args.of.clone(), row, open: true })?;
    }
    Ok(Some(object))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapGroup")]
struct OfGroup {
    #[serde(flatten)]
    #[ts(flatten)]
    of: OfContents,
    row: u32,
}

/// The objects under a category, type or file, as far as the search found them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MapGroup {
    pub objects: Vec<u32>,
    /// Those that can be deleted.
    pub deletable: Vec<u32>,
}

fn group(project: &Project, args: OfGroup) -> Result<MapGroup> {
    let rows = Rows::new(project, args.of, false)?.ok_or_else(|| AppError::not_found("The view shows no map"))?;
    let objects = rows.objects_of(args.row).unwrap_or_default();
    Ok(MapGroup { deletable: rows.deletable(&objects), objects })
}

/// Shows or hides objects in the viewports. The files don't have this.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SetMapObjectsVisible")]
struct SetVisible {
    view: u32,
    /// Null for all of the map that the view shows.
    object: Option<u32>,
    /// All of the type of the object, in its map.
    same_type: bool,
    visible: bool,
}

fn set_visible(project: &mut Project, args: SetVisible) -> Result<()> {
    let objects = match args.object {
        None => shown(project, args.view)?.map(|map| map.objects().to_vec()).unwrap_or_default(),
        Some(object) => {
            let map = project.parts.get::<MapSession>()?.map_of(object)?;
            let name = map.type_name(object)?;
            let is_same = |id: &u32| map.type_name(*id).is_ok_and(|other| other == name);
            match args.same_type {
                true => map.objects().iter().copied().filter(is_same).collect(),
                false => vec![object],
            }
        }
    };
    set_objects_visible(project, args.view, &objects, Some(args.visible))
}

/// Changes the eyes in the Contents and the viewport together. None flips each object.
pub fn set_objects_visible(project: &mut Project, view: u32, objects: &[u32], visible: Option<bool>) -> Result<()> {
    let session = project.parts.get::<MapSession>()?;
    for &id in objects {
        if session.map_of(id)?.view() != view {
            return Err(AppError::invalid("This object belongs to another view"));
        }
    }
    let hidden = &mut project.parts.get_mut::<Lists>()?.hidden;
    for &object in objects {
        if visible.unwrap_or_else(|| hidden.contains(&object)) {
            hidden.remove(&object);
        } else {
            hidden.insert(object);
        }
    }
    emit(project, view, ViewChange::Filter);
    Ok(())
}

/// Whether the user hid an object of a map in the viewports (`Entity.EditorVisible`).
pub fn is_hidden(project: &Project, object: u32) -> bool {
    project.parts.get::<Lists>().is_ok_and(|lists| lists.hidden.contains(&object))
}

/// The map that a view shows, for the menus and the line above its contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MapContentsInfo {
    pub map: DocId,
    pub name: String,
    pub alias: String,
    pub root: u32,
    /// The types that the user can add an object of.
    pub creatable: Vec<CreatableType>,
    /// Whether the game has light atlases, for their settings.
    pub has_light_atlases: bool,
    /// The settings or the search ask how it differs from the game's, and `map/vanilla/read` wasn't called for it yet.
    pub needs_vanilla: bool,
    /// Why parts of the search can't find anything.
    pub problems: Vec<SearchProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreatableType {
    pub kind: EntityKind,
    /// For `map/object/create`, and the name of its row.
    pub class: String,
    /// Whether the map has objects of it.
    pub is_there: bool,
}

/// Null when the view shows no open map.
fn info(project: &Project, of: OfContents) -> Result<Option<MapContentsInfo>> {
    let Some(map) = shown(project, of.view)? else { return Ok(None) };
    let groups = map.derived(Groups::new);
    let is_there = |kind, class: &str| groups.of(kind).iter().any(|(name, _)| name == class);
    let of_list = |kind| {
        let classes = classes(map, kind).into_iter();
        classes.map(move |class| CreatableType { kind, class: class.to_owned(), is_there: is_there(kind, class) })
    };
    let entries = [EntityKind::Part, EntityKind::Region, EntityKind::Event].into_iter().flat_map(of_list);
    let kinds =
        [EntityKind::DS2GeneratorRegist, EntityKind::DS2Generator, EntityKind::DS2Event, EntityKind::DS2EventLocation];
    let has_rows = LoadedGenerators::has(project, map.id());
    let rows = kinds.into_iter().filter(|_| has_rows).map(|kind| {
        let class = format!("{kind:?}");
        CreatableType { kind, is_there: is_there(kind, &class), class }
    });
    let search = MapSearch::new(&of.text, of.exact);
    let model = project.parts.get::<ProjectModel>()?;
    let highlights = project.shared.get::<Settings>().map_editor.MapEditor_Vanilla_Highlight;
    Ok(Some(MapContentsInfo {
        map: map.id(),
        name: map.name().to_owned(),
        alias: map_alias(model, map.name()).to_owned(),
        root: map.root(),
        creatable: entries.chain(rows).collect(),
        has_light_atlases: matches!(
            model.descriptor.project_type,
            ProjectType::BB | ProjectType::DS3 | ProjectType::DS2 | ProjectType::DS2S
        ),
        needs_vanilla: (highlights || search.needs_vanilla()) && !is_compared(project, map),
        problems: search.problems(project, map),
    }))
}
