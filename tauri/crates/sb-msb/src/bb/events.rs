//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 3, names Utf16 as_is,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// Common data for all dynamic events.
    pub struct Event as "SoulsFormats.MSBB+Event" {
        /// The name of the event.
        name "Name": String = String::from("Event: Sound"),
        /// Unknown, should be unique.
        event_id "EventID": i32 = -1,
        /// Part referenced by the event.
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part")]: Option<String> = None,
        /// Region referenced by the event.
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]: Option<String> = None,
        /// Identifies the event in external files.
        entity_id "EntityID": i32 = -1,
        unk_e0c "UnkE0C": u8 = 0,
        unk_e0d "UnkE0D": u8 = 0,
        unk_e0e "UnkE0E": u8 = 0,
        unk_e0f "UnkE0F": u8 = 0,
    }

    pub enum EventData {
        /// An area-based music or sound effect.
        Sound(Sound) = 1, "Sounds", "Event: Sound";
        /// A fixed particle effect.
        SFX(SFX) = 2, "SFX", "Event: SFX";
        /// A pick-uppable item.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// A repeating enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
        /// spawn point and revived, a batch at a time. Behaviour traced in DS1R and DS3; BB has no spawn delay.
        Generator(Generator) = 5, "Generators", "Event: Generator";
        /// A fixed orange soapstone message.
        Message(Message) = 6, "Messages", "Event: Message";
        /// Represents an interaction with an object.
        ObjAct(ObjAct) = 7, "ObjActs", "Event: ObjAct";
        /// Unknown what this accomplishes beyond just having the region.
        SpawnPoint(SpawnPoint) = 8, "SpawnPoints", "Event: SpawnPoint";
        /// The origin of the map, already accounted for in MSB positions.
        MapOffset(MapOffset) = 9, "MapOffsets", "Event: MapOffset";
        Navmesh(Navmesh) = 10, "Navmeshes", "Event: Navmesh";
        Environment(Environment) = 11, "Environments", "Event: Environment";
        WindSFX(WindSFX) = 13, "WindSFX", "Event: WindSFX";
        /// A simple list of points defining a path for enemies to take.
        PatrolInfo(PatrolInfo) = 14, "PatrolInfo", "Event: PatrolInfo";
        DarkLock(DarkLock) = 15, "DarkLocks", "Event: DarkLock";
        PlatoonInfo(PlatoonInfo) = 16, "PlatoonInfo", "Event: PlatoonInfo";
        MultiSummon(MultiSummon) = 17, "MultiSummons", "Event: MultiSummon";
        Other(NoData) = 4294967295, "Others", "Event: Other";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), id(i32), consts(i32: 0), offset(entity_data),
        offset(type_data: type_data),
        at(name) {
            raw_name(utf16), align(8),
        },
        at(entity_data) {
            refs(i32, Parts, part_name), refs(i32, Regions, region_name),
            fields(entity_id, unk_e0c, unk_e0d, unk_e0e, unk_e0f),
        },
        at(type_data: type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// An area-based music or sound effect.
    pub struct Sound as "SoulsFormats.MSBB+Event+Sound" {
        /// Category of sound.
        sound_type "SoundType": i32 = 0,
        /// ID of the sound file in the FSBs.
        sound_id "SoundID": i32 = 0,
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(sound_type, sound_id),
        }
    }
}

structs! {
    /// A fixed particle effect.
    pub struct SFX as "SoulsFormats.MSBB+Event+SFX" {
        /// ID of the particle effect.
        effect_id "EffectID": i32 = 0,
        /// Stops the effect from playing automatically.
        start_disabled "StartDisabled": bool = false,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id), flag(i32, start_disabled),
        }
    }
}

