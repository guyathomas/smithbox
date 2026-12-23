//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 3, names Utf16 as_is,
    kind |r| u32 at 12;
    label |v| format!("{} : {}", v.kind().name, v.name);

    /// An interactive or dynamic feature of the map.
    pub struct Event as "SoulsFormats.MSB3+Event" {
        /// The name of this event.
        name "Name": String = String::from("Event: Treasure"),
        event_id "EventID": i32 = -1,
        /// The name of a part the event is attached to.
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part")]: Option<String> = None,
        part_index "PartIndex": i32 = 0,
        /// The name of a region the event is attached to.
        point_name "PointName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Region")]: Option<String> = None,
        point_index "PointIndex": i32 = 0,
        /// Used to identify the event in event scripts.
        entity_id "EntityID": i32 = -1,
    }

    pub enum EventData {
        /// A pickuppable item.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// A continuous enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
        /// spawn region and revived, one at a time within a batch.
        Generator(Generator) = 5, "Generators", "Event: Generator";
        /// Controls usable objects like levers.
        ObjAct(ObjAct) = 7, "ObjActs", "Event: ObjAct";
        /// Moves all of the map pieces when cutscenes are played.
        MapOffset(MapOffset) = 9, "MapOffsets", "Event: MapOffset";
        /// A fake multiplayer interaction where the player goes to an NPC's world.
        PseudoMultiplayer(PseudoMultiplayer) = 12, "PseudoMultiplayers", "Event: PseudoMultiplayer";
        /// A simple list of points defining a path for enemies to take.
        PatrolInfo(PatrolInfo) = 14, "PatrolInfo", "Event: PatrolInfo";
        PlatoonInfo(PlatoonInfo) = 15, "PlatoonInfo", "Event: PlatoonInfo";
        /// Unknown. Only appears once in one unused MSB so it's hard to draw too many conclusions from it.
        Other(Other) = 4294967295, "Others", "Event: Other";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), id(i32), consts(i32: 0), offset(base_data), offset(type_data),
        at(name) {
            raw_name(utf16), align(8),
        },
        at(base_data) {
            shown_refs(i32, Parts, part_name, part_index), shown_refs(i32, Regions, point_name, point_index),
            fields(entity_id), consts(i32: 0),
        },
        at(type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A pickuppable item.
    pub struct Treasure as "SoulsFormats.MSB3+Event+Treasure" {
        /// The part the pickup is placed at, such as an item corpse or chest (an Object in retail).
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part")]:
            Option<String> = None,
        /// First item lot given by this treasure.
        item_lot1 "ItemLot1": i32 = -1,
        /// Second item lot given by this treasure; rarely used.
        item_lot2 "ItemLot2": i32 = -1,
        /// Unknown; -1 on every retail treasure.
        unk_t18 "UnkT18": i32 = -1,
        /// If not -1, an ActionButtonParam row for the pickup prompt; -1 on every retail treasure.
        action_button_id "ActionButtonID": i32 = -1,
        /// Player animation when taking this treasure: 60070 for loose items and 60090 for chests in retail.
        pickup_anim_id "PickupAnimID": i32 = 60070,
        /// The item is inside a chest; such a treasure can't be taken until the chest is opened.
        in_chest "InChest": bool = false,
        /// The pickup starts hidden and can't be taken until enabled; one retail treasure uses it.
        start_disabled "StartDisabled": bool = false,
    }
}

layout! {
    Treasure in Section {
        type_data {
            consts(i32: 0, 0), refs(i32, Parts, treasure_part_name), consts(i32: 0),
            fields(item_lot1, item_lot2, unk_t18), consts(i32: -1, -1, -1, -1, -1, -1, -1),
            fields(action_button_id, pickup_anim_id, in_chest, start_disabled), consts(u8: 0, 0),
            consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// A continuous enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
    /// spawn region and revived, one at a time within a batch.
    pub struct Generator as "SoulsFormats.MSB3+Event+Generator" {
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
        /// Regions the parts spawn at, used in turn; a region with one of the generator's live parts inside is
        /// skipped.
        spawn_point_names "SpawnPointNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSB3+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        /// The enemy parts the generator spawns and revives. Held-back parts go first, then the dead part farthest
        /// from the player.
        spawn_part_names "SpawnPartNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part")]:
            [Option<String>; 32] = [const { None }; 32],
        /// How many of the listed parts stay where they are placed when the map loads; the rest are held back until
        /// the generator spawns them.
        initial_spawn_count "InitialSpawnCount": u8 = 0,
        /// Shortest delay in seconds between two spawns of one batch (the first spawn is immediate).
        min_spawn_delay "MinSpawnDelay": f32 = 0.0,
        /// Longest delay in seconds between two spawns of one batch.
        max_spawn_delay "MaxSpawnDelay": f32 = 0.0,
    }
}

