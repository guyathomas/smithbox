//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData};

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 66, names Utf16 unique,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    pub struct Event as "SoulsFormats.MSB_DB_NT+Event" {
        event_id "EventID": i32 = -1,
        unk14_base "Unk14_Base": i32 = 0,
        entity_id "EntityID": u32 = 0,
        unk0c_common "Unk0C_Common": i8 = -1,
        unk0d_common "Unk0D_Common": u8 = 0,
        unk0e_common "Unk0E_Common": i16 = 0,
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]: Option<String> = None,
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Region")]:
            Option<String> = None,
        name "Name": String = String::from("Event: Treasure"),
        type_index "TypeIndex" (hidden): i32 = 0,
    }

    pub enum EventData {
        /// An item pickup in the open or inside a container.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// An enemy spawner, laid out as in NR. No Duskbloods exe is available, so the field meanings come from
        /// NR/ER.
        Generator(Generator) = 5, "Generators", "Event: Generator";
        ObjAct(ObjAct) = 7, "ObjActs", "Event: ObjAct";
        MapOffset(MapOffset) = 9, "MapOffsets", "Event: MapOffset";
        PatrolInfo(PatrolInfo) = 14, "PatrolInfos", "Event: PatrolInfo";
        PlatoonInfo(PlatoonInfo) = 15, "PlatoonInfos", "Event: PlatoonInfo";
        PatrolRoute(PatrolRoute) = 20, "PatrolRoutes", "Event: PatrolRoute";
        SignPuddle(SignPuddle) = 23, "SignPuddles", "Event: SignPuddle";
        BirdRoute(BirdRoute) = 25, "BirdRoutes", "Event: BirdRoute";
        TeamFight(TeamFight) = 27, "TeamFights", "Event: TeamFight";
        Unknown28(Unknown28) = 28, "Unknown28s", "Event: Unknown28";
        Unknown30(Unknown30) = 30, "Unknown30s", "Event: TeamFight";
        Unknown31(Unknown31) = 31, "Unknown31s", "Event: TeamFight";
        Unknown32(Unknown32) = 32, "Unknown32s", "Event: TeamFight";
        Unknown33(Unknown33) = 33, "Unknown33s", "Event: TeamFight";
        Unknown34(Unknown34) = 34, "Unknown34s", "Event: TeamFight";
        Unknown35(Unknown35) = 35, "Unknown35s", "Event: TeamFight";
        Unknown36(Unknown36) = 36, "Unknown36s", "Event: TeamFight";
        Unknown37(Unknown37) = 37, "Unknown37s", "Event: TeamFight";
        Other(NoData) = 4294967295, "Others", "Event: Other";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), own_id(i32, type_index), fields(unk14_base), offset(common),
        offset(type: type_data),
        at(name) {
            name(utf16), align(8),
        },
        at(common) {
            refs(i32, Parts, part_name), refs(i32, Regions, region_name),
            fields(entity_id, unk0c_common, unk0d_common, unk0e_common),
        },
        at(type: type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// An item pickup in the open or inside a container.
    pub struct Treasure as "SoulsFormats.MSB_DB_NT+Event+Treasure" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        item_lot_id "ItemLotID": i32 = -1,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        /// If not -1, an ActionButtonParam row for the pickup prompt (ER's layout; retail uses -1 or 4211).
        action_button_id "ActionButtonID": i32 = -1,
        pickup_anim_id "PickupAnimID": i32 = -1,
        /// Container type, not a bool: 0 on most retail treasures, else 2 or 3.
        in_chest "InChest": u8 = 0,
        /// The pickup starts hidden and can't be taken until enabled; 0 on every retail treasure.
        start_disabled "StartDisabled": u8 = 0,
        unk42 "Unk42": u8 = 0,
        unk43 "Unk43": u8 = 0,
        unk44 "Unk44": i32 = -1,
        unk48 "Unk48": i16 = -1,
        unk4a "Unk4A": i16 = 0,
        unk4c "Unk4C": i32 = 0,
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]:
            Option<String> = None,
    }
}

