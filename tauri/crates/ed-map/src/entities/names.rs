//! What objects are called in the lists, and what else is known about them there.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use ed_param::bank::{ParamBanks, ParamDoc};
use sb_contract::services::{EntityNames, TextLookup};
use sb_contract::{DocId, Project, ProjectType};
use sb_fields::{Object, Value};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::{MapEditorSettings, Settings};

use super::placement::Places;
use super::role::Role;
use super::{fields, rows};
use crate::session::{EntityData, EntityKind, MapSession, OpenMap};

/// The model of everyone who wears armor. Their names are texts.
const HUMAN: &str = "c0000";
/// Models that mark something without a body, such as who speaks. Only the names of their rows say what.
const SYSTEM: [&str; 4] = ["c0100", "c0110", "c0120", "c1000"];

impl Places<'_> {
    /// The name that an object has in its file or param. Empty when it has none.
    pub fn name(&self, id: u32) -> Cow<'_, str> {
        match self.map.entity(id).map(|entity| entity.data()) {
            Ok(EntityData::Rows { row, location }) => {
                let name = self.params.and_then(|params| rows::name(params, *row, *location));
                Cow::Borrowed(name.unwrap_or_default())
            }
            _ => self.map.name_of(id),
        }
    }

    /// What an object is called in lists (`MapContentView`, `PrettyName`): its name, or what stands for it where its
    /// type has none, such as `Edge 2` or `Entry 5`.
    pub fn shown_name(&self, id: u32) -> String {
        let name = self.name(id);
        if !name.is_empty() {
            return name.into_owned();
        }
        self.stand_in(id).unwrap_or_else(|| {
            let numbers = self.map.derived(Numbers::new);
            format!("Entry {}", numbers.0.get(&id).copied().unwrap_or_default())
        })
    }

    fn stand_in(&self, id: u32) -> Option<String> {
        let entity = self.map.entity(id).ok()?;
        let read = |name| value_of(self.map.fields(id)?, name);
        match entity.kind() {
            // An area has the number of the collision it was made from
            EntityKind::MapLimitArea => {
                let number = integer(read("CollisionNumber")?)?;
                let sign = if number < 0 { "-" } else { "" };
                Some(format!("h{sign}{:06}", number.unsigned_abs()))
            }
            EntityKind::MapLimitEdge => Some(format!("Edge {}", self.map.child_index(id).ok()?)),
            EntityKind::LightAtlas => match read("PartName")? {
                Value::String(name) if !name.is_empty() => Some(name),
                _ => None,
            },
            // The object that holds the whole file
            EntityKind::Navmesh => {
                let kind = self.map.files().iter().find(|file| file.node == Some(id))?.kind;
                Some(format!("{}.{}", self.map.name(), format!("{kind:?}").to_lowercase()))
            }
            _ => None,
        }
    }

    /// What is known about an object beside its name (`AliasHelper.GetEntityAliasName`): what its model is called, who
    /// an NPC is, or what a treasure holds. The settings of the Map Editor say for which of them. `None` when there is
    /// nothing to show.
    pub fn alias(&self, project: &Project, id: u32) -> Option<String> {
        let entry = self.map.entity(id).ok()?.entry()?;
        let role = Role::of(entry)?;
        if !is_shown(role, &project.shared.get::<Settings>().map_editor) {
            return None;
        }
        if role == Role::Treasure {
            return self.treasure(project, entry);
        }
        let Some(Value::String(model)) = value_of(entry, "ModelName") else { return None };
        let model = to_lower_invariant(&model);
        let alias = match role {
            Role::Enemy | Role::DummyEnemy if model == HUMAN => return self.npc(project, entry, true),
            Role::Enemy | Role::DummyEnemy if SYSTEM.contains(&model.as_str()) => {
                return self.npc(project, entry, false);
            }
            Role::Enemy | Role::DummyEnemy => AliasType::Characters,
            Role::Asset | Role::DummyAsset => AliasType::Assets,
            _ => AliasType::MapPieces,
        };
        let project = project.parts.get::<ProjectModel>().ok()?;
        some(project.aliases.name(alias, &model)?)
    }

    /// By the text that the game shows, or else by the name of the row.
    fn npc(&self, project: &Project, npc: &dyn Object, has_text: bool) -> Option<String> {
        let (npcs, index) = self.npc_row(npc)?;
        let text = || {
            let id = param_integer(npcs, index, "nameId")?;
            project.shared.service::<dyn TextLookup>()?.text(project, "Title_Characters", id)
        };
        match has_text.then(text).flatten() {
            Some(text) => some(&text),
            None => some(npcs.param().rows().get(index)?.name.as_deref()?),
        }
    }

    fn npc_row(&self, npc: &dyn Object) -> Option<(&ParamDoc, usize)> {
        // Nightreign and The Duskbloods write it `NpcParamId`, where the C# doesn't find it
        row(self.params?, "NpcParam", integer(value_of(npc, "NPCParamID")?)?)
    }

    /// The name of the row with what it holds.
    fn treasure(&self, project: &Project, treasure: &dyn Object) -> Option<String> {
        let lot = value_of(treasure, "ItemLotID").or_else(|| value_of(treasure, "ItemLot1"));
        // The first of several in Demon's Souls and Dark Souls
        let lot = lot.or_else(|| value_of(treasure, "ItemLots")?.item(0));
        let (lots, index) = row(self.params?, lot_param(project)?, integer(lot?)?)?;
        some(lots.param().rows().get(index)?.name.as_deref()?)
    }

    /// The params that names and aliases come from, for a list to be made again when one changes.
    pub(crate) fn docs(&self, project: &Project) -> Vec<DocId> {
        let Some(params) = self.params else { return Vec::new() };
        let named = [Some("NpcParam"), lot_param(project)].into_iter().flatten();
        let mut docs: Vec<_> = named.filter_map(|name| Some(params.primary.get(name)?.id)).collect();
        for id in self.map.objects() {
            let Ok(EntityData::Rows { row, location }) = self.map.entity(*id).map(|entity| entity.data()) else {
                continue;
            };
            for doc in [Some(*row), *location].into_iter().flatten().filter_map(|row| params.doc_of(row)) {
                if !docs.contains(&doc) {
                    docs.push(doc);
                }
            }
        }
        docs
    }

    /// Which parts of its model an enemy shows (`GetModelMasks`), by its row in the param of NPCs. `None` when the game
    /// has no such fields, and for other objects.
    pub fn model_masks(&self, game: ProjectType, id: u32) -> Option<Vec<bool>> {
        let count = match game {
            ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R => 16,
            ProjectType::DS3 | ProjectType::BB | ProjectType::SDT | ProjectType::ER | ProjectType::NR => 32,
            _ => return None,
        };
        let entry = self.map.entity(id).ok()?.entry()?;
        if !Role::of(entry)?.is_character() {
            return None;
        }
        let (npcs, index) = self.npc_row(entry)?;
        (0..count).map(|mask| Some(param_integer(npcs, index, &format!("modelDispMask{mask}"))? != 0)).collect()
    }
}

