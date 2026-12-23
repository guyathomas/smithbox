//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 0, names ShiftJis as_is,
    kind |r| u32 at 8;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// Common data for all dynamic events.
    pub struct Event as "SoulsFormats.MSB1+Event" {
        /// Unknown, should be unique.
        event_id "EventID": i32 = -1,
        /// Part referenced by the event.
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Part")]: Option<String> = None,
        part_index "PartIndex": i32 = 0,
        /// Region referenced by the event.
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Region")]: Option<String> = None,
        region_index "RegionIndex": i32 = 0,
        /// Identifies the event in external files.
        entity_id "EntityID": i32 = -1,
        /// The name of this entry.
        name "Name": String = String::from("Event: Light"),
    }

    pub enum EventData {
        /// A fixed point light.
        Light(Light) = 0, "Lights", "Event: Light";
        /// An area-based music or sound effect.
        Sound(Sound) = 1, "Sounds", "Event: Sound";
        /// A fixed particle effect.
        SFX(SFX) = 2, "SFX", "Event: SFX";
        /// Wind that affects particle effects.
        Wind(Wind) = 3, "Wind", "Event: Wind";
        /// A pick-uppable item.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// A repeating enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
        /// spawn point and revived, a batch at a time. DS1 has no spawn delay; a batch spawns at once.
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
        /// A fake multiplayer session where you enter an NPC's world.
        PseudoMultiplayer(PseudoMultiplayer) = 12, "PseudoMultiplayers", "Event: PseudoMultiplayer";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), id(i32), offset(base_data), offset(type_data), consts(i32: 0),
        at(name) {
            raw_name(shift_jis), align(4),
        },
        at(base_data) {
            shown_refs(i32, Parts, part_name, part_index), shown_refs(i32, Regions, region_name, region_index),
            fields(entity_id), consts(i32: 0),
        },
        at(type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A fixed point light.
    pub struct Light as "SoulsFormats.MSB1+Event+Light" {
        point_light_id "PointLightID": i32 = 0,
    }
}

layout! {
    Light in Section {
        type_data {
            fields(point_light_id),
        }
    }
}

structs! {
    /// An area-based music or sound effect.
    pub struct Sound as "SoulsFormats.MSB1+Event+Sound" {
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
    pub struct SFX as "SoulsFormats.MSB1+Event+SFX" {
        /// ID of the effect in the ffxbnds.
        effect_id "EffectID": i32 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id),
        }
    }
}

structs! {
    /// Wind that affects particle effects.
    pub struct Wind as "SoulsFormats.MSB1+Event+Wind" {
        wind_vec_min "WindVecMin": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        unk_t0c "UnkT0C": f32 = 0.0,
        wind_vec_max "WindVecMax": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        unk_t1c "UnkT1C": f32 = 0.0,
        wind_swing_cycle0 "WindSwingCycle0": f32 = 0.0,
        wind_swing_cycle1 "WindSwingCycle1": f32 = 0.0,
        wind_swing_cycle2 "WindSwingCycle2": f32 = 0.0,
        wind_swing_cycle3 "WindSwingCycle3": f32 = 0.0,
        wind_swing_pow0 "WindSwingPow0": f32 = 0.0,
        wind_swing_pow1 "WindSwingPow1": f32 = 0.0,
        wind_swing_pow2 "WindSwingPow2": f32 = 0.0,
        wind_swing_pow3 "WindSwingPow3": f32 = 0.0,
    }
}

layout! {
    Wind in Section {
        type_data {
            fields(wind_vec_min, unk_t0c, wind_vec_max, unk_t1c, wind_swing_cycle0, wind_swing_cycle1,
                wind_swing_cycle2, wind_swing_cycle3, wind_swing_pow0, wind_swing_pow1, wind_swing_pow2,
                wind_swing_pow3),
        }
    }
}

structs! {
    /// A pick-uppable item.
    pub struct Treasure as "SoulsFormats.MSB1+Event+Treasure" {
        /// The part the pickup is placed at, such as an item corpse or chest (an Object in retail).
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Part")]:
            Option<String> = None,
        /// Item lots to be granted when the treasure is picked up, -1 for an unused slot; retail almost only uses the
        /// first.
        item_lots "ItemLots" (private_set): [i32; 5] = [-1; 5],
        /// The item is inside a chest; in retail nearly always paired with StartDisabled.
        in_chest "InChest": bool = false,
        /// The pickup starts hidden and can't be taken until enabled (e.g. by the chest opening).
        start_disabled "StartDisabled": bool = false,
    }
}

