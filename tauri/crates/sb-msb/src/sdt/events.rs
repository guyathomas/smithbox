//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 35, names Utf16 as_is,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// A dynamic or interactive system.
    pub struct Event as "SoulsFormats.MSBS+Event" {
        event_id "EventID": i32 = -1,
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]: Option<String> = None,
        part_index "PartIndex": i32 = 0,
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Region")]: Option<String> = None,
        region_index "RegionIndex": i32 = 0,
        /// Identifies the Event in event scripts.
        entity_id "EntityID": i32 = -1,
        /// The name of this entry.
        name "Name": String = String::from("Event: Treasure"),
    }

    pub enum EventData {
        /// An item pickup in the open or inside a container.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// An enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a spawn
        /// region and revived, one at a time within a batch.
        Generator(Generator) = 5, "Generators", "Event: Generator";
        /// An interactive object.
        ObjAct(ObjAct) = 7, "ObjActs", "Event: ObjAct";
        /// Shifts the entire map; already accounted for in MSB coordinates.
        MapOffset(MapOffset) = 9, "MapOffsets", "Event: MapOffset";
        PatrolInfo(PatrolInfo) = 14, "PatrolInfo", "Event: PatrolInfo";
        PlatoonInfo(PlatoonInfo) = 15, "PlatoonInfo", "Event: PlatoonInfo";
        /// A resource item placed in the map; uses the base Event's region for positioning.
        ResourceItemInfo(ResourceItemInfo) = 17, "ResourceItemInfo", "Event: ResourceItemInfo";
        /// Sets the grass lod parameters for the map.
        GrassLodParam(GrassLodParam) = 18, "GrassLodParams", "Event: GrassLodParam";
        SkitInfo(SkitInfo) = 20, "SkitInfo", "Event: SkitInfo";
        /// Associates enemies. Note: bRestrictSamePlacementGroup in AISoundParam makes sounds spawned by enemies in a
        /// PlacementGroup only heard by other enemies in the same group.
        PlacementGroup(PlacementGroup) = 21, "PlacementGroups", "Event: PlacementGroup";
        PartsGroup(NoData) = 22, "PartsGroups", "Event: PartsGroup";
        Talk(Talk) = 23, "Talks", "Event: Talk";
        /// Specifies a collision to which an autodrawgroup filming point belongs, whatever that means.
        AutoDrawGroupCollision(AutoDrawGroupCollision) = 24, "AutoDrawGroupCollisions",
            "Event: AutoDrawGroupCollision";
        Other(NoData) = 4294967295, "Others", "Event: Other";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), id(i32), consts(i32: 0), offset(base_data),
        offset(type_data: type_data),
        at(name) {
            raw_name(utf16), align(8),
        },
        at(base_data) {
            shown_refs(i32, Parts, part_name, part_index), shown_refs(i32, Regions, region_name, region_index),
            fields(entity_id), consts(i32: 0),
        },
        at(type_data: type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// An item pickup in the open or inside a container.
    pub struct Treasure as "SoulsFormats.MSBS+Event+Treasure" {
        /// The part the pickup is placed at, such as an item corpse or chest (an Object in retail).
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]:
            Option<String> = None,
        /// The ItemLotParam row to be given.
        item_lot_id "ItemLotID": i32 = -1,
        /// If not -1, an ActionButtonParam row for the pickup prompt (4210 on most that set it in retail).
        action_button_id "ActionButtonID" [MSBParamReference(ParamName = "ActionButtonParam")]: i32 = -1,
        /// Player animation when taking this treasure; -1 (the default) on every retail treasure.
        pickup_anim_id "PickupAnimID": i32 = -1,
        /// The item is inside a chest.
        in_chest "InChest": bool = false,
        /// The pickup starts hidden and can't be taken until enabled.
        start_disabled "StartDisabled": bool = false,
    }
}