structs! {
    /// A pick-uppable item.
    pub struct Treasure as "SoulsFormats.MSBB+Event+Treasure" {
        /// The part the pickup is placed at, such as an item corpse or chest (an Object in retail).
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part")]:
            Option<String> = None,
        /// First item lot given by the treasure; set on every retail treasure.
        item_lot1 "ItemLot1": i32 = -1,
        /// Alternative item lot paired with the first; used with SecondaryItemLotFlagID (Chalice Dungeons).
        secondary_item_lot "SecondaryItemLot": i32 = -1,
        /// Second item lot given by the treasure; rarely used.
        item_lot2 "ItemLot2": i32 = -1,
        /// The paired slot after ItemLot2; 0 or -1 in retail.
        unk_t1c "UnkT1C": i32 = -1,
        /// Third item lot given by the treasure; rarely used.
        item_lot3 "ItemLot3": i32 = -1,
        /// The paired slot after ItemLot3; 0 or -1 in retail.
        unk_t24 "UnkT24": i32 = -1,
        /// Fourth item lot given by the treasure; rarely used.
        item_lot4 "ItemLot4": i32 = -1,
        /// The paired slot after ItemLot4; 0 or -1 in retail.
        unk_t2c "UnkT2C": i32 = -1,
        /// Fifth item lot slot, by the layout of the others; 0 or -1 in retail.
        item_lot5 "ItemLot5": i32 = -1,
        /// The paired slot after ItemLot5; 0 or -1 in retail.
        unk_t34 "UnkT34": i32 = -1,
        /// If not -1, an ActionButtonParam row for the pickup prompt; set on chest treasures in retail.
        action_button_id "ActionButtonID": i32 = -1,
        /// Player animation when taking the treasure (same offset as later games); -1 in retail.
        pickup_anim_id "PickupAnimID": i32 = -1,
        /// The item is inside a chest; in retail always paired with StartDisabled.
        in_chest "InChest": bool = false,
        /// The pickup starts hidden and can't be taken until enabled (e.g. by the chest opening).
        start_disabled "StartDisabled": bool = false,
        /// Unknown; 0 to 95 in retail.
        unk_t42 "UnkT42": i16 = 0,
        /// Event flag that selects SecondaryItemLot; -1 for none.
        secondary_item_lot_flag_id "SecondaryItemLotFlagID": i32 = -1,
        /// Unknown; -1, or 0 when SecondaryItemLot is used.
        unk_t48 "UnkT48": i32 = -1,
    }
}

layout! {
    Treasure in Section {
        type_data {
            consts(i32: 0, 0), refs(i32, Parts, treasure_part_name), consts(i32: 0),
            fields(item_lot1, secondary_item_lot, item_lot2, unk_t1c, item_lot3, unk_t24, item_lot4, unk_t2c,
                item_lot5, unk_t34, action_button_id, pickup_anim_id, in_chest, start_disabled, unk_t42,
                secondary_item_lot_flag_id, unk_t48),
            consts(i32: 0),
        }
    }
}

structs! {
    /// A repeating enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
    /// spawn point and revived, a batch at a time. Behaviour traced in DS1R and DS3; BB has no spawn delay.
    pub struct Generator as "SoulsFormats.MSBB+Event+Generator" {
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
        /// Unknown; 1 on every retail generator. Later games have zero padding here.
        unk_t11 "UnkT11": u8 = 1,
        /// Unknown; 1 on every retail generator.
        unk_t12 "UnkT12": u8 = 1,
        /// Unknown; 1 on every retail generator.
        unk_t13 "UnkT13": u8 = 1,
        /// Regions the parts spawn at, used in turn; a region with one of the generator's live parts inside is
        /// skipped.
        spawn_point_names "SpawnPointNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        /// The enemy parts the generator spawns and revives. Held-back parts go first, then the dead part farthest
        /// from the player.
        spawn_part_names "SpawnPartNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    Generator in Section {
        type_data {
            fields(max_num, gen_type, limit_num, min_gen_num, max_gen_num, min_interval, max_interval,
                initial_spawn_count, unk_t11, unk_t12, unk_t13),
            pattern(0x1C, 0x00), refs(i32, Regions, spawn_point_names), refs(i32, Parts, spawn_part_names),
            pattern(0x30, 0x00),
        }
    }
}

structs! {
    /// A fixed orange soapstone message.
    pub struct Message as "SoulsFormats.MSBB+Event+Message" {
        /// FMG text ID to display.
        message_id "MessageID": i16 = 0,
        unk_t02 "UnkT02": i16 = 0,
        /// Whether the Message requires Seek Guidance to see.
        hidden "Hidden": bool = false,
    }
}

layout! {
    Message in Section {
        type_data {
            fields(message_id, unk_t02, hidden), consts(u8: 0), consts(i16: 0),
        }
    }
}

structs! {
    /// Represents an interaction with an object.
    pub struct ObjAct as "SoulsFormats.MSBB+Event+ObjAct" {
        /// Unknown how this differs from the Event EntityID.
        obj_act_entity_id "ObjActEntityID": i32 = -1,
        /// The object that the ObjAct controls.
        obj_act_part_name "ObjActPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part")]:
            Option<String> = None,
        /// ID in ObjActParam that configures the ObjAct.
        obj_act_param_id "ObjActParamID": i32 = -1,
        obj_act_state "ObjActState": u8 = 0,
        /// Unknown, probably enables or disables the ObjAct.
        event_flag_id "EventFlagID": i32 = -1,
    }
}