layout! {
    Generator in Section {
        type_data {
            fields(max_num, gen_type, limit_num, min_gen_num, max_gen_num, min_interval, max_interval,
                initial_spawn_count),
            consts(u8: 0, 0, 0), fields(min_spawn_delay, max_spawn_delay), consts(i32: 0, 0, 0, 0, 0),
            refs(i32, Regions, spawn_point_names), consts(i32: 0, 0, 0, 0), refs(i32, Parts, spawn_part_names),
            consts(i32: 0, 0, 0, 0, 0, 0, 0, 0),
        }
    }
}

structs! {
    /// Controls usable objects like levers.
    pub struct ObjAct as "SoulsFormats.MSB3+Event+ObjAct" {
        obj_act_entity_id "ObjActEntityID" [MSBEntityReference]: i32 = -1,
        /// The object which is being interacted with.
        obj_act_part_name "ObjActPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part")]:
            Option<String> = None,
        obj_act_part_index "ObjActPartIndex": i32 = 0,
        /// ID in ObjActParam that configures this ObjAct.
        obj_act_param_id "ObjActParamID": i32 = 0,
        obj_act_state_type "ObjActStateType": u8 = 0,
        event_flag_id "EventFlagID": i32 = 0,
    }
}

layout! {
    ObjAct in Section {
        type_data {
            fields(obj_act_entity_id), shown_refs(i32, Parts, obj_act_part_name, obj_act_part_index),
            fields(obj_act_param_id, obj_act_state_type), consts(u8: 0, 0, 0), fields(event_flag_id),
            consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// Moves all of the map pieces when cutscenes are played.
    pub struct MapOffset as "SoulsFormats.MSB3+Event+MapOffset" {
        /// Position of the map offset.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the map offset.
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
    /// A fake multiplayer interaction where the player goes to an NPC's world.
    pub struct PseudoMultiplayer as "SoulsFormats.MSB3+Event+PseudoMultiplayer" {
        /// The NPC whose world you're entering.
        host_entity_id "HostEntityID" [MSBEntityReference]: i32 = -1,
        /// Event flag set while the player is within a pseudo world. Unset when the player leaves.
        event_flag_id "EventFlagID": i32 = -1,
        /// ID of a goods item that is used to trigger the event.
        activate_goods_id "ActivateGoodsID": i32 = -1,
        /// Ceremony Param ID to use.
        ceremony_param_id "CeremonyParamID": i32 = -1,
        /// Region player will spawn at in pseudo world.
        spawn_region_entity_id "SpawnRegionEntityID": i32 = -1,
        /// Player type to use while in pseudo world.
        player_chr_type "PlayerChrType": u8 = 0,
        /// Determines which set of FMG entries to use in pseudo world.
        message_set_type "MessageSetType": u8 = 0,
        /// ID of FMG entry to display when trying to join pseudo world.
        join_message_text_id "JoinMessageTextID": i32 = 0,
        /// Lost by the C#, which always writes 0.
        ignored1 "Ignored1" (hidden): u8 = 0,
        /// Lost by the C#, which always writes 0.
        ignored2 "Ignored2" (hidden): u8 = 0,
    }
}

layout! {
    PseudoMultiplayer in Section {
        type_data {
            fields(host_entity_id, event_flag_id, activate_goods_id, ceremony_param_id, spawn_region_entity_id,
                player_chr_type, message_set_type, ignored1, ignored2, join_message_text_id),
            consts(i32: 0),
        }
    }
}

structs! {
    /// A simple list of points defining a path for enemies to take.
    pub struct PatrolInfo as "SoulsFormats.MSB3+Event+PatrolInfo" {
        /// Unknown; probably some kind of route type.
        patrol_type "PatrolType": i32 = 0,
        /// List of points in the route.
        walk_point_names "WalkPointNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSB3+Region")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    PatrolInfo in Section {
        type_data {
            one_of(i32, patrol_type, [0, 1, 2, 5]), consts(i32: 0, 0, 0), refs(i16, Regions, walk_point_names),
        }
    }
}

structs! {
    pub struct PlatoonInfo as "SoulsFormats.MSB3+Event+PlatoonInfo" {
        platoon_id_script_activate "PlatoonIDScriptActivate": i32 = 0,
        state "State": i32 = 0,
        group_parts_names "GroupPartsNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    PlatoonInfo in Section {
        type_data {
            fields(platoon_id_script_activate, state), consts(i32: 0, 0), refs(i32, Parts, group_parts_names),
        }
    }
}

structs! {
    /// Unknown. Only appears once in one unused MSB so it's hard to draw too many conclusions from it.
    pub struct Other as "SoulsFormats.MSB3+Event+Other" {
        /// Unknown; possibly a sound type.
        unk_t00 "UnkT00": i32 = 0,
        /// Unknown; possibly a sound ID.
        unk_t04 "UnkT04": i32 = 0,
    }
}

layout! {
    Other in Section {
        type_data {
            fields(unk_t00, unk_t04), pattern(0x40, 0xFF),
        }
    }
}