layout! {
    Treasure in Section {
        type_data {
            fields(unk00, unk04), refs(i32, Parts, treasure_part_name),
            fields(unk0c, item_lot_id, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                action_button_id, pickup_anim_id, in_chest, start_disabled, unk42, unk43, unk44, unk48, unk4a,
                unk4c),
        }
    }
}

structs! {
    /// An enemy spawner, laid out as in NR. No Duskbloods exe is available, so the field meanings come from NR/ER.
    pub struct Generator as "SoulsFormats.MSB_DB_NT+Event+Generator" {
        max_num "MaxNum": u8 = 1,
        gen_type "GenType": i8 = 0,
        limit_num "LimitNum": i16 = -1,
        min_gen_num "MinGenNum": i16 = 1,
        max_gen_num "MaxGenNum": i16 = 1,
        min_interval "MinInterval": f32 = 0.0,
        max_interval "MaxInterval": f32 = 0.0,
        initial_spawn_count "InitialSpawnCount": i8 = -1,
        unk11 "Unk11": u8 = 0,
        unk12 "Unk12": i16 = 0,
        min_spawn_delay "MinSpawnDelay": f32 = 0.0,
        max_spawn_delay "MaxSpawnDelay": f32 = 0.0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
        unk58 "Unk58": i32 = 0,
        unk5c "Unk5C": i32 = 0,
        unk_e0 "UnkE0": i32 = 0,
        unk_e4 "UnkE4": i32 = 0,
        unk_e8 "UnkE8": i32 = 0,
        unk_ec "UnkEC": i32 = 0,
        unk_f0 "UnkF0": i32 = 0,
        unk_f4 "UnkF4": i32 = 0,
        unk_f8 "UnkF8": i32 = 0,
        unk_fc "UnkFC": i32 = 0,
        spawn_region_names "SpawnRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        spawn_part_names "SpawnPartNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    Generator in Section {
        type_data {
            fields(max_num, gen_type, limit_num, min_gen_num, max_gen_num, min_interval, max_interval,
                initial_spawn_count, unk11, unk12, min_spawn_delay, max_spawn_delay, unk1c, unk20, unk24, unk28,
                unk2c),
            refs(i32, Regions, spawn_region_names), fields(unk50, unk54, unk58, unk5c),
            refs(i32, Parts, spawn_part_names),
            fields(unk_e0, unk_e4, unk_e8, unk_ec, unk_f0, unk_f4, unk_f8, unk_fc),
        }
    }
}

structs! {
    pub struct ObjAct as "SoulsFormats.MSB_DB_NT+Event+ObjAct" {
        obj_act_entity_id "ObjActEntityId": u32 = 0,
        obj_act_param_id "ObjActParamId": i32 = 0,
        state_type "StateType": u8 = 5,
        event_flag_id "EventFlagID": i32 = 0,
        unk14 "Unk14": i32 = -1,
        obj_act_part_name "ObjActPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]:
            Option<String> = None,
        unk0d "unk0D" (hidden): u8 = 0,
        unk0e "unk0E" (hidden): i16 = -1,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    ObjAct in Section {
        type_data {
            fields(obj_act_entity_id), refs(i32, Parts, obj_act_part_name),
            fields(obj_act_param_id, state_type, unk0d, unk0e, event_flag_id, unk14, unk18, unk1c),
        }
    }
}

structs! {
    pub struct MapOffset as "SoulsFormats.MSB_DB_NT+Event+MapOffset" {
        /// Data that isn't known, as it is in the file.
        rest "Rest" (hidden): Vec<u8> = Vec::new(),
    }
}

layout! {
    MapOffset in Section {
        type_data {
            rest(rest),
        }
    }
}

structs! {
    pub struct PatrolInfo as "SoulsFormats.MSB_DB_NT+Event+PatrolInfo" {
        patrol_type "PatrolType": u8 = 0,
        unk01 "Unk01": u8 = 0,
        unk02 "Unk02": u8 = 0,
        unk03 "Unk03": u8 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        walk_region_names "WalkRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Region")]:
            [Option<String>; 64] = [const { None }; 64],
    }
}