layout! {
    Treasure in Section {
        type_data {
            consts(i32: 0), refs(i32, Parts, treasure_part_name),
            repeat(i in 5) {
                item(item_lots, i), consts(i32: -1),
            },
            fields(in_chest, start_disabled), consts(i16: 0),
        }
    }
}

structs! {
    /// A repeating enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
    /// spawn point and revived, a batch at a time. DS1 has no spawn delay; a batch spawns at once.
    pub struct Generator as "SoulsFormats.MSB1+Event+Generator" {
        /// Most of the generator's parts that may be alive at once.
        max_num "MaxNum": u8 = 1,
        /// 2 = starts disabled until EMEVD (De)activate Generator enables it; any other value spawns on its own.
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
        /// Regions the parts spawn at, used in turn; a region with one of the generator's live parts inside is
        /// skipped.
        spawn_point_names "SpawnPointNames" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Region")]:
            [Option<String>; 4] = [const { None }; 4],
        spawn_point_indices "SpawnPointIndices": [i32; 4] = [0; 4],
        /// The enemy parts the generator spawns and revives. Held-back parts go first, then the dead part farthest
        /// from the player.
        spawn_part_names "SpawnPartNames" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Part")]:
            [Option<String>; 32] = [const { None }; 32],
        spawn_part_indices "SpawnPartIndices": [i32; 32] = [0; 32],
    }
}

layout! {
    Generator in Section {
        type_data {
            fields(max_num, gen_type, limit_num, min_gen_num, max_gen_num, min_interval, max_interval,
                initial_spawn_count),
            pattern(0x1F, 0x00), shown_refs(i32, Regions, spawn_point_names, spawn_point_indices),
            shown_refs(i32, Parts, spawn_part_names, spawn_part_indices), pattern(0x40, 0x00),
        }
    }
}

structs! {
    /// A fixed orange soapstone message.
    pub struct Message as "SoulsFormats.MSB1+Event+Message" {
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
    pub struct ObjAct as "SoulsFormats.MSB1+Event+ObjAct" {
        /// Unknown how this differs from the Event EntityID.
        obj_act_entity_id "ObjActEntityID": i32 = -1,
        /// The object that the ObjAct controls.
        obj_act_part_name "ObjActPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Part")]:
            Option<String> = None,
        obj_act_part_index "ObjActPartIndex": i32 = 0,
        /// ID in ObjActParam that configures the ObjAct.
        obj_act_param_id "ObjActParamID": i16 = -1,
        obj_act_state "ObjActState": u8 = 0,
        /// Unknown, probably enables or disables the ObjAct.
        event_flag_id "EventFlagID": i32 = -1,
    }
}

layout! {
    ObjAct in Section {
        type_data {
            fields(obj_act_entity_id), shown_refs(i32, Parts, obj_act_part_name, obj_act_part_index),
            fields(obj_act_param_id, obj_act_state), consts(u8: 0), fields(event_flag_id),
        }
    }
}

structs! {
    /// Unknown what this accomplishes beyond just having the region.
    pub struct SpawnPoint as "SoulsFormats.MSB1+Event+SpawnPoint" {
        /// Point for the SpawnPoint to spawn at.
        spawn_point_name "SpawnPointName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Region")]:
            Option<String> = None,
        spawn_point_index "SpawnPointIndex": i32 = 0,
    }
}

layout! {
    SpawnPoint in Section {
        type_data {
            shown_refs(i32, Regions, spawn_point_name, spawn_point_index), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// The origin of the map, already accounted for in MSB positions.
    pub struct MapOffset as "SoulsFormats.MSB1+Event+MapOffset" {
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
    pub struct Navmesh as "SoulsFormats.MSB1+Event+Navmesh" {
        navmesh_region_name "NavmeshRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Region")]:
            Option<String> = None,
        navmesh_region_index "NavmeshRegionIndex": i32 = 0,
    }
}

layout! {
    Navmesh in Section {
        type_data {
            shown_refs(i32, Regions, navmesh_region_name, navmesh_region_index), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    pub struct Environment as "SoulsFormats.MSB1+Event+Environment" {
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
    /// A fake multiplayer session where you enter an NPC's world.
    pub struct PseudoMultiplayer as "SoulsFormats.MSB1+Event+PseudoMultiplayer" {
        /// The NPC whose world you're entering.
        host_entity_id "HostEntityID": i32 = -1,
        /// Set when inside the event's region, unset when outside it.
        event_flag_id "EventFlagID": i32 = -1,
        /// ID of a goods item that is used to trigger the event.
        activate_goods_id "ActivateGoodsID": i32 = 0,
    }
}

layout! {
    PseudoMultiplayer in Section {
        type_data {
            fields(host_entity_id, event_flag_id, activate_goods_id), consts(i32: 0),
        }
    }
}
