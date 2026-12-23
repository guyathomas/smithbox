//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 0, names ShiftJis as_is,
    kind |r| u32 at 8;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// Common data for all dynamic events.
    pub struct Event as "SoulsFormats.MSBD+Event" {
        /// The name of the event.
        name "Name": String = String::from("Event: Light"),
        /// Unknown, should be unique.
        event_id "EventID": i32 = -1,
        /// Part referenced by the event.
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSBD+Part")]: Option<String> = None,
        /// Region referenced by the event.
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBD+Region")]: Option<String> = None,
        /// Identifies the event in external files.
        entity_id "EntityID": i32 = -1,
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
        /// spawn point and revived, a batch at a time. Same layout as DS1 (traced there); no spawn delay.
        Generator(Generator) = 5, "Generators", "Event: Generator";
        /// A fixed orange soapstone message.
        Message(Message) = 6, "Messages", "Event: Message";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), id(i32), offset(base_data), offset(type_data), consts(i32: 0, 0),
        at(name) {
            raw_name(shift_jis), align(4),
        },
        at(base_data) {
            refs(i32, Parts, part_name), refs(i32, Regions, region_name), fields(entity_id), consts(i32: 0),
        },
        at(type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A fixed point light.
    pub struct Light as "SoulsFormats.MSBD+Event+Light" {
        /// The index of the region the light is at, in the map's region list. Every vanilla value is in range, and
        /// those whose region has the event's name are at that index.
        point_light_id "PointLightID": i32 = 0,
        /// The row of the area's PointLightBank (mAA_PointLightBank) the light shines as: its colour, intensity and
        /// reach. -1 for no light.
        point_light_bank_id "PointLightBankID": i32 = 0,
    }
}

layout! {
    Light in Section {
        type_data {
            fields(point_light_id, point_light_bank_id),
        }
    }
}

structs! {
    /// An area-based music or sound effect.
    pub struct Sound as "SoulsFormats.MSBD+Event+Sound" {
        unk_t00 "UnkT00": i32 = 0,
        /// Category of sound.
        sound_type "SoundType": i32 = 0,
        /// ID of the sound file in the FSBs.
        sound_id "SoundID": i32 = 0,
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(unk_t00, sound_type, sound_id),
        }
    }
}

structs! {
    /// A fixed particle effect.
    pub struct SFX as "SoulsFormats.MSBD+Event+SFX" {
        unk_t00 "UnkT00": i32 = 0,
        /// ID of the effect in the ffxbnds.
        effect_id "EffectID": i32 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(unk_t00, effect_id),
        }
    }
}

structs! {
    /// Wind that affects particle effects.
    pub struct Wind as "SoulsFormats.MSBD+Event+Wind" {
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
    pub struct Treasure as "SoulsFormats.MSBD+Event+Treasure" {
        /// The part the pickup is placed at, such as an item corpse (an Object in retail).
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSBD+Part")]:
            Option<String> = None,
        /// Five ItemLotParam IDs, -1 for an unused slot; the first is always set in retail, the others rarely.
        item_lots "ItemLots" (private_set): [i32; 5] = [-1; 5],
    }
}

layout! {
    Treasure in Section {
        type_data {
            consts(i32: 0), refs(i32, Parts, treasure_part_name),
            repeat(i in 5) {
                item(item_lots, i), consts(i32: -1),
            },
        }
    }
}

structs! {
    /// A repeating enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a
    /// spawn point and revived, a batch at a time. Same layout as DS1 (traced there); no spawn delay.
    pub struct Generator as "SoulsFormats.MSBD+Event+Generator" {
        /// Most of the generator's parts that may be alive at once.
        max_num "MaxNum": u8 = 1,
        /// 2 = starts disabled until an event script enables it; any other value spawns on its own.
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
        spawn_point_names "SpawnPointNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBD+Region")]:
            [Option<String>; 4] = [const { None }; 4],
        /// The enemy parts the generator spawns and revives. Held-back parts go first, then the dead part farthest
        /// from the player.
        spawn_part_names "SpawnPartNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSBD+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    Generator in Section {
        type_data {
            fields(max_num, gen_type, limit_num, min_gen_num, max_gen_num, min_interval, max_interval,
                initial_spawn_count),
            pattern(0x1F, 0x00), refs(i32, Regions, spawn_point_names), refs(i32, Parts, spawn_part_names),
            pattern(0x40, 0x00),
        }
    }
}

structs! {
    /// A fixed orange soapstone message.
    pub struct Message as "SoulsFormats.MSBD+Event+Message" {
        unk_t00 "UnkT00": i16 = 0,
        /// FMG text ID to display.
        message_id "MessageID": i16 = 0,
        message_param "MessageParam": i32 = 0,
    }
}

layout! {
    Message in Section {
        type_data {
            fields(unk_t00, message_id, message_param),
        }
    }
}