layout! {
    PatrolInfo in Section {
        type_data {
            fields(patrol_type, unk01, unk02, unk03, unk04, unk08, unk0c), refs(i16, Regions, walk_region_names),
        }
    }
}

structs! {
    pub struct PlatoonInfo as "SoulsFormats.MSB_DB_NT+Event+PlatoonInfo" {
        platoon_script_id "PlatoonScriptId": i32 = -1,
        unk04 "Unk04": u8 = 0,
        unk05 "Unk05": u8 = 0,
        unk06 "Unk06": i16 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        group_parts_names "GroupPartsNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    PlatoonInfo in Section {
        type_data {
            fields(platoon_script_id, unk04, unk05, unk06, unk08, unk0c), refs(i32, Parts, group_parts_names),
        }
    }
}

structs! {
    pub struct PatrolRoute as "SoulsFormats.MSB_DB_NT+Event+PatrolRoute" {
        patrol_type "PatrolType": u8 = 0,
        unk01 "Unk01": u8 = 0,
        unk02 "Unk02": u8 = 0,
        unk03 "Unk03": u8 = 1,
        unk04 "Unk04": i32 = -1,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        region_names "RegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Region")]:
            [Option<String>; 64] = [const { None }; 64],
    }
}

layout! {
    PatrolRoute in Section {
        type_data {
            fields(patrol_type, unk01, unk02, unk03, unk04, unk08, unk0c), refs(i16, Regions, region_names),
        }
    }
}

structs! {
    pub struct SignPuddle as "SoulsFormats.MSB_DB_NT+Event+SignPuddle" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
        unk44 "Unk44": i32 = 0,
        unk48 "Unk48": i32 = 0,
        unk4c "Unk4C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
        unk58 "Unk58": i32 = 0,
        unk5c "Unk5C": i32 = 0,
        unk60 "Unk60": i32 = 0,
        unk64 "Unk64": i32 = 0,
        unk68 "Unk68": i32 = 0,
        unk6c "Unk6C": i32 = 0,
        unk70 "Unk70": i32 = 0,
        unk74 "Unk74": i32 = 0,
        unk78 "Unk78": i32 = 0,
        unk7c "Unk7C": i32 = 0,
    }
}

layout! {
    SignPuddle in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c,
                unk70, unk74, unk78, unk7c),
        }
    }
}

structs! {
    pub struct BirdRoute as "SoulsFormats.MSB_DB_NT+Event+BirdRoute" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        region_indices "RegionIndices": [i16; 32] = [0; 32],
        region_names "RegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Region")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    BirdRoute in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c), shown_refs(i16, Regions, region_names, region_indices),
        }
    }
}

structs! {
    pub struct TeamFight as "SoulsFormats.MSB_DB_NT+Event+TeamFight" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
    }
}

layout! {
    TeamFight in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40),
        }
    }
}

structs! {
    pub struct Unknown28 as "SoulsFormats.MSB_DB_NT+Event+Unknown28" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    Unknown28 in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct Unknown30 as "SoulsFormats.MSB_DB_NT+Event+Unknown30" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
    }
}

layout! {
    Unknown30 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c),
        }
    }
}

structs! {
    pub struct Unknown31 as "SoulsFormats.MSB_DB_NT+Event+Unknown31" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
    }
}

layout! {
    Unknown31 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c),
        }
    }
}

structs! {
    pub struct Unknown32 as "SoulsFormats.MSB_DB_NT+Event+Unknown32" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
    }
}

layout! {
    Unknown32 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c),
        }
    }
}