/// The numbers of the objects without a name, as the lists count them: from 0 for each type, and for lights in each
/// file.
struct Numbers(HashMap<u32, usize>);

impl Numbers {
    fn new(map: &OpenMap) -> Self {
        use EntityKind::{Light, LightAtlas, LightProbeVolume};
        let mut counts = HashMap::new();
        let mut numbers = HashMap::new();
        for id in map.objects() {
            let Ok(entity) = map.entity(*id) else { continue };
            let ty = map.fields(*id).map(|object| object.object_type().name.clone());
            let file = entity.parent().filter(|_| matches!(entity.kind(), Light | LightAtlas | LightProbeVolume));
            let count = counts.entry((entity.kind(), ty, file)).or_insert(0);
            if map.name_of(*id).is_empty() {
                numbers.insert(*id, *count);
            }
            *count += 1;
        }
        Self(numbers)
    }
}

fn is_shown(role: Role, settings: &MapEditorSettings) -> bool {
    match role {
        Role::Enemy | Role::DummyEnemy => settings.MapEditor_Map_Contents_Display_Character_Aliases,
        Role::Asset | Role::DummyAsset => settings.MapEditor_Map_Contents_Display_Asset_Aliases,
        Role::MapPiece => settings.MapEditor_Map_Contents_Display_Map_Piece_Aliases,
        Role::Treasure => settings.MapEditor_Map_Contents_Display_Treasure_Aliases,
        _ => false,
    }
}

fn value_of(object: &dyn Object, name: &str) -> Option<Value> {
    object.get_at(fields::own_field(&object.object_type(), name)?)
}

fn integer(value: Value) -> Option<i32> {
    value.as_integer()?.try_into().ok()
}

fn some(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

/// The param with what treasures hold.
fn lot_param(project: &Project) -> Option<&'static str> {
    Some(match project.parts.get::<ProjectModel>().ok()?.descriptor.project_type {
        ProjectType::ER | ProjectType::NR | ProjectType::DB_NT | ProjectType::DB => "ItemLotParam_map",
        _ => "ItemLotParam",
    })
}

/// The first row with an ID.
fn row<'a>(params: &'a ParamBanks, param: &str, id: i32) -> Option<(&'a ParamDoc, usize)> {
    let doc = params.primary.get(param)?;
    let index = doc.rows_with_id(id).next()?;
    Some((doc, index))
}

pub(crate) fn param_integer(doc: &ParamDoc, row: usize, column: &str) -> Option<i32> {
    let value = doc.param().value(row, doc.param().column(column)?).ok()?;
    integer(rows::to_field_value(value))
}

/// For the search and for scripts: they only have the names.
#[derive(Debug)]
pub(super) struct Aliases;

impl EntityNames for Aliases {
    fn name(&self, project: &Project, map: &str, entity: &str) -> Option<String> {
        let map = project.parts.get::<MapSession>().ok()?.find(map)?;
        let places = Places::of(project, map);
        let by_name = map.derived(ByName::new);
        by_name.0.get(entity)?.iter().find_map(|id| places.alias(project, *id))
    }
}

/// The entries by their name. Those of several lists can have the same.
struct ByName(HashMap<String, Vec<u32>>);

impl ByName {
    fn new(map: &OpenMap) -> Self {
        let mut names: HashMap<_, Vec<_>> = HashMap::new();
        for (id, _, entry) in map.entries().filter(|(.., entry)| !entry.name().is_empty()) {
            names.entry(entry.name().to_owned()).or_default().push(id);
        }
        Self(names)
    }
}

pub(super) fn service() -> Arc<dyn EntityNames> {
    Arc::new(Aliases)
}