layout! {
    Treasure in Section {
        type_data {
            consts(i32: 0, 0), refs(i32, Parts, treasure_part_name), consts(i32: 0), fields(item_lot_id),
            pattern(0x24, 0xFF), fields(action_button_id, pickup_anim_id, in_chest, start_disabled), consts(i16: 0),
            consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// An enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a spawn region
    /// and revived, one at a time within a batch.
    pub struct Generator as "SoulsFormats.MSBS+Event+Generator" {
        /// Most of the generator's parts that may be alive at once.
        max_num "MaxNum": u8 = 1,
        /// 2 = starts disabled until EMEVD (De)activate Generator enables it; 3 = spawns only when EMEVD Start Enemy
        /// Generator runs; any other value spawns on its own.
        gen_type "GenType": i8 = 0,
        /// Total spawns over the generator's life (the initial parts don't count); negative = unlimited.
        limit_num "LimitNum": i16 = -1,
        /// Fewest parts spawned per batch; clamped to MaxNum minus the parts alive.
        min_gen_num "MinGenNum": i16 = 1,
        /// Most parts spawned per batch (inclusive).
        max_gen_num "MaxGenNum": i16 = 1,
        /// Shortest wait in seconds before a batch, rolled again after each batch.
        min_interval "MinInterval": f32 = 0.0,
        /// Longest wait in seconds before a batch.
        max_interval "MaxInterval": f32 = 0.0,
        /// How many of the listed parts stay where they are placed when the map loads; the rest are held back until
        /// the generator spawns them.
        initial_spawn_count "InitialSpawnCount": u8 = 0,
        /// Shortest delay in seconds between two spawns of one batch (the first spawn is immediate).
        min_spawn_delay "MinSpawnDelay": f32 = 0.0,
        /// Longest delay in seconds between two spawns of one batch.
        max_spawn_delay "MaxSpawnDelay": f32 = 0.0,
        /// Regions the parts spawn at, used in turn; a region with one of the generator's live parts inside is
        /// skipped.
        spawn_region_names "SpawnRegionNames" (private_set)
            [MSBReference(ReferenceType = "SoulsFormats.MSBS+Region")]: [Option<String>; 8] = [const { None }; 8],
        /// The enemy parts the generator spawns and revives. Held-back parts go first, then the dead part farthest
        /// from the player.
        spawn_part_names "SpawnPartNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    Generator in Section {
        type_data {
            fields(max_num, gen_type, limit_num, min_gen_num, max_gen_num, min_interval, max_interval,
                initial_spawn_count),
            consts(u8: 0, 0, 0), fields(min_spawn_delay, max_spawn_delay), pattern(0x14, 0x00),
            refs(i32, Regions, spawn_region_names), pattern(0x10, 0x00), refs(i32, Parts, spawn_part_names),
            pattern(0x20, 0x00),
        }
    }
}

structs! {
    /// An interactive object.
    pub struct ObjAct as "SoulsFormats.MSBS+Event+ObjAct" {
        /// Unknown why objacts need an extra entity ID.
        obj_act_entity_id "ObjActEntityID": i32 = -1,
        /// The part to be interacted with.
        obj_act_part_name "ObjActPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]:
            Option<String> = None,
        obj_act_part_index "ObjActPartIndex": i32 = 0,
        /// A row in ObjActParam.
        obj_act_id "ObjActID": i32 = -1,
        state_type "StateType": u8 = 0,
        event_flag_id "EventFlagID": i32 = -1,
    }
}

layout! {
    ObjAct in Section {
        type_data {
            fields(obj_act_entity_id), shown_refs(i32, Parts, obj_act_part_name, obj_act_part_index),
            fields(obj_act_id, state_type), consts(u8: 0), consts(i16: 0), fields(event_flag_id),
            consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// Shifts the entire map; already accounted for in MSB coordinates.
    pub struct MapOffset as "SoulsFormats.MSBS+Event+MapOffset" {
        /// How much to shift by.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Unknown, but looks like rotation.
        rotation_y "RotationY": f32 = 0.0,
    }
}

layout! {
    MapOffset in Section {
        type_data {
            fields(position, rotation_y),
        }
    }
}

structs! {
    pub struct PatrolInfo as "SoulsFormats.MSBS+Event+PatrolInfo" {
        /// Determines patrol behavior. 0 = return to first region on loop, 1 = go through list backwards on loop,
        /// etc.
        patrol_type "PatrolType": i32 = 0,
        walk_region_names "WalkRegionNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBS+Region")]:
            [Option<String>; 32] = [const { None }; 32],
        wr_entries "WREntries": [WREntry; 5] = Default::default(),
    }
}

layout! {
    PatrolInfo in Section {
        type_data {
            fields(patrol_type), consts(i32: 0, 0, 0), refs(i16, Regions, walk_region_names), nested(wr_entries),
            pattern(0x14, 0x00),
        }
    }
}

structs! {
    pub struct WREntry as "SoulsFormats.MSBS+Event+PatrolInfo+WREntry" {
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Region")]: Option<String> = None,
        /// ID of animation to play when arriving at destination region.
        arrival_anim_id "ArrivalAnimID": i32 = 0,
        /// Time in seconds to wait (after animation finishes) after arriving at destination region.
        arrival_wait_time "ArrivalWaitTime": i32 = 0,
    }
}

layout! {
    WREntry {
        refs(i16, Regions, region_name), consts(i16: 0), fields(arrival_anim_id, arrival_wait_time),
    }
}

structs! {
    pub struct PlatoonInfo as "SoulsFormats.MSBS+Event+PlatoonInfo" {
        platoon_id_script_active "PlatoonIDScriptActive": i32 = 0,
        state "State": i32 = 0,
        group_part_names "GroupPartNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    PlatoonInfo in Section {
        type_data {
            fields(platoon_id_script_active, state), consts(i32: 0, 0), refs(i32, Parts, group_part_names),
        }
    }
}

structs! {
    /// A resource item placed in the map; uses the base Event's region for positioning.
    pub struct ResourceItemInfo as "SoulsFormats.MSBS+Event+ResourceItemInfo" {
        /// ID of a row in ResourceItemLotParam that determines the resource(s) to give.
        resource_item_lot_param_id "ResourceItemLotParamID": i32 = 0,
    }
}

layout! {
    ResourceItemInfo in Section {
        type_data {
            fields(resource_item_lot_param_id), pattern(0x1C, 0x00),
        }
    }
}

structs! {
    /// Sets the grass lod parameters for the map.
    pub struct GrassLodParam as "SoulsFormats.MSBS+Event+GrassLodParam" {
        /// ID of a row in GrassLodRangeParam.
        grass_lod_range_param_id "GrassLodRangeParamID": i32 = 0,
    }
}

layout! {
    GrassLodParam in Section {
        type_data {
            fields(grass_lod_range_param_id), pattern(0x1C, 0x00),
        }
    }
}

structs! {
    pub struct SkitInfo as "SoulsFormats.MSBS+Event+SkitInfo" {
        unk_t00 "UnkT00": i32 = 0,
        unk_t04 "UnkT04": u8 = 0,
        unk_t05 "UnkT05": u8 = 0,
        unk_t06 "UnkT06": u8 = 0,
        unk_t07 "UnkT07": u8 = 0,
    }
}

layout! {
    SkitInfo in Section {
        type_data {
            fields(unk_t00, unk_t04, unk_t05, unk_t06, unk_t07), pattern(0x18, 0x00),
        }
    }
}

structs! {
    /// Associates enemies. Note: bRestrictSamePlacementGroup in AISoundParam makes sounds spawned by enemies in a
    /// PlacementGroup only heard by other enemies in the same group.
    pub struct PlacementGroup as "SoulsFormats.MSBS+Event+PlacementGroup" {
        placement_group_enemy_names "PlacementGroupEnemyNames" (private_set)
            [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+EnemyBase")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    PlacementGroup in Section {
        type_data {
            refs(i32, Parts, placement_group_enemy_names),
        }
    }
}

structs! {
    pub struct Talk as "SoulsFormats.MSBS+Event+Talk" {
        unk_t00 "UnkT00": i32 = 0,
        enemy_names "EnemyNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+EnemyBase")]:
            [Option<String>; 8] = [const { None }; 8],
        /// IDs of talk ESDs.
        talk_ids "TalkIDs" (private_set): [i32; 8] = [0; 8],
        unk_t44 "UnkT44": i16 = 0,
        unk_t46 "UnkT46": i16 = 0,
        unk_t48 "UnkT48": i32 = 0,
    }
}

layout! {
    Talk in Section {
        type_data {
            fields(unk_t00), refs(i32, Parts.Enemy, enemy_names), fields(talk_ids, unk_t44, unk_t46, unk_t48),
            pattern(0x34, 0x00),
        }
    }
}

structs! {
    /// Specifies a collision to which an autodrawgroup filming point belongs, whatever that means.
    pub struct AutoDrawGroupCollision as "SoulsFormats.MSBS+Event+AutoDrawGroupCollision" {
        /// Name of the filming point for the autodrawgroup capture, probably.
        auto_draw_group_point_name "AutoDrawGroupPointName"
            [MSBReference(ReferenceType = "SoulsFormats.MSBS+Region")]: Option<String> = None,
        auto_draw_group_point_index "AutoDrawGroupPointIndex": i32 = 0,
        /// The collision that the filming point belongs to, presumably.
        owning_collision_name "OwningCollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision")]: Option<String> = None,
        owning_collision_index "OwningCollisionIndex": i32 = 0,
    }
}

layout! {
    AutoDrawGroupCollision in Section {
        type_data {
            shown_refs(i32, Regions.AutoDrawGroupPoint, auto_draw_group_point_name, auto_draw_group_point_index),
            shown_refs(i32, Parts.Collision, owning_collision_name, owning_collision_index), pattern(0x18, 0x00),
        }
    }
}