structs! {
    pub struct Unknown33 as "SoulsFormats.MSB_DB_NT+Event+Unknown33" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
        unk44 "Unk44": i32 = 0,
        unk48 "Unk48": i32 = 0,
        unk4c "Unk4C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
        unk58 "Unk58": i32 = 0,
        unk5c "Unk5C": i32 = 0,
        unk60 "Unk60": i32 = 0,
        unk64 "Unk64": i32 = 0,
        unk68 "Unk68": i32 = 0,
        unk6c "Unk6C": i32 = 0,
        unk70 "Unk70": i32 = 0,
        unk74 "Unk74": i32 = 0,
        unk78 "Unk78": i32 = 0,
        unk7c "Unk7C": i32 = 0,
        unk80 "Unk80": i32 = 0,
        unk84 "Unk84": i32 = 0,
        unk88 "Unk88": i32 = 0,
        unk8c "Unk8C": i32 = 0,
        unk90 "Unk90": i32 = 0,
        unk94 "Unk94": i32 = 0,
        unk98 "Unk98": i32 = 0,
        unk9c "Unk9C": i32 = 0,
        unk100 "Unk100": i32 = 0,
        unk104 "Unk104": i32 = 0,
        unk108 "Unk108": i32 = 0,
        unk10c "Unk10C": i32 = 0,
        unk110 "Unk110": i32 = 0,
        unk114 "Unk114": i32 = 0,
        unk118 "Unk118": i32 = 0,
        unk11c "Unk11C": i32 = 0,
        unk120 "Unk120": i32 = 0,
        unk124 "Unk124": i32 = 0,
        unk128 "Unk128": i32 = 0,
        unk12c "Unk12C": i32 = 0,
        unk130 "Unk130": i32 = 0,
        unk134 "Unk134": i32 = 0,
        unk138 "Unk138": i32 = 0,
        unk13c "Unk13C": i32 = 0,
        unk140 "Unk140": i32 = 0,
        unk144 "Unk144": i32 = 0,
        unk148 "Unk148": i32 = 0,
        unk14c "Unk14C": i32 = 0,
        unk150 "Unk150": i32 = 0,
        unk154 "Unk154": i32 = 0,
        unk158 "Unk158": i32 = 0,
        unk15c "Unk15C": i32 = 0,
        unk160 "Unk160": i32 = 0,
        unk164 "Unk164": i32 = 0,
        unk168 "Unk168": i32 = 0,
        unk16c "Unk16C": i32 = 0,
    }
}

layout! {
    Unknown33 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c,
                unk70, unk74, unk78, unk7c, unk80, unk84, unk88, unk8c, unk90, unk94, unk98, unk9c, unk100, unk104,
                unk108, unk10c, unk110, unk114, unk118, unk11c, unk120, unk124, unk128, unk12c, unk130, unk134,
                unk138, unk13c, unk140, unk144, unk148, unk14c, unk150, unk154, unk158, unk15c, unk160, unk164,
                unk168, unk16c),
        }
    }
}

structs! {
    pub struct Unknown34 as "SoulsFormats.MSB_DB_NT+Event+Unknown34" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
        unk44 "Unk44": i32 = 0,
        unk48 "Unk48": i32 = 0,
        unk4c "Unk4C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
        unk58 "Unk58": i32 = 0,
        unk5c "Unk5C": i32 = 0,
        unk60 "Unk60": i32 = 0,
        unk64 "Unk64": i32 = 0,
        unk68 "Unk68": i32 = 0,
        unk6c "Unk6C": i32 = 0,
        unk70 "Unk70": i32 = 0,
        unk74 "Unk74": i32 = 0,
        unk78 "Unk78": i32 = 0,
        unk7c "Unk7C": i32 = 0,
        unk80 "Unk80": i32 = 0,
        unk84 "Unk84": i32 = 0,
        unk88 "Unk88": i32 = 0,
        unk8c "Unk8C": i32 = 0,
        unk90 "Unk90": i32 = 0,
        unk94 "Unk94": i32 = 0,
        unk98 "Unk98": i32 = 0,
        unk9c "Unk9C": i32 = 0,
        unk100 "Unk100": i32 = 0,
        unk104 "Unk104": i32 = 0,
        unk108 "Unk108": i32 = 0,
        unk10c "Unk10C": i32 = 0,
        unk110 "Unk110": i32 = 0,
        unk114 "Unk114": i32 = 0,
        unk118 "Unk118": i32 = 0,
        unk11c "Unk11C": i32 = 0,
        unk120 "Unk120": i32 = 0,
        unk124 "Unk124": i32 = 0,
        unk128 "Unk128": i32 = 0,
        unk12c "Unk12C": i32 = 0,
        unk130 "Unk130": i32 = 0,
        unk134 "Unk134": i32 = 0,
        unk138 "Unk138": i32 = 0,
        unk13c "Unk13C": i32 = 0,
        unk140 "Unk140": i32 = 0,
        unk144 "Unk144": i32 = 0,
        unk148 "Unk148": i32 = 0,
        unk14c "Unk14C": i32 = 0,
        unk150 "Unk150": i32 = 0,
        unk154 "Unk154": i32 = 0,
        unk158 "Unk158": i32 = 0,
        unk15c "Unk15C": i32 = 0,
    }
}

