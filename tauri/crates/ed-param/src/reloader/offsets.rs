//! Where the params are in the memory of a game, and how it gives items (`GameOffsetBaseEntry.cs`,
//! `ParamReloaderOffsets.cs`). From `Assets/PARAM/<game>/Param Reloader`, one file for each version of the game.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_process::game_link::{parse_hex, Code, Field, Game, OffsetGroup, OffsetGroups, Pattern, Relative};
use sb_settings::{Assets, Settings};
use serde::Deserialize;

/// The code of a call has no room for more on the stack. The games take up to three.
pub const MOST_ARGUMENTS: usize = 8;

/// What is known about one version of a game.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(from = "RawOffsets")]
pub struct ReloaderOffsets {
    pub exe_name: String,
    pub exe_version: String,
    pub bases: Vec<Base>,
}

/// The games keep their params in up to two places.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Base {
    /// A pointer to the repository of the params.
    pub repository: Place,
    /// The steps from there to the object that has the params.
    pub outer_path: Vec<i32>,
    /// The steps from the slot of a param to the param. None in DS2S, whose slots point right at it.
    pub inner_path: Vec<i32>,
    /// The rest is in the param: the number of its rows, and its first row.
    pub count: i32,
    pub rows: i32,
    /// In a row, where its data is, from the start of the param.
    pub row_pointer: i32,
    pub row_size: i32,
    /// The slot of each param, in the object that has them.
    pub params: IndexMap<String, i32>,
    /// The same for the params of the loaded map, by the name in front of the map's.
    pub map_params: IndexMap<String, i32>,
    /// Which map is loaded, in the same object.
    pub map_id: Option<i32>,
    /// What an item has in its ID in the game beside that of its row, for each param with items.
    pub categories: IndexMap<String, i32>,
    pub items: Option<ItemGive>,
    pub sp_effects: Option<SpEffectGive>,
}

/// An address in the program: the first match of a pattern, and otherwise a distance from the start of the program, which is
/// only right in the version it was found in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub pattern: Option<Pattern>,
    /// From the match on to where the code there refers to, and so on.
    pub relatives: Vec<Relative>,
    pub offset: Option<i32>,
}

/// How a game takes the items (`ItemGiveLayout`). Each table begins with the number of items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemLayout {
    /// `{ id, quantity, durability }` (DS3).
    Durability,
    /// `{ id, quantity, -1, gem }` (ER).
    Gem,
    /// `{ id, quantity, -1, source }` (SDT).
    Source,
    /// Descriptors of 0x50 bytes (NR).
    Descriptor,
    /// `{ id, quantity, -1 }` (AC6).
    Basic,
}

/// The function of the game that gives items: `give(manager, table, status, r9, stack arguments..)`.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemGive {
    pub layout: ItemLayout,
    /// For each call.
    pub most: usize,
    pub source: i32,
    pub r9: Argument,
    pub stack: Vec<Argument>,
    pub function: Place,
    /// A pointer to the manager, 0 before a character is loaded.
    pub manager: Place,
    pub prepares: Vec<Prepare>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Argument {
    /// A block of memory that begins with -1.
    Scratch,
    Value(i64),
}

/// What is called for each item of a param before it is given: `lookup(&row, id)`, then `prepare(&row, &descriptor)`. In
/// Nightreign that rolls the effects of a relic.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prepare {
    pub param: String,
    pub lookup: Place,
    pub prepare: Place,
    /// What can be chosen instead of being rolled.
    pub slots: Vec<Slot>,
    /// The rows of this param with the ID of a pool, whose `pool_field` has an ID in `value_param`.
    pub pool_param: String,
    pub pool_field: String,
    pub weight_field: Option<String>,
    pub value_param: String,
}

/// One value in the descriptor of an item, from `field:offset:kind:number`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    /// Of the item's row, with the ID of its pool.
    pub field: String,
    pub offset: i32,
    /// Its name is `PARAM_Tools_ItemGib_Slot_<kind>` with the number, or without a kind the field.
    pub kind: Option<String>,
    pub number: String,
}

