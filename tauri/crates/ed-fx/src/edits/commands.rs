//! What the page can ask for. The commands of the list of effects, such as making or deleting one, come with its package.

use sb_contract::{Changes, DocId, Project, Registry, Result};
use sb_fxmodel::fx_model::{self, FxDifference, ItemId, ValuePath};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::values::{edit_values, Target};
use super::*;
use crate::core::{FxBank, FxEntry};
use crate::ui_list::{alias_of, FxViews};

pub fn register(r: &mut Registry) {
    r.edit("fx/value/set", |project, args: SetValue| {
        let SetValue { view, doc, action, path, value, is_live } = args;
        let target = Target { view, doc, item: action, live: is_live };
        edit_values(project, target, "FX_Edit_Value", move |effect| value.set(effect, action, path.into()))
    });
    r.edit("fx/value/modifier", |project, args: SetModifier| {
        let SetModifier { view, doc, action, path, edit, is_live } = args;
        let target = Target { view, doc, item: action, live: is_live };
        edit_values(project, target, "FX_Edit_Modifier", move |effect| edit.run(effect, action, path.into()))
    });
    r.edit("fx/exit/set", |project, args: SetExit| {
        let SetExit { view, doc, exit, edit, is_live } = args;
        let target = Target { view, doc, item: exit, live: is_live };
        edit_values(project, target, "FX_Edit_Exit", move |effect| edit.run(effect, exit))
    });

    r.edit("fx/tree/edit", |project, args: EditTree| {
        let TreeEdited { changes, select } = edit_tree(project, args.view, args.doc, &args.edit)?;
        Ok(TreeAnswer { changes, select })
    });
    r.edit("fx/tree/copy", |project, args: OfItem| copy(project, args.doc, args.item));
    r.query("fx/tree/clipboard", |project, (): ()| Ok(clipboard(project)));
    r.query("fx/tree/nodes", |project, args: OfState| node_infos(project, args.doc, args.state));
    r.query("fx/tree/proxy", |project, args: OfItem| proxy_info(project, args.doc, args.item));
    r.query("fx/tree/slots", |project, args: OfItem| slots(project, args.doc, args.item));
    r.query("fx/tree/exits-into", |project, args: OfItem| exits_into(project, args.doc, args.item));
    r.query("fx/tree/action-choices", |project, (): ()| Ok(lookups::action_choices(project)));

    r.task("fx/lookups/scan", |cx, (): ()| scan(&cx));
    r.query("fx/lookups/used-by", used_by);
    r.query("fx/lookups/using-resource", |project, args: OfText| using_resource(project, &args.text));
    r.task("fx/references/scan", |cx, (): ()| scan_references(&cx));
    r.edit("fx/references/info", |project, (): ()| FxReferences::scan_info(project));
    r.edit("fx/references/uses", |project, args: OfEffect| FxReferences::uses(project, args.id));
    r.task("fx/check/run", |cx, (): ()| check_project(&cx));
    r.query("fx/check/result", |project, (): ()| Ok(project.parts.get::<ProjectCheck>().ok().cloned()));
    r.query("fx/compare", compare);

    r.edit("fx/notes/list", |project, args: OfDoc| {
        let note = |(node, text)| Note { node, text };
        Ok(notes(project, args.doc)?.into_iter().map(note).collect::<Vec<_>>())
    });
    r.edit("fx/notes/set", |project, args: SetNote| {
        set_note(project, args.doc, args.node, &args.text)?;
        FxViews::announce(project);
        Ok(())
    });
    r.query("fx/templates/list", |project, (): ()| templates::names(project));
    r.query("fx/templates/exists", |project, args: OfName| templates::exists(project, &args.name));
    r.edit("fx/templates/save", |project, args: SaveTemplate| {
        templates::save(project, args.doc, args.node, &args.name)
    });
    r.edit("fx/templates/remove", |project, args: OfName| templates::archive(project, &args.name));
    r.task("fx/templates/build-starters", |cx, (): ()| build_starters(&cx));
    r.edit("fx/favorites/list", |project, (): ()| {
        let favorites = FxFavorites::ids(project)?.iter().copied().collect();
        Ok(Favorites { favorites, recent: FxFavorites::recent(project) })
    });
    r.edit("fx/favorites/set", |project, args: SetFavorite| {
        FxFavorites::set(project, &args.ids, args.is_favorite)?;
        FxViews::announce(project);
        Ok(())
    });
    r.edit("fx/favorites/visit", |project, args: OfEffect| {
        FxFavorites::visit(project, args.id);
        Ok(())
    });
}

/// Which value of an action: its index, and how many wrappers of the older games to look into.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FxValuePath")]
struct Path {
    index: usize,
    #[serde(default)]
    inner: usize,
}