layout! {
    Unknown34 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c,
                unk70, unk74, unk78, unk7c, unk80, unk84, unk88, unk8c, unk90, unk94, unk98, unk9c, unk100, unk104,
                unk108, unk10c, unk110, unk114, unk118, unk11c, unk120, unk124, unk128, unk12c, unk130, unk134,
                unk138, unk13c, unk140, unk144, unk148, unk14c, unk150, unk154, unk158, unk15c),
        }
    }
}

structs! {
    pub struct Unknown35 as "SoulsFormats.MSB_DB_NT+Event+Unknown35" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
        unk44 "Unk44": i32 = 0,
        unk48 "Unk48": i32 = 0,
        unk4c "Unk4C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
        unk58 "Unk58": i32 = 0,
        unk5c "Unk5C": i32 = 0,
        unk60 "Unk60": i32 = 0,
        unk64 "Unk64": i32 = 0,
        unk68 "Unk68": i32 = 0,
        unk6c "Unk6C": i32 = 0,
        unk70 "Unk70": i32 = 0,
        unk74 "Unk74": i32 = 0,
        unk78 "Unk78": i32 = 0,
        unk7c "Unk7C": i32 = 0,
        unk80 "Unk80": i32 = 0,
        unk84 "Unk84": i32 = 0,
        unk88 "Unk88": i32 = 0,
        unk8c "Unk8C": i32 = 0,
        unk90 "Unk90": i32 = 0,
        unk94 "Unk94": i32 = 0,
        unk98 "Unk98": i32 = 0,
        unk9c "Unk9C": i32 = 0,
        unk100 "Unk100": i32 = 0,
        unk104 "Unk104": i32 = 0,
        unk108 "Unk108": i32 = 0,
        unk10c "Unk10C": i32 = 0,
        unk110 "Unk110": i32 = 0,
        unk114 "Unk114": i32 = 0,
        unk118 "Unk118": i32 = 0,
        unk11c "Unk11C": i32 = 0,
        unk120 "Unk120": i32 = 0,
        unk124 "Unk124": i32 = 0,
        unk128 "Unk128": i32 = 0,
        unk12c "Unk12C": i32 = 0,
        unk130 "Unk130": i32 = 0,
        unk134 "Unk134": i32 = 0,
        unk138 "Unk138": i32 = 0,
        unk13c "Unk13C": i32 = 0,
        unk140 "Unk140": i32 = 0,
        unk144 "Unk144": i32 = 0,
        unk148 "Unk148": i32 = 0,
        unk14c "Unk14C": i32 = 0,
        unk150 "Unk150": i32 = 0,
        unk154 "Unk154": i32 = 0,
        unk158 "Unk158": i32 = 0,
        unk15c "Unk15C": i32 = 0,
    }
}