/// The function that puts a SpEffect on a character: `apply(character, id, flag)`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpEffectGive {
    pub param: String,
    pub function: Place,
    /// A pointer to the manager of the characters, and the steps from there to the player.
    pub manager: Place,
    pub player_path: Vec<i32>,
    pub flag: i32,
    /// The third argument once more, in games that take a number with a fraction there.
    pub xmm2: Option<f32>,
}

impl OffsetGroup for ReloaderOffsets {
    fn exe_name(&self) -> &str {
        &self.exe_name
    }

    fn exe_version(&self) -> &str {
        &self.exe_version
    }
}

pub type Offsets = OffsetGroups<ReloaderOffsets>;

/// The offsets of a game, empty for one that has none. They are read once.
pub fn offsets(game: ProjectType) -> Arc<Offsets> {
    static ALL: Mutex<Option<HashMap<ProjectType, Arc<Offsets>>>> = Mutex::new(None);
    let mut all = ALL.lock();
    let known = all.get_or_insert_default().entry(game).or_insert_with(|| {
        let folder = Assets::path("PARAM").join(game.folder()).join("Param Reloader");
        let groups = OffsetGroups::load(&folder, |file, error| {
            tracing::warn!("[Param Reloader] Failed to read {}: {error}", file.display());
        });
        Arc::new(groups)
    });
    known.clone()
}

/// The offsets to use for a running game. With `Automatically Use Latest` those of its version if there are any, and
/// otherwise the newest; C# always takes the newest.
pub fn chosen<'a>(offsets: &'a Offsets, settings: &Settings, version: &str) -> Option<&'a ReloaderOffsets> {
    let settings = &settings.param_editor;
    let picked = usize::try_from(settings.ParamReloader_Current_Offsets).ok();
    // The setting is one for all games, so it may be too large for this one
    let picked = picked.filter(|_| !settings.ParamReloader_Use_Latest_Offset).and_then(|at| offsets.iter().nth(at));
    picked.or_else(|| offsets.for_version(version).into_iter().next())
}

impl Base {
    /// The slot of a param, and its map if it belongs to one: `0xAABBCCDD` for `<name>_mAA_BB_CC_DD`.
    pub fn slot(&self, param: &str) -> Option<(i32, Option<u32>)> {
        if let Some(slot) = self.params.get(param) {
            return Some((*slot, None));
        }
        let (name, map) = param.split_at_checked(param.len().checked_sub("_m10_02_00_00".len())?)?;
        let slot = self.map_params.get(name)?;
        Some((*slot, Some(parse_map(map.strip_prefix("_m")?)?)))
    }
}

/// `10_02_00_00`
fn parse_map(map: &str) -> Option<u32> {
    let mut id = 0;
    for part in map.split('_') {
        let is_number = part.len() == 2 && part.bytes().all(|digit| digit.is_ascii_digit());
        id = (id << 8) | is_number.then(|| part.parse::<u32>().ok()).flatten()?;
    }
    Some(id)
}

pub fn map_name(id: u32) -> String {
    let [a, b, c, d] = id.to_be_bytes();
    format!("m{a:02}_{b:02}_{c:02}_{d:02}")
}

impl Place {
    pub fn is_known(&self) -> bool {
        self.pattern.is_some() || self.offset.is_some()
    }

    /// Where the pattern leads to.
    pub fn found(&self, game: &Game, image: &Code) -> Option<u64> {
        let address = image.first(self.pattern.as_ref()?)?.address;
        self.relatives.iter().try_fold(address, |site, relative| game.target(site, *relative).ok())
    }

    /// The distance in the program that the file has.
    pub fn fixed(&self, game: &Game) -> Option<u64> {
        Some(sb_process::game_link::offset(game.module().base, self.offset?))
    }
}

// ---------------------------------------------------------------- The files

