//! Finds the event flags in the memory of a game, and reads its tables into a layout (`EventFlagMonitor.cs`, "Resolve and
//! layouts").

use std::collections::{BTreeSet, HashMap};

use sb_contract::Result;

use super::layout::{BitOrder, EventFlagLayout};
use crate::game_link::{Field, Game, GameLinkOffsets, OffsetGroups};

/// A node of the tree of ER, NR and AC6, a `std::map`: left, parent, right, whether it is the end, and what it holds.
const NODE_LEFT: usize = 0x0;
const NODE_PARENT: u64 = 0x8;
const NODE_RIGHT: usize = 0x10;
const NODE_IS_END: usize = 0x19;
const NODE_KEY: usize = 0x20;
const NODE_TYPE: usize = 0x28;
const NODE_VALUE: usize = 0x30;
const NODE_SIZE: usize = 0x38;

/// Ten groups, each with a pointer to its categories and their number. A category has ten records, each with a pointer to
/// 1000 flags and their size. The same in DS1R, DS3 and SDT.
const GROUPS: usize = 10;
const GROUP_STRIDE: usize = 0x18;
const GROUP_COUNT: usize = 0x8;
const CATEGORY_STRIDE: usize = 0xA8;
const RECORD_STRIDE: usize = 0x10;
const RECORD_SIZE: usize = 0x8;

/// The areas of the world and their blocks, each with its map and its category.
const WORLD_COUNT: u64 = 0x8;
const WORLD_AREAS: u64 = 0x10;
const AREA_BLOCK_COUNT: usize = 0x20;
const AREA_BLOCKS: usize = 0x28;
const BLOCK_MAP: usize = 0x8;
const BLOCK_CATEGORY: usize = 0x20;

/// A node of the lists of DS2S: a pointer to the flags, their size, the number of the block, and the next node.
const HASH_DATA: usize = 0x0;
const HASH_SIZE: usize = 0x8;
const HASH_KEY: usize = 0xC;
const HASH_NEXT: usize = 0x10;
const HASH_NODE: usize = 0x18;

/// Where a game has its flags, for as long as the link is attached to it.
#[derive(Debug, Clone)]
pub(super) struct Tables {
    kind: Kind,
    global: u64,
    /// To follow from the global to the manager (DS2S).
    path: Vec<u64>,
    always_on: Option<i64>,
    always_off: Option<i64>,
}

#[derive(Debug, Clone)]
enum Kind {
    /// ER, NR and AC6.
    VirtualMemory(Header),
    /// DS1R, DS3 and SDT.
    Sprj { groups: usize, ready: usize, field_area: u64, world: u64, area_stride: usize, block_stride: usize },
    /// DS2S.
    Hashed { buckets: u64, count: usize },
}

#[derive(Debug, Clone, Copy)]
struct Header {
    buffer: usize,
    slots: usize,
    block_bytes: usize,
    block_flags: usize,
    tree: usize,
    mode: Option<usize>,
}

/// Why there are no flags to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoFlags {
    NoCharacter,
    /// The game is still starting.
    NoManager,
    /// The slots, bytes and flags of a block that it has.
    Mismatch(i32, i32, i32),
}

/// What a layout was made from. While the game still has the same, the layout is right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Identity(Vec<u8>);

/// What the game's tables say.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub layout: EventFlagLayout,
    /// Chunks that nobody can say which flags are in.
    pub skipped: u32,
}

fn number<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    // Every table is read whole before
    bytes[at..at + N].try_into().expect("so many bytes")
}

fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(number(bytes, at))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(number(bytes, at))
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(number(bytes, at))
}

fn hex(field: &Field) -> Option<usize> {
    field.hex().and_then(|offset| offset.try_into().ok())
}

