//! What is in a model, as a tree (`ModelContentsView.cs`).

use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{args, flag, shown, Page, RefIds, Search};
use crate::check_diff::{needs_vanilla, Marks};
use crate::model_core::{history, ModelBank, ModelDoc, ModelView, ModelViews, ObjectKind, Tree};
use crate::model_edits::OfView;

pub(super) fn register(r: &mut Registry) {
    r.list("model/contents", Arc::new(Contents));
    r.query("model/contents/info", info);
    r.edit("model/contents/fold", fold);
    r.edit("model/contents/set-visible", set_visible);
    r.edit("model/contents/reveal", |project, args: OfView| {
        let last = project.parts.get::<ModelViews>()?.get(args.view)?.selection().last().copied();
        reveal(project, args.view, last)
    });
}

/// The kinds by the names that they are listed under, and in the order of those.
const CATEGORIES: [(&str, ObjectKind); 11] = [
    ("ACB", ObjectKind::Acb),
    ("CLM2", ObjectKind::Clm2),
    ("Dummy", ObjectKind::Dummy),
    ("EDGE", ObjectKind::Edge),
    ("GRASS", ObjectKind::Grass),
    ("HKX", ObjectKind::Collision),
    ("HKXPWV", ObjectKind::Hkxpwv),
    ("Material", ObjectKind::Material),
    ("Mesh", ObjectKind::Mesh),
    ("Node", ObjectKind::Node),
    ("Skeleton", ObjectKind::Skeletons),
];

/// A dummy is listed among the dummies and under its bone. The second row has the id with this bit, because a row has one place.
const UNDER_BONE: u32 = 1 << 31;

/// The categories have the last ids that there are, which no object gets.
fn row_of_category(kind: ObjectKind) -> u32 {
    u32::MAX - CATEGORIES.iter().position(|category| category.1 == kind).unwrap_or_default() as u32
}

fn category_of_row(row: u32) -> Option<(&'static str, ObjectKind)> {
    CATEGORIES.get((u32::MAX - row) as usize).copied()
}

fn object_of_row(row: u32) -> u32 {
    row & !UNDER_BONE
}

/// `model/contents` with `{ view, text, exact }`: the model, the kinds in it, and the objects of each. The bones are under their
/// parent bones, with the dummies there, if the settings say so and nothing is searched for. `ref:200-299, 310` lists the
/// dummies with these reference ids.
///
/// Rows are objects, but for the first, which is the document, and the kinds. A dummy under a bone has its id with the highest
/// bit. Cells: the label; `model`, the name of the kind for its row, or that of an object's kind; whether it is hidden; and
/// whether the model isn't saved.
struct Contents;

#[derive(Deserialize)]
struct OfContents {
    view: u32,
    #[serde(flatten)]
    search: Search,
}

/// What the rows are filtered by.
enum Wanted {
    All,
    Labels(Filter),
    /// Every dummy until there are ids.
    Dummies(Option<RefIds>),
}

struct Rows<'a> {
    project: &'a Project,
    words: Arc<Localization>,
    settings: Arc<Settings>,
    view: &'a ModelView,
    doc: &'a ModelDoc,
    wanted: Wanted,
}

impl<'a> Rows<'a> {
    /// `None` when the view shows no model.
    fn new(project: &'a Project, of: &Json) -> Result<Option<Self>> {
        let OfContents { view, search } = args(of)?;
        let Some(doc) = shown(project, view)? else { return Ok(None) };
        let text = search.text.trim_start();
        let wanted = match text.get(..4) {
            _ if text.is_empty() => Wanted::All,
            Some(start) if start.eq_ignore_ascii_case("ref:") => Wanted::Dummies(RefIds::parse(&text[4..])),
            _ => Wanted::Labels(search.filter()),
        };
        let (words, settings) = (project.shared.get(), project.shared.get());
        Ok(Some(Self { project, words, settings, view: project.parts.get::<ModelViews>()?.get(view)?, doc, wanted }))
    }

    fn is_searched(&self) -> bool {
        !matches!(self.wanted, Wanted::All)
    }

    fn is_open(&self, row: u32) -> bool {
        // So that what was found is seen
        self.is_searched() || is_open(&self.settings, &self.view.page, self.doc.id, row)
    }