layout! {
    Unknown35 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c,
                unk70, unk74, unk78, unk7c, unk80, unk84, unk88, unk8c, unk90, unk94, unk98, unk9c, unk100, unk104,
                unk108, unk10c, unk110, unk114, unk118, unk11c, unk120, unk124, unk128, unk12c, unk130, unk134,
                unk138, unk13c, unk140, unk144, unk148, unk14c, unk150, unk154, unk158, unk15c),
        }
    }
}

structs! {
    pub struct Unknown36 as "SoulsFormats.MSB_DB_NT+Event+Unknown36" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
        unk44 "Unk44": i32 = 0,
        unk48 "Unk48": i32 = 0,
        unk4c "Unk4C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
        unk58 "Unk58": i32 = 0,
        unk5c "Unk5C": i32 = 0,
        unk60 "Unk60": i32 = 0,
        unk64 "Unk64": i32 = 0,
        unk68 "Unk68": i32 = 0,
        unk6c "Unk6C": i32 = 0,
        unk70 "Unk70": i32 = 0,
        unk74 "Unk74": i32 = 0,
        unk78 "Unk78": i32 = 0,
        unk7c "Unk7C": i32 = 0,
        unk80 "Unk80": i32 = 0,
        unk84 "Unk84": i32 = 0,
        unk88 "Unk88": i32 = 0,
        unk8c "Unk8C": i32 = 0,
        unk90 "Unk90": i32 = 0,
        unk94 "Unk94": i32 = 0,
        unk98 "Unk98": i32 = 0,
        unk9c "Unk9C": i32 = 0,
        unk100 "Unk100": i32 = 0,
        unk104 "Unk104": i32 = 0,
        unk108 "Unk108": i32 = 0,
        unk10c "Unk10C": i32 = 0,
        unk110 "Unk110": i32 = 0,
        unk114 "Unk114": i32 = 0,
        unk118 "Unk118": i32 = 0,
        unk11c "Unk11C": i32 = 0,
        unk120 "Unk120": i32 = 0,
        unk124 "Unk124": i32 = 0,
        unk128 "Unk128": i32 = 0,
        unk12c "Unk12C": i32 = 0,
        unk130 "Unk130": i32 = 0,
        unk134 "Unk134": i32 = 0,
        unk138 "Unk138": i32 = 0,
        unk13c "Unk13C": i32 = 0,
        unk140 "Unk140": i32 = 0,
        unk144 "Unk144": i32 = 0,
        unk148 "Unk148": i32 = 0,
        unk14c "Unk14C": i32 = 0,
        unk150 "Unk150": i32 = 0,
        unk154 "Unk154": i32 = 0,
        unk158 "Unk158": i32 = 0,
        unk15c "Unk15C": i32 = 0,
    }
}

layout! {
    Unknown36 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c,
                unk70, unk74, unk78, unk7c, unk80, unk84, unk88, unk8c, unk90, unk94, unk98, unk9c, unk100, unk104,
                unk108, unk10c, unk110, unk114, unk118, unk11c, unk120, unk124, unk128, unk12c, unk130, unk134,
                unk138, unk13c, unk140, unk144, unk148, unk14c, unk150, unk154, unk158, unk15c),
        }
    }
}

structs! {
    pub struct Unknown37 as "SoulsFormats.MSB_DB_NT+Event+Unknown37" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
        unk44 "Unk44": i32 = 0,
        unk48 "Unk48": i32 = 0,
        unk4c "Unk4C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
        unk58 "Unk58": i32 = 0,
        unk5c "Unk5C": i32 = 0,
        unk60 "Unk60": i32 = 0,
        unk64 "Unk64": i32 = 0,
        unk68 "Unk68": i32 = 0,
        unk6c "Unk6C": i32 = 0,
        unk70 "Unk70": i32 = 0,
        unk74 "Unk74": i32 = 0,
        unk78 "Unk78": i32 = 0,
        unk7c "Unk7C": i32 = 0,
    }
}

layout! {
    Unknown37 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c,
                unk70, unk74, unk78, unk7c),
        }
    }
}