impl Tables {
    /// Looks for them with the offsets of each version, the game's own first.
    pub fn find(game: &Game, offsets: &OffsetGroups<GameLinkOffsets>) -> Result<Option<Self>> {
        for group in offsets.for_version(game.version()) {
            if let Some(found) = Self::find_with(game, group)? {
                let at = found.global - game.module().base;
                tracing::info!(
                    "[Event Flags] {} flags: manager global at module + 0x{at:X} (offsets group {}, exe {}).",
                    group.event_flag_layout.as_str(),
                    group.exe_version.as_str(),
                    game.version(),
                );
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    fn find_with(game: &Game, group: &GameLinkOffsets) -> Result<Option<Self>> {
        let Some(kind) = Kind::of(group) else { return Ok(None) };
        let path = group.event_flag_man_path.as_str().split('/').filter(|step| !step.trim().is_empty());
        let Some(path) = path.map(|step| hex(&step.into()).map(|step| step as u64)).collect() else { return Ok(None) };
        let version = group.exe_version.as_str();
        let relative = &group.event_flag_man_relative_offset;
        let Some(global) = find_global(game, &group.event_flag_man_aob, relative, version, "flag manager")? else {
            return Ok(None);
        };
        let mut kind = kind;
        if let Kind::Sprj { field_area, .. } = &mut kind {
            let relative = &group.event_flag_field_area_relative_offset;
            match find_global(game, &group.event_flag_field_area_aob, relative, version, "field area")? {
                Some(found) => *field_area = found,
                None => return Ok(None),
            }
        }
        let flag = |field: &Field| field.as_str().trim().parse::<i64>().ok().filter(|flag| *flag >= 0);
        let (always_on, always_off) = (flag(&group.event_flag_always_on), flag(&group.event_flag_always_off));
        Ok(Some(Self { kind, global, path, always_on, always_off }))
    }

    /// 0 while the game hasn't got it.
    fn manager(&self, game: &Game) -> Result<u64> {
        let mut manager = game.read_pointer(self.global)?;
        for step in &self.path {
            if manager == 0 {
                break;
            }
            manager = game.read_pointer(manager.wrapping_add(*step))?;
        }
        Ok(manager)
    }

    /// Reads the values that the layout depends on. The flags can only be read while there are some.
    pub fn identity(&self, game: &Game) -> Result<Result<Identity, NoFlags>> {
        let manager = self.manager(game)?;
        if manager == 0 {
            // DS2S gets to it through what is only there in a loaded game
            let is_hashed = matches!(self.kind, Kind::Hashed { .. });
            return Ok(Err(if is_hashed { NoFlags::NoCharacter } else { NoFlags::NoManager }));
        }
        let mut identity = manager.to_le_bytes().to_vec();
        match &self.kind {
            Kind::Hashed { buckets, count } => {
                let nodes = hash_nodes(game, manager.wrapping_add(*buckets), *count)?.0;
                if nodes.is_empty() {
                    return Ok(Err(NoFlags::NoCharacter));
                }
                for node in nodes {
                    identity.extend([node.address.to_le_bytes(), node.data.to_le_bytes()].concat());
                    identity.extend([node.size.to_le_bytes(), node.key.to_le_bytes()].concat());
                }
            }
            Kind::VirtualMemory(offsets) => {
                let header = offsets.read(game, manager)?;
                let field = |at| i32_at(&header, at);
                let (slots, bytes, flags) =
                    (field(offsets.slots), field(offsets.block_bytes), field(offsets.block_flags));
                if (bytes, flags) != (125, 1000) || !(0..=1_000_000).contains(&slots) {
                    return Ok(Err(NoFlags::Mismatch(slots, bytes, flags)));
                }
                if u64_at(&header, offsets.buffer) == 0 {
                    return Ok(Err(NoFlags::NoManager));
                }
                identity.extend(&header[offsets.buffer..offsets.buffer + 8]);
                identity.extend(slots.to_le_bytes());
                // The first node and how many there are
                identity.extend(&header[offsets.tree..offsets.tree + 16]);
                identity.extend(offsets.mode.map_or([0; 4], |mode| number(&header, mode)));
            }
            Kind::Sprj { groups, ready, field_area, world, .. } => {
                let table = game.read_pointer(manager.wrapping_add(*groups as u64))?;
                let is_ready = game.read_u8(manager.wrapping_add(*ready as u64))? != 0;
                let areas = match world_info(game, *field_area, *world)? {
                    0 => 0,
                    world => game.read_i32(world.wrapping_add(WORLD_COUNT))?,
                };
                if !is_ready || table == 0 || areas <= 0 {
                    return Ok(Err(NoFlags::NoCharacter));
                }
                identity.extend(table.to_le_bytes());
                identity.extend(areas.to_le_bytes());
                identity.extend(game.read(table, GROUPS * GROUP_STRIDE)?);
            }
        }
        Ok(Ok(Identity(identity)))
    }

    pub fn layout(&self, game: &Game) -> Result<Found> {
        let manager = self.manager(game)?;
        match &self.kind {
            Kind::VirtualMemory(offsets) => tree_layout(game, manager, offsets),
            Kind::Hashed { buckets, count } => hashed_layout(game, manager.wrapping_add(*buckets), *count),
            Kind::Sprj { groups, field_area, world, area_stride, block_stride, .. } => {
                let blocks = world_blocks(game, world_info(game, *field_area, *world)?, *area_stride, *block_stride)?;
                sprj_layout(game, game.read_pointer(manager.wrapping_add(*groups as u64))?, &blocks)
            }
        }
    }

    /// Whether a snapshot is that of a loaded character.
    pub fn has_character(&self, layout: &EventFlagLayout, data: &[u8]) -> bool {
        if self.always_on.is_some() || self.always_off.is_some() {
            return self.always_on.is_none_or(|flag| layout.is_on(data, flag))
                && self.always_off.is_none_or(|flag| !layout.is_on(data, flag));
        }
        // The others said so in their tables already
        !matches!(self.kind, Kind::VirtualMemory(_)) || data.iter().any(|byte| *byte != 0)
    }
}

impl Kind {
    /// None when the offsets are incomplete.
    fn of(group: &GameLinkOffsets) -> Option<Self> {
        let layout = &group.event_flag_layout;
        if layout.is("VirtualMemory") {
            Some(Self::VirtualMemory(Header {
                buffer: hex(&group.event_flag_buffer_offset)?,
                slots: hex(&group.event_flag_slot_count_offset)?,
                block_bytes: hex(&group.event_flag_block_bytes_offset)?,
                block_flags: hex(&group.event_flag_block_flags_offset)?,
                tree: hex(&group.event_flag_tree_offset)?,
                mode: hex(&group.event_flag_layout_mode_offset),
            }))
        } else if layout.is("Sprj") {
            Some(Self::Sprj {
                groups: hex(&group.event_flag_groups_offset)?,
                ready: hex(&group.event_flag_ready_offset)?,
                field_area: 0,
                world: hex(&group.event_flag_world_info_offset)? as u64,
                area_stride: hex(&group.event_flag_world_area_stride).unwrap_or(0x38),
                block_stride: hex(&group.event_flag_world_block_stride)?,
            })
        } else if layout.is("Hashed") {
            let count = hex(&group.event_flag_bucket_count).filter(|count| (1..=4096).contains(count))?;
            Some(Self::Hashed { buckets: hex(&group.event_flag_buckets_offset)? as u64, count })
        } else {
            None
        }
    }
}

impl Header {
    fn read(&self, game: &Game, manager: u64) -> Result<Vec<u8>> {
        let ends = [self.buffer + 8, self.slots + 4, self.block_bytes + 4, self.block_flags + 4, self.tree + 16];
        let end = ends.into_iter().chain(self.mode.map(|mode| mode + 4)).max().unwrap_or_default();
        game.read(manager, end)
    }
}

/// The global that the code loads. Several places are fine when all of them load the same one.
fn find_global(game: &Game, aob: &Field, relative: &Field, version: &str, what: &str) -> Result<Option<u64>> {
    let (Some(pattern), Some(relative)) = (aob.pattern(), relative.relative()) else { return Ok(None) };
    let globals: BTreeSet<_> = game.scan(&pattern)?.iter().filter_map(|place| place.target(relative)).collect();
    if globals.len() != 1 {
        tracing::info!("[Event Flags] Group {version}: the {what} AOB gave {} different globals.", globals.len());
        return Ok(None);
    }
    Ok(globals.first().copied())
}

struct HashNode {
    address: u64,
    data: u64,
    size: i32,
    key: u32,
}

/// Every node of the lists, and how many lists ended at something that is no address.
fn hash_nodes(game: &Game, buckets: u64, count: usize) -> Result<(Vec<HashNode>, u32)> {
    let heads = game.read(buckets, count * 8)?;
    let (mut nodes, mut broken) = (Vec::new(), 0);
    for bucket in 0..count {
        let mut address = u64_at(&heads, bucket * 8);
        // A list that is being changed could go in a circle
        for _ in 0..10_000 {
            if address == 0 {
                break;
            }
            if !(0x1_0001..0x7FFF_FFFF_0000).contains(&address) || !address.is_multiple_of(8) {
                broken += 1;
                break;
            }
            let node = game.read(address, HASH_NODE)?;
            let (size, key) = (i32_at(&node, HASH_SIZE), u32_at(&node, HASH_KEY));
            nodes.push(HashNode { address, data: u64_at(&node, HASH_DATA), size, key });
            address = u64_at(&node, HASH_NEXT);
        }
    }
    Ok((nodes, broken))
}

fn hashed_layout(game: &Game, buckets: u64, count: usize) -> Result<Found> {
    const FLAGS: u32 = 10_000;
    const BYTES: i32 = 1250;
    let (nodes, broken) = hash_nodes(game, buckets, count)?;
    if broken > 0 {
        tracing::info!("[Event Flags] {broken} hash list(s) ended at an address that isn't a pointer.");
    }
    let (good, bad): (Vec<_>, Vec<_>) =
        nodes.into_iter().partition(|node| node.data != 0 && (1..=BYTES).contains(&node.size));
    let chunks = good.iter().map(|node| (i64::from(node.key) * i64::from(FLAGS), node.data, node.size as usize));
    let layout = EventFlagLayout::new(BitOrder::Byte, FLAGS, BYTES as usize, chunks);
    Ok(Found { layout, skipped: bad.len() as u32 })
}

/// Goes through the tree from block to entry: a slot of the buffer (1), or flags that are somewhere else (2).
fn tree_layout(game: &Game, manager: u64, offsets: &Header) -> Result<Found> {
    let header = offsets.read(game, manager)?;
    let (buffer, slots) = (u64_at(&header, offsets.buffer), i32_at(&header, offsets.slots));
    let (head, count) = (u64_at(&header, offsets.tree), u64_at(&header, offsets.tree + 8));
    let (mut chunks, mut skipped) = (Vec::new(), 0);
    if head != 0 && (1..=1_000_000).contains(&count) {
        let mut open: Vec<Vec<u8>> = Vec::new();
        let mut address = game.read_pointer(head.wrapping_add(NODE_PARENT))?;
        let mut visited = 0;
        // The game may be changing it
        while visited <= count + 16 {
            while address != 0 && address != head && open.len() as u64 <= count {
                let node = game.read(address, NODE_SIZE)?;
                if node[NODE_IS_END] != 0 {
                    break;
                }
                address = u64_at(&node, NODE_LEFT);
                open.push(node);
            }
            let Some(node) = open.pop() else { break };
            visited += 1;
            let (first, value) = (i64::from(u32_at(&node, NODE_KEY)) * 1000, u64_at(&node, NODE_VALUE));
            match i32_at(&node, NODE_TYPE) {
                1 if value < slots as u64 => chunks.push((first, buffer + value * 125, 125)),
                2 if value != 0 => chunks.push((first, value, 125)),
                _ => skipped += 1,
            }
            address = u64_at(&node, NODE_RIGHT);
        }
    }
    Ok(Found { layout: EventFlagLayout::new(BitOrder::Byte, 1000, 125, chunks), skipped })
}

/// 0 while there is none.
fn world_info(game: &Game, field_area: u64, offset: u64) -> Result<u64> {
    match game.read_pointer(field_area)? {
        0 => Ok(0),
        area => game.read_pointer(area.wrapping_add(offset)),
    }
}

/// The area and block of the map for each category from 1 on.
fn world_blocks(game: &Game, world: u64, area_stride: usize, block_stride: usize) -> Result<HashMap<i32, (u32, u32)>> {
    let mut found = HashMap::new();
    if world == 0 {
        return Ok(found);
    }
    let count = game.read_i32(world.wrapping_add(WORLD_COUNT))?;
    let areas = game.read_pointer(world.wrapping_add(WORLD_AREAS))?;
    // The fields of the last one have to be in what is read
    let (area_size, block_size) = (area_stride.max(AREA_BLOCKS + 8), block_stride.max(BLOCK_CATEGORY + 4));
    if !(1..1000).contains(&count) || areas == 0 {
        return Ok(found);
    }
    for at in 0..count as u64 {
        let area = game.read(areas.wrapping_add(at * area_stride as u64), area_size)?;
        let (count, blocks) = (i32_at(&area, AREA_BLOCK_COUNT), u64_at(&area, AREA_BLOCKS));
        if !(1..=1000).contains(&count) || blocks == 0 {
            continue;
        }
        for at in 0..count as u64 {
            let block = game.read(blocks.wrapping_add(at * block_stride as u64), block_size)?;
            let (map, category) = (u32_at(&block, BLOCK_MAP), i32_at(&block, BLOCK_CATEGORY));
            if (0..i32::MAX).contains(&category) {
                found.entry(category + 1).or_insert((map >> 24, (map >> 16) & 0xFF));
            }
        }
    }
    Ok(found)
}

/// Flag `g aa b k xxx`: group g, the category of map `maa_0b`, record k. Category 0 is for all maps.
fn sprj_layout(game: &Game, groups: u64, blocks: &HashMap<i32, (u32, u32)>) -> Result<Found> {
    let table = game.read(groups, GROUPS * GROUP_STRIDE)?;
    let (mut chunks, mut skipped) = (Vec::new(), 0);
    for group in 0..GROUPS {
        let at = group * GROUP_STRIDE;
        let (categories, count) = (u64_at(&table, at), i32_at(&table, at + GROUP_COUNT));
        if categories == 0 || !(1..=10_000).contains(&count) {
            continue;
        }
        let records = game.read(categories, count as usize * CATEGORY_STRIDE)?;
        for (category, records) in records.as_chunks::<CATEGORY_STRIDE>().0.iter().enumerate() {
            let place = match category {
                0 => Some((0, 0)),
                _ => blocks.get(&(category as i32)).copied().filter(|(area, block)| *area < 100 && *block < 10),
            };
            for digit in 0..10 {
                let record = digit * RECORD_STRIDE;
                let (data, size) = (u64_at(records, record), u64_at(records, record + RECORD_SIZE) as i64);
                if data == 0 || size < 128 {
                    continue;
                }
                match place {
                    Some((area, block)) => {
                        let first = group as i64 * 10_000_000 + i64::from(area) * 100_000 + i64::from(block) * 10_000;
                        chunks.push((first + digit as i64 * 1000, data, 128));
                    }
                    None => skipped += 1,
                }
            }
        }
    }
    Ok(Found { layout: EventFlagLayout::new(BitOrder::Dword, 1000, 128, chunks), skipped })
}
