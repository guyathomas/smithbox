//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 52, names Utf16 unique,
    kind |r| i32 at 12;
    label |v| format!("EVENT: {} - {}", v.kind().name, v.name);

    /// Common data for all dynamic events.
    pub struct Event as "SoulsFormats.MSB_AC6+Event" {
        name "Name": String = String::from("Event: Treasure"),
        event_id "EventID": i32 = -1,
        type_index "TypeIndex": i32 = 0,
        /// A region referenced by the event. Not seen read by armoredcore6.exe; set on 6 retail patrol routes.
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            Option<String> = None,
        entity_id "EntityID": i32 = -1,
        part_name "PartName" (hidden) [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
            Option<String> = None,
        /// Which blocks the file lacked, as `Entry::missing_blocks` says.
        missing_blocks "MissingBlocks" (hidden): i64 = 0,
    }

    pub enum EventData {
        /// A pick-uppable item.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// A repeating enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
        /// spawn region and revived, one at a time within a batch (same step machine as ER).
        Generator(Generator) = 5, "Generators", "Event: Generator";
        /// The origin of the map, already accounted for in MSB positions.
        MapOffset(MapOffset) = 9, "MapOffsets", "Event: MapOffset";
        PlatoonInfo(PlatoonInfo) = 15, "PlatoonInfo", "Event: PlatoonInfo";
        PatrolRoute(PatrolRoute) = 20, "PatrolRoutes", "Event: PatrolRoute";
        /// A scripted map gimmick, such as a catapult or elevator, run by a talk script.
        MapGimmick(MapGimmick) = 24, "MapGimmicks", "Event: MapGimmick";
        Other(Other) = -1, "Others", "Event: Other";
    }
}

layout! {
    Event {
        offset(name: any), fields(event_id), kind(i32), fields(type_index), consts(i32: 0), offset(common: any),
        offset(type_data: type_data or missing),
        at(name) {
            name(utf16), align(8),
        },
        at(common) {
            refs(i32, Parts, part_name), refs(i32, Regions, region_name), fields(entity_id), consts(i8: -1),
            consts(u8: 0, 0, 0),
        },
        at(type_data: type_data or missing) {
            section(type_data),
        },
    }
}

structs! {
    /// A pick-uppable item.
    pub struct Treasure as "SoulsFormats.MSB_AC6+Event+Treasure" {
        /// The part the pickup is placed at (an Asset or DummyAsset in retail).
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
            Option<String> = None,
        /// The ItemLotParam row given by the treasure.
        item_lot_id "ItemLotID": i32 = -1,
        /// An ActionButtonParam row for the pickup prompt (retail values are ActionButtonParam rows, or 0).
        action_button_id "ActionButtonID": i32 = -1,
        /// Pickup animation; 100 on every retail treasure.
        pickup_anim_id "PickupAnimID": i32 = 100,
        /// The item is inside a container.
        in_chest "InChest": bool = false,
        /// The pickup starts hidden and can't be taken until enabled.
        start_disabled "StartDisabled": bool = false,
    }
}

layout! {
    Treasure in Section {
        type_data {
            consts(i32: 0, 0), refs(i32, Parts, treasure_part_name), consts(i32: 0), fields(item_lot_id),
            consts(i32: 0, 0, 0, 0, 0, 0, 0, 0, 0),
            fields(action_button_id, pickup_anim_id, in_chest, start_disabled), consts(i16: 0), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// A repeating enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
    /// spawn region and revived, one at a time within a batch (same step machine as ER).
    pub struct Generator as "SoulsFormats.MSB_AC6+Event+Generator" {
        /// Most of the generator's parts that may be alive at once.
        max_num "MaxNum": u8 = 1,
        /// 2 = starts disabled until EMEVD Set Generator State enables it; 3 = spawns only when EMEVD Invoke Enemy
        /// Generator runs; any other value spawns on its own.
        gen_type "GenType": u8 = 0,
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
            [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]: [Option<String>; 8] = [const { None }; 8],
        /// The enemy parts the generator spawns and revives. Held-back parts go first, then the dead part farthest
        /// from the player.
        spawn_part_names "SpawnPartNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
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
    /// The origin of the map, already accounted for in MSB positions.
    pub struct MapOffset as "SoulsFormats.MSB_AC6+Event+MapOffset" {
        /// Position of the map.
        translation "Translation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the map.
        rotation "Rotation": f32 = 0.0,
    }
}

layout! {
    MapOffset in Section {
        type_data {
            fields(translation, rotation),
        }
    }
}

structs! {
    pub struct PlatoonInfo as "SoulsFormats.MSB_AC6+Event+PlatoonInfo" {
        platoon_script_id "PlatoonScriptID": i32 = 0,
        /// The initial reflect state of the platoon, as MSBE.Event.PlatoonInfo.State; AI scripts change it with the
        /// platoon Lua function SetReflectState. On for 13 retail platoons.
        state "State": bool = false,
        group_parts_names "GroupPartsNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
            [Option<String>; 32] = [const { None }; 32],
        platoon_info_unk_t05 "PlatoonInfo_UnkT05" (hidden): bool = false,
    }
}

layout! {
    PlatoonInfo in Section {
        type_data {
            fields(platoon_script_id, state, platoon_info_unk_t05), consts(i16: 0), consts(i32: 0, 0),
            refs(i32, Parts, group_parts_names),
        }
    }
}

structs! {
    pub struct PatrolRoute as "SoulsFormats.MSB_AC6+Event+PatrolRoute" {
        /// How the route is walked (read as a byte); see the meta enum.
        patrol_type "PatrolType": i32 = 0,
        walk_region_names "WalkRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            [Option<String>; 24] = [const { None }; 24],
        patrol_route_unk08 "PatrolRoute_Unk08" (hidden): i32 = 0,
        patrol_route_unk0c "PatrolRoute_Unk0C" (hidden): i32 = 0,
    }
}

layout! {
    PatrolRoute in Section {
        type_data {
            fields(patrol_type), consts(i32: -1), fields(patrol_route_unk08, patrol_route_unk0c),
            refs(i16, Regions, walk_region_names),
        }
    }
}

structs! {
    /// A scripted map gimmick, such as a catapult or elevator, run by a talk script.
    pub struct MapGimmick as "SoulsFormats.MSB_AC6+Event+MapGimmick" {
        /// MapGimmickParam row. Its gimmickType picks the talk script: gimmickType AABB loads
        /// script/talk/m02_AA_BB_00.talkesdbnd.
        map_gimmick_param_id "MapGimmickParamID": i32 = 0,
        /// The gimmick's main point (ESD point slot 1). On the retail catapults, the point where the launch starts.
        start_point_name "StartPointName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            Option<String> = None,
        /// The part that runs the gimmick's talk script; the script is loaded only when this is set.
        controller_part_name "ControllerPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
            Option<String> = None,
        /// Parts that belong to the gimmick (the launcher assets and controller on the retail catapult).
        part_names "PartNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
            [Option<String>; 16] = [const { None }; 16],
        /// Points used by the gimmick, in order (ESD point slots 0x23 + i). On the retail catapults, the flight path,
        /// ending in the landing area.
        route_point_names "RoutePointNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            [Option<String>; 16] = [const { None }; 16],
    }
}

layout! {
    MapGimmick in Section {
        type_data {
            fields(map_gimmick_param_id), refs(i16, Regions, start_point_name),
            refs(i16, Parts, controller_part_name, part_names), refs(i16, Regions, route_point_names),
        }
    }
}

structs! {
    pub struct Other as "SoulsFormats.MSB_AC6+Event+Other" {
    }
}

layout! {
    Other in Section {
    }
}