impl From<Path> for ValuePath {
    fn from(Path { index, inner }: Path) -> Self {
        Self { index, inner }
    }
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SetFxValue")]
struct SetValue {
    view: u32,
    doc: DocId,
    #[ts(type = "number")]
    action: ItemId,
    path: Path,
    value: NewValue,
    /// While it is dragged or typed. The value goes back with the next edit, so the last one has to come without this.
    #[serde(default)]
    is_live: bool,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SetFxModifier")]
struct SetModifier {
    view: u32,
    doc: DocId,
    #[ts(type = "number")]
    action: ItemId,
    path: Path,
    edit: ModifierEdit,
    #[serde(default)]
    is_live: bool,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SetFxExit")]
struct SetExit {
    view: u32,
    doc: DocId,
    #[ts(type = "number")]
    exit: ItemId,
    edit: ExitEdit,
    #[serde(default)]
    is_live: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "EditFxTree")]
struct EditTree {
    view: u32,
    doc: DocId,
    edit: TreeEdit,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxTreeEdited")]
struct TreeAnswer {
    changes: Changes,
    /// What to select now.
    #[ts(type = "number | null")]
    select: Option<ItemId>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "OfFxItem")]
struct OfItem {
    doc: DocId,
    #[ts(type = "number")]
    item: ItemId,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "OfFxState")]
struct OfState {
    doc: DocId,
    /// The index of the state whose configs are shown.
    state: i32,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "OfFxDoc")]
struct OfDoc {
    doc: DocId,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "OfFx")]
struct OfEffect {
    id: i32,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "OfFxText")]
struct OfText {
    text: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "OfFxTemplate")]
struct OfName {
    name: String,
}

/// What can be pasted, by the names of the effects that it is from.
#[derive(Debug, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxClipboard")]
struct Clipboard {
    /// A node, or an action or call of the older games.
    item: Option<String>,
    /// Whether that is one that goes into a state of an older game's effect, and not a node or a call.
    is_state_action: bool,
    /// An action of the newer games.
    action: Option<String>,
}

fn clipboard(project: &Project) -> Clipboard {
    let Ok(clipboard) = project.parts.get::<FxClipboard>() else { return Clipboard::default() };
    let from = |is_action| clipboard.get(is_action).map(|copy| copy.from.clone());
    let is_state_action = clipboard.get(false).is_some_and(|copy| match &copy.item {
        Copied::DlseAction(_) => true,
        Copied::Fxr1(part) => part.is_action(),
        _ => false,
    });
    Clipboard { item: from(false), is_state_action, action: from(true) }
}

/// An effect that starts others or is started.
#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxLink")]
struct Link {
    id: i32,
    /// None if the project has no such effect.
    doc: Option<DocId>,
    name: String,
    alias: String,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxUsedBy")]
struct UsedBy {
    /// Before that only open effects are known to start others.
    is_scanned: bool,
    starts: Vec<Link>,
    started_by: Vec<Link>,
    resources: Vec<String>,
    /// None while the params aren't loaded.
    params: Option<Vec<ParamUse>>,
}

fn used_by(project: &Project, args: OfDoc) -> Result<UsedBy> {
    let bank = project.parts.get::<FxBank>()?;
    let id = bank.entry(args.doc)?.effect_id();
    let link = |id: i32| {
        let entry = bank.get(id);
        Link {
            id,
            doc: entry.map(FxEntry::id),
            name: entry.map_or_else(|| bank.stem_for(id), |entry| entry.stem().to_owned()),
            alias: entry.map(|_| alias_of(project, id)).unwrap_or_default(),
        }
    };
    Ok(UsedBy {
        is_scanned: FxLookups::of(project).is_some(),
        starts: starts(project, args.doc)?.into_iter().map(link).collect(),
        started_by: started_by(project, id)?.into_iter().map(link).collect(),
        resources: resources(project, args.doc)?.into_iter().collect(),
        params: param_uses(project, &[id])?,
    })
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "CompareFx")]
struct Compare {
    a: Side,
    b: Side,
}

/// A side of a comparison.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxSide")]
struct Side {
    doc: DocId,
    /// The game's own copy, and not the effect as it is now.
    #[serde(default)]
    is_vanilla: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxValueDifference")]
struct Difference {
    /// `Root/0/Config 0/Action 603/Fields1 12`
    key: String,
    a: Option<String>,
    b: Option<String>,
}

/// None if the game has no copy of one that was asked for.
fn compare(project: &Project, args: Compare) -> Result<Option<Vec<Difference>>> {
    let bank = project.parts.get::<FxBank>()?;
    let read = |side: Side| {
        let source = if side.is_vanilla { bank.vanilla_source(side.doc)? } else { Some(bank.source(side.doc)?) };
        source.map(|source| source.read()).transpose()
    };
    let (Some(a), Some(b)) = (read(args.a)?, read(args.b)?) else { return Ok(None) };
    let difference = |FxDifference { key, a, b }| Difference { key, a, b };
    Ok(Some(fx_model::diff(&a, &b).into_iter().map(difference).collect()))
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxNote")]
struct Note {
    #[ts(type = "number")]
    node: ItemId,
    text: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "SetFxNote")]
struct SetNote {
    doc: DocId,
    #[ts(type = "number")]
    node: ItemId,
    text: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "SaveFxTemplate")]
struct SaveTemplate {
    doc: DocId,
    #[ts(type = "number")]
    node: ItemId,
    name: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "FxFavorites")]
struct Favorites {
    favorites: Vec<i32>,
    /// The effects that were opened in this session, the last one first.
    recent: Vec<i32>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SetFxFavorites")]
struct SetFavorite {
    ids: Vec<i32>,
    is_favorite: bool,
}