layout! {
    ObjAct in Section {
        type_data {
            fields(obj_act_entity_id), refs(i32, Parts, obj_act_part_name), fields(obj_act_param_id, obj_act_state),
            consts(u8: 0), consts(i16: 0), fields(event_flag_id), consts(i32: 0),
        }
    }
}

structs! {
    /// Unknown what this accomplishes beyond just having the region.
    pub struct SpawnPoint as "SoulsFormats.MSBB+Event+SpawnPoint" {
        /// Point for the SpawnPoint to spawn at.
        spawn_point_name "SpawnPointName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            Option<String> = None,
    }
}

layout! {
    SpawnPoint in Section {
        type_data {
            refs(i32, Regions, spawn_point_name), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// The origin of the map, already accounted for in MSB positions.
    pub struct MapOffset as "SoulsFormats.MSBB+Event+MapOffset" {
        /// Position of the map.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the map.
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
    pub struct Navmesh as "SoulsFormats.MSBB+Event+Navmesh" {
        navmesh_region_name "NavmeshRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            Option<String> = None,
    }
}

layout! {
    Navmesh in Section {
        type_data {
            refs(i32, Regions, navmesh_region_name), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    pub struct Environment as "SoulsFormats.MSBB+Event+Environment" {
        unk_t00 "UnkT00": i32 = 0,
        unk_t04 "UnkT04": f32 = 0.0,
        unk_t08 "UnkT08": f32 = 0.0,
        unk_t0c "UnkT0C": f32 = 0.0,
        unk_t10 "UnkT10": f32 = 0.0,
        unk_t14 "UnkT14": f32 = 0.0,
    }
}

layout! {
    Environment in Section {
        type_data {
            fields(unk_t00, unk_t04, unk_t08, unk_t0c, unk_t10, unk_t14), consts(i32: 0, 0),
        }
    }
}

structs! {
    pub struct WindSFX as "SoulsFormats.MSBB+Event+WindSFX" {
        /// Particle effect ID to play.
        effect_id "EffectID": i32 = 0,
        /// Presumably the area where the wind takes effect.
        wind_region_name "WindRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            Option<String> = None,
        unk_t08 "UnkT08": f32 = 0.0,
    }
}

layout! {
    WindSFX in Section {
        type_data {
            fields(effect_id), refs(i32, Regions, wind_region_name), fields(unk_t08), consts(i32: 0),
        }
    }
}

structs! {
    /// A simple list of points defining a path for enemies to take.
    pub struct PatrolInfo as "SoulsFormats.MSBB+Event+PatrolInfo" {
        /// Unknown; probably some kind of route type.
        patrol_type "PatrolType": i32 = 0,
        /// List of points in the route.
        walk_point_names "WalkPointNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    PatrolInfo in Section {
        type_data {
            fields(patrol_type), consts(i32: 0, 0, 0), refs(i16, Regions, walk_point_names),
        }
    }
}

structs! {
    pub struct DarkLock as "SoulsFormats.MSBB+Event+DarkLock" {
    }
}

layout! {
    DarkLock in Section {
        type_data {
            consts(i32: 0, 0, 0, 0),
        }
    }
}

structs! {
    pub struct PlatoonInfo as "SoulsFormats.MSBB+Event+PlatoonInfo" {
        platoon_id_script_activate "PlatoonIDScriptActivate": i32 = 0,
        state "State": i32 = 0,
        group_parts_names "GroupPartsNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part")]:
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
    pub struct MultiSummon as "SoulsFormats.MSBB+Event+MultiSummon" {
        play_region_id "PlayRegionID": i32 = 0,
        spawn_region_name_00 "SpawnRegionName_00" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            Option<String> = None,
        spawn_region_name_01 "SpawnRegionName_01" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            Option<String> = None,
        spawn_region_name_02 "SpawnRegionName_02" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            Option<String> = None,
        spawn_region_name_03 "SpawnRegionName_03" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            Option<String> = None,
    }
}

layout! {
    MultiSummon in Section {
        type_data {
            fields(play_region_id),
            refs(i16, Regions, spawn_region_name_00, spawn_region_name_01, spawn_region_name_02,
                spawn_region_name_03),
            consts(i32: 0),
        }
    }
}