    fn has_hierarchy(&self) -> bool {
        !self.is_searched() && self.settings.model_editor.ModelEditor_Contents_Node_Hierarchy
    }

    fn is_match(&self, kind: ObjectKind, object: u32) -> bool {
        match &self.wanted {
            Wanted::All => true,
            Wanted::Labels(filter) => filter.matches(&Candidate::new(&self.label(object))),
            Wanted::Dummies(ids) => {
                let dummy = self.doc.index(ObjectKind::Dummy, object).and_then(|at| self.doc.flver().dummies.get(at));
                let has_id = |id: i16| ids.as_ref().is_none_or(|ids| ids.contains(id.into()));
                kind == ObjectKind::Dummy && dummy.is_some_and(|dummy| has_id(dummy.reference_id))
            }
        }
    }

    fn label(&self, object: u32) -> String {
        label(&self.words, self.doc, object, self.settings.model_editor.ModelEditor_Contents_NodeNameInMeshEntry)
    }

    fn found(&self, kind: ObjectKind) -> impl Iterator<Item = u32> + '_ {
        self.doc.objects(kind).iter().copied().filter(move |object| self.is_match(kind, *object))
    }

    fn all(&self) -> Vec<u32> {
        let root = self.doc.id.0;
        let mut rows = vec![root];
        if !self.is_open(root) {
            return rows;
        }
        let tree = self.has_hierarchy().then(|| Tree::of(self.doc));
        for (_, kind) in CATEGORIES {
            // Only Dark Souls II has them
            let is_left_out = self.is_searched() || kind == ObjectKind::Acb;
            let row = row_of_category(kind);
            let mut found = self.found(kind).peekable();
            if is_left_out && found.peek().is_none() {
                continue;
            }
            rows.push(row);
            match &tree {
                _ if !self.is_open(row) => {}
                Some(tree) if kind == ObjectKind::Node => {
                    let is_node = |object: &&u32| self.doc.index(ObjectKind::Node, **object).is_some();
                    tree.roots.iter().filter(is_node).for_each(|bone| self.with_children(tree, *bone, &mut rows));
                }
                _ => rows.extend(found),
            }
        }
        rows
    }

    /// A bone and what is under it.
    fn with_children(&self, tree: &Tree, bone: u32, rows: &mut Vec<u32>) {
        // The skeletons of some models are too deep for the stack
        let mut next = vec![bone];
        while let Some(row) = next.pop() {
            rows.push(row);
            if self.is_open(row) {
                next.extend(tree.children(row).iter().rev().map(|child| self.row_in_hierarchy(*child)));
            }
        }
    }

    fn row_in_hierarchy(&self, object: u32) -> u32 {
        match self.doc.index(ObjectKind::Dummy, object) {
            Some(_) => object | UNDER_BONE,
            None => object,
        }
    }

    /// The row that the keys go on from: the one that was clicked, or where the last selected object is listed.
    fn active(&self) -> Option<u32> {
        let object = *self.view.selection().last()?;
        let clicked = self.view.page.clicked.filter(|row| object_of_row(*row) == object);
        let is_there = |row: &u32| *row & UNDER_BONE == 0 || self.has_hierarchy();
        Some(clicked.filter(is_there).unwrap_or(object))
    }

    fn row(&self, tree: Option<&Tree>, marks: &Marks, active: Option<u32>, id: u32) -> ListRow {
        let cells = |label: String, kind: &str, is_hidden: bool| {
            let is_unsaved = id == self.doc.id.0 && self.project.documents().is_unsaved(self.doc.id);
            vec![label, kind.to_owned(), flag(is_hidden), flag(is_unsaved)]
        };
        let open = (!self.is_searched()).then(|| self.is_open(id));
        if id == self.doc.id.0 {
            let selected = self.view.root_selected();
            return ListRow {
                open,
                selected,
                active: selected,
                ..ListRow::new(id, cells(self.doc.name.clone(), "model", false))
            };
        }
        if let Some((name, kind)) = category_of_row(id) {
            let count = self.doc.objects(kind).len();
            let (label, open) = match count {
                0 => (name.to_owned(), None),
                _ if self.is_searched() => (format!("{name} ({}/{count})", self.found(kind).count()), None),
                _ => (format!("{name} ({count})"), open),
            };
            return ListRow { heading: true, depth: 1, open, ..ListRow::new(id, cells(label, name, false)) };
        }
        let object = object_of_row(id);
        let Some(place @ (kind, _)) = self.doc.place(object) else { return ListRow::gone(id) };
        let name = CATEGORIES.iter().find(|category| category.1 == kind).map_or("", |category| category.0);
        let is_nested = kind == ObjectKind::Node || id & UNDER_BONE != 0;
        let tree = tree.filter(|_| is_nested);
        let depth = tree.map_or(1, |tree| tree.path(object).len());
        ListRow {
            depth: u8::try_from(depth + 1).unwrap_or(u8::MAX),
            open: open.filter(|_| tree.is_some_and(|tree| !tree.children(object).is_empty())),
            selected: self.view.is_selected(object),
            active: active == Some(id),
            vanilla: marks.of(place),
            ..ListRow::new(id, cells(self.label(object), name, self.view.is_hidden(object)))
        }
    }
}