type List<T> = Option<Vec<T>>;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawOffsets {
    exe_name: Field,
    exe_version: Field,
    bases: List<RawBase>,
}

/// Every value is a text. Numbers are in base 16, and the bytes of a pattern are `0x48,0x??`.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawBase {
    param_base_aob: Field,
    param_base_aob_relative_offset: Field,
    param_base: Field,
    param_outer_path: Field,
    param_inner_path: Field,
    param_count_offset: Field,
    param_data_offset: Field,
    row_pointer_offset: Field,
    row_header_size: Field,
    map_id_offset: Field,
    map_param_offsets: List<String>,
    param_offsets: List<String>,
    #[serde(rename = "itemIDCategories")]
    item_id_categories: List<String>,
    item_give_layout: Field,
    /// In base 10.
    item_give_max_entries: Field,
    item_give_source: Field,
    item_give_r9: Field,
    item_give_stack_args: Field,
    item_give_func_aob: Field,
    item_give_func_aob_relative_offset: Field,
    item_give_func_offset: Field,
    item_give_manager_aob: Field,
    item_give_manager_aob_relative_offset: Field,
    item_give_manager_offset: Field,
    item_give_prepare: List<RawPrepare>,
    sp_effect_give: Option<RawSpEffect>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawPrepare {
    param: Field,
    lookup_func_aob: Field,
    lookup_func_aob_relative_offset: Field,
    lookup_func_offset: Field,
    prepare_func_aob: Field,
    prepare_func_aob_relative_offset: Field,
    prepare_func_offset: Field,
    slots: List<String>,
    slot_pool_param: Field,
    slot_pool_field: Field,
    slot_pool_weight_field: Field,
    slot_value_param: Field,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawSpEffect {
    param: Field,
    func_aob: Field,
    func_aob_relative_offset: Field,
    func_offset: Field,
    chr_manager_aob: Field,
    chr_manager_aob_relative_offset: Field,
    chr_manager_offset: Field,
    player_path: Field,
    flag: Field,
    /// In base 10.
    xmm2: Field,
}

fn place(aob: &Field, relatives: &Field, offset: &Field) -> Place {
    let relatives = relatives.as_str().split(',').filter(|relative| !relative.trim().is_empty());
    Place {
        pattern: Pattern::parse(&aob.as_str().replace("0x", " ").replace(',', " ")),
        relatives: relatives.filter_map(Relative::parse).collect(),
        offset: hex(offset),
    }
}

fn hex(field: &Field) -> Option<i32> {
    if field.is_blank() {
        None
    } else {
        field.hex()
    }
}

/// `0x80/0x80`
fn path(field: &Field) -> Vec<i32> {
    if field.is_blank() {
        Vec::new()
    } else {
        field.as_str().split('/').filter_map(parse_hex).collect()
    }
}

/// `NpcParam:0x88`
fn numbers(list: List<String>) -> IndexMap<String, i32> {
    let number = |entry: &String| {
        let (name, number) = entry.split_once(':')?;
        Some((name.to_owned(), parse_hex(number)?))
    };
    list.unwrap_or_default().iter().filter_map(number).collect()
}

fn argument(text: &str) -> Argument {
    match text.trim() {
        text if text.eq_ignore_ascii_case("scratch") => Argument::Scratch,
        "" => Argument::Value(0),
        text => Argument::Value(parse_hex(text).unwrap_or_default().into()),
    }
}

impl From<RawOffsets> for ReloaderOffsets {
    fn from(raw: RawOffsets) -> Self {
        Self {
            exe_name: raw.exe_name.as_str().to_owned(),
            exe_version: raw.exe_version.as_str().to_owned(),
            bases: raw.bases.unwrap_or_default().into_iter().map(Base::from).collect(),
        }
    }
}

impl From<RawBase> for Base {
    fn from(raw: RawBase) -> Self {
        let number = |field| hex(field).unwrap_or_default();
        let items = raw.items();
        Self {
            repository: place(&raw.param_base_aob, &raw.param_base_aob_relative_offset, &raw.param_base),
            outer_path: path(&raw.param_outer_path),
            inner_path: path(&raw.param_inner_path),
            count: number(&raw.param_count_offset),
            rows: number(&raw.param_data_offset),
            row_pointer: number(&raw.row_pointer_offset),
            row_size: number(&raw.row_header_size),
            params: numbers(raw.param_offsets),
            map_params: numbers(raw.map_param_offsets),
            map_id: hex(&raw.map_id_offset),
            categories: numbers(raw.item_id_categories),
            items,
            sp_effects: raw.sp_effect_give.and_then(RawSpEffect::known),
        }
    }
}

impl RawBase {
    /// None in a game whose function isn't known.
    fn items(&self) -> Option<ItemGive> {
        let layouts = [
            ("Durability", ItemLayout::Durability),
            ("Gem", ItemLayout::Gem),
            ("Source", ItemLayout::Source),
            ("Descriptor", ItemLayout::Descriptor),
            ("Basic", ItemLayout::Basic),
        ];
        let (_, layout) = layouts.into_iter().find(|(name, _)| self.item_give_layout.is(name))?;
        let stack = self.item_give_stack_args.as_str();
        let give = ItemGive {
            layout,
            most: self.item_give_max_entries.as_str().trim().parse().unwrap_or(1).max(1),
            source: hex(&self.item_give_source).unwrap_or_default(),
            r9: argument(self.item_give_r9.as_str()),
            stack: if stack.is_empty() {
                Vec::new()
            } else {
                stack.split(',').take(MOST_ARGUMENTS).map(argument).collect()
            },
            function: place(
                &self.item_give_func_aob,
                &self.item_give_func_aob_relative_offset,
                &self.item_give_func_offset,
            ),
            manager: place(
                &self.item_give_manager_aob,
                &self.item_give_manager_aob_relative_offset,
                &self.item_give_manager_offset,
            ),
            prepares: self.item_give_prepare.iter().flatten().map(Prepare::from).collect(),
        };
        (give.function.is_known() && give.manager.is_known()).then_some(give)
    }
}

impl From<&RawPrepare> for Prepare {
    fn from(raw: &RawPrepare) -> Self {
        let text = |field: &Field| field.as_str().to_owned();
        let slot = |slot: &String| {
            let mut parts = slot.split(':');
            Some(Slot {
                field: parts.next()?.to_owned(),
                offset: parse_hex(parts.next()?)?,
                kind: parts.next().map(str::to_owned),
                number: parts.next().unwrap_or_default().to_owned(),
            })
        };
        Self {
            param: text(&raw.param),
            lookup: place(&raw.lookup_func_aob, &raw.lookup_func_aob_relative_offset, &raw.lookup_func_offset),
            prepare: place(&raw.prepare_func_aob, &raw.prepare_func_aob_relative_offset, &raw.prepare_func_offset),
            slots: raw.slots.iter().flatten().filter_map(slot).collect(),
            pool_param: text(&raw.slot_pool_param),
            pool_field: text(&raw.slot_pool_field),
            weight_field: Some(text(&raw.slot_pool_weight_field)).filter(|field| !field.is_empty()),
            value_param: text(&raw.slot_value_param),
        }
    }
}

impl RawSpEffect {
    fn known(self) -> Option<SpEffectGive> {
        let give = SpEffectGive {
            param: self.param.as_str().to_owned(),
            function: place(&self.func_aob, &self.func_aob_relative_offset, &self.func_offset),
            manager: place(&self.chr_manager_aob, &self.chr_manager_aob_relative_offset, &self.chr_manager_offset),
            player_path: path(&self.player_path),
            flag: hex(&self.flag).unwrap_or_default(),
            xmm2: self.xmm2.as_str().trim().parse().ok(),
        };
        (!give.param.is_empty() && give.function.is_known() && give.manager.is_known()).then_some(give)
    }
}