impl ListSource for Contents {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Some(rows) = Rows::new(project, of)? else { return Ok(ListContent::default()) };
        Ok(ListContent { rows: rows.all(), docs: vec![rows.doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let Some(rows) = Rows::new(project, of)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let tree = rows.has_hierarchy().then(|| Tree::of(rows.doc));
        let (marks, active) = (Marks::new(project, rows.doc), rows.active());
        Ok(ids.iter().map(|id| rows.row(tree.as_ref(), &marks, active, *id)).collect())
    }

    fn text(&self, project: &Project, of: &Json, id: u32) -> Result<String> {
        let Some(rows) = Rows::new(project, of)? else { return Ok(String::new()) };
        Ok(match (id == rows.doc.id.0, category_of_row(id)) {
            (true, _) => rows.doc.name.clone(),
            (_, Some((name, _))) => name.to_owned(),
            _ => rows.label(object_of_row(id)),
        })
    }

    /// The root can be selected on its own. Neither it nor a heading belongs in the object selection.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<OfContents>(of)?.view;
        ModelViews::page_mut(project, view)?.clicked = selection.active;
        let active = selection.active.map(object_of_row);
        let mut objects: Vec<u32> = selection.ids.iter().map(|row| object_of_row(*row)).collect();
        // The last one is where the keys go on
        if let Some(at) = objects.iter().position(|object| Some(*object) == active) {
            let active = objects.remove(at);
            objects.push(active);
        }
        ModelViews::select(project, view, &objects, selection.mode)
    }
}

/// What an object is listed as (`GetEntryLabel`).
fn label(words: &Localization, doc: &ModelDoc, object: u32, has_node: bool) -> String {
    let Some((kind, index)) = doc.place(object) else { return String::new() };
    let flver = doc.flver();
    let entry = || format!("{} {index}", words.get("MODEL_Contents_Entry_Title"));
    // C# leaves these empty, so that they can't be told from each other
    let named = |name: &str| if name.is_empty() { entry() } else { name.to_owned() };
    let node = |index: i32| flver.nodes.get(usize::try_from(index).ok()?).map(|node| node.name.as_str());
    match kind {
        ObjectKind::Node => named(&flver.nodes[index].name),
        ObjectKind::Material => named(&flver.materials[index].name),
        ObjectKind::Collision => named(doc.collision().map_or("", |collision| &collision.name)),
        ObjectKind::Dummy => {
            let dummy = &flver.dummies[index];
            let bone = node(dummy.parent_bone_index.into()).map_or_else(entry, str::to_owned);
            format!("{bone} [{}]", dummy.reference_id)
        }
        ObjectKind::Mesh => {
            let mesh = &flver.meshes[index];
            let material = usize::try_from(mesh.material_index).ok().and_then(|index| flver.materials.get(index));
            let name = named(material.map_or(words.get("MODEL_Contents_Mesh_Title"), |material| &material.name));
            match has_node {
                true => format!("{name} [{}]", node(mesh.node_index).unwrap_or_default()),
                false => name,
            }
        }
        _ => entry(),
    }
}

/// The model is open from the start, unlike in C#: nothing else is in the list.
fn is_open(settings: &Settings, page: &Page, model: DocId, row: u32) -> bool {
    let is_first = row == model.0 || settings.model_editor.ModelEditor_Contents_Auto_Open_Tree;
    page.folds.get(&row).copied().unwrap_or(is_first)
}

/// Opens or closes a row of the contents of a view.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct FoldContents {
    pub view: u32,
    pub row: u32,
    pub open: bool,
}

fn fold(project: &mut Project, args: FoldContents) -> Result<()> {
    ModelViews::page_mut(project, args.view)?.folds.insert(args.row, args.open);
    ModelViews::emit(project, args.view, ViewChange::Filter);
    Ok(())
}

/// Opens what an object is under, and gives the row where it is then. Null when it is no object of the model.
pub(super) fn reveal(project: &mut Project, view: u32, object: Option<u32>) -> Result<Option<u32>> {
    let settings = project.shared.get::<Settings>();
    let Some(doc) = shown(project, view)? else { return Ok(None) };
    let Some((object, (kind, _))) = object.and_then(|object| Some((object, doc.place(object)?))) else {
        return Ok(None);
    };
    let model = doc.id;
    let mut above = vec![model.0, row_of_category(kind)];
    if kind == ObjectKind::Node && settings.model_editor.ModelEditor_Contents_Node_Hierarchy {
        above.extend(Tree::of(doc).path(object).into_iter().filter(|other| *other != object));
    }
    let page = ModelViews::page_mut(project, view)?;
    let closed: Vec<u32> = above.into_iter().filter(|row| !is_open(&settings, page, model, *row)).collect();
    if !closed.is_empty() {
        page.folds.extend(closed.into_iter().map(|row| (row, true)));
        ModelViews::emit(project, view, ViewChange::Filter);
    }
    Ok(Some(object))
}

/// Shows or hides objects in the viewport. The file doesn't have this.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SetModelVisible")]
pub struct SetVisible {
    pub view: u32,
    /// Null for all.
    pub object: Option<u32>,
    /// All of the kind of the object.
    pub same_kind: bool,
    pub visible: bool,
}

fn set_visible(project: &mut Project, args: SetVisible) -> Result<()> {
    let Some(doc) = shown(project, args.view)? else { return Ok(()) };
    let objects: Vec<u32> = match args.object {
        None => doc.all_objects().collect(),
        Some(object) => {
            let (kind, _) = doc.place(object).ok_or_else(|| AppError::not_found("The object is gone"))?;
            if args.same_kind {
                doc.objects(kind).to_vec()
            } else {
                vec![object]
            }
        }
    };
    let hidden = &mut ModelViews::page_mut(project, args.view)?.hidden;
    for object in objects {
        if args.visible {
            hidden.remove(&object);
        } else {
            hidden.insert(object);
        }
    }
    ModelViews::emit(project, args.view, ViewChange::Filter);
    Ok(())
}

/// GotoTreeTarget for a model link. Following the same link twice requests a second scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct ModelJump {
    pub request: u32,
    pub object: u32,
}

/// The model of a view, for its menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContentsInfo {
    pub name: String,
    /// Of its file, as the project has it.
    pub path: String,
    pub has_collision: bool,
    /// Whether reading it again would lose something.
    pub has_changes: bool,
    /// The settings show how it differs from the game's, and `model/vanilla/read` wasn't called for it yet.
    pub needs_vanilla: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub jump: Option<ModelJump>,
}

fn info(project: &Project, args: OfView) -> Result<Option<ContentsInfo>> {
    let Some(doc) = shown(project, args.view)? else { return Ok(None) };
    let file = project.parts.get::<ModelBank>()?.container(doc.container)?;
    let views = project.parts.get::<ModelViews>()?;
    let steps = project.steps(history(args.view));
    Ok(Some(ContentsInfo {
        jump: views.get(args.view)?.page.jump.filter(|_| views.active() == args.view),
        name: doc.name.clone(),
        path: file.path.as_str().to_owned(),
        has_collision: doc.collision().is_some(),
        has_changes: project.documents().is_unsaved(doc.id) || !steps.undo.is_empty() || !steps.redo.is_empty(),
        needs_vanilla: needs_vanilla(project, doc),
    }))
}

impl ModelView {
    pub(crate) fn set_preview_visible(&mut self, object: u32, visible: bool) {
        if visible {
            self.page.hidden.remove(&object);
        } else {
            self.page.hidden.insert(object);
        }
    }

    /// Whether the user hid an object of the model in the viewport.
    pub fn is_hidden(&self, object: u32) -> bool {
        self.page.hidden.contains(&object)
    }
}
