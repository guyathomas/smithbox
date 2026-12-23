//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs, NoData};

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 78, names Utf16 unique,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// A dynamic or interactive system.
    pub struct Event as "SoulsFormats.MSB_NR+Event" {
        event_id "EventID": i32 = -1,
        entity_id "EntityID": u32 = 0,
        /// The event ID the game uses when 0 or more; -1 uses EventID (nightreign.exe 140E3A0F0, used for platoons
        /// and points). Copies on LOD tiles carry the original event's ID. Was Unk0C_Map.
        source_event_id "SourceEventID": i32 = -1,
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]: Option<String> = None,
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]: Option<String> = None,
        /// The name of this entry.
        name "Name": String = String::from("Event: Treasure"),
        type_index "TypeIndex" (hidden): i32 = 0,
        unk14_base "Unk14_Base" (hidden): i32 = 0,
        unk0c_common "Unk0C_Common" (hidden): i8 = -1,
        unk0d_common "Unk0D_Common" (hidden): u8 = 0,
        unk0e_common "Unk0E_Common" (hidden): i16 = 0,
        map_id "MapID" (hidden): [i8; 4] = [0; 4],
        unk04_map "Unk04_Map" (hidden): i32 = 0,
        unk08_map "Unk08_Map" (hidden): i32 = 0,
        unk10_map "Unk10_Map" (hidden): i32 = 0,
        unk14_map "Unk14_Map" (hidden): i32 = 0,
        unk18_map "Unk18_Map" (hidden): i32 = 0,
        unk1c_map "Unk1C_Map" (hidden): i32 = 0,
    }

    pub enum EventData {
        /// An item pickup in the open or inside a container.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// An enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a spawn
        /// region and revived, one at a time within a batch (same step machine and offsets as ER).
        Generator(Generator) = 5, "Generators", "Event: Generator";
        /// An interactive object.
        ObjAct(ObjAct) = 7, "ObjActs", "Event: ObjAct";
        MapOffset(MapOffset) = 9, "MapOffsets", "Event: MapOffset";
        /// A fake multiplayer interaction where the player goes to an NPC's world.
        PseudoMultiplayer(PseudoMultiplayer) = 12, "PseudoMultiplayers", "Event: PseudoMultiplayer";
        PatrolInfo(PatrolInfo) = 14, "PatrolInfos", "Event: PatrolInfo";
        PlatoonInfo(PlatoonInfo) = 15, "PlatoonInfos", "Event: PlatoonInfo";
        PatrolRoute(PatrolRoute) = 20, "PatrolRoutes", "Event: PatrolRoute";
        Riding(Riding) = 21, "Ridings", "Event: Riding";
        SignPuddle(SignPuddle) = 23, "SignPuddles", "Event: SignPuddle";
        RetryPoint(RetryPoint) = 24, "RetryPoints", "Event: RetryPoint";
        BirdRoute(BirdRoute) = 25, "BirdRoutes", "Event: BirdRoute";
        TalkInfo(TalkInfo) = 26, "TalkInfos", "Event: TalkInfo";
        TeamFight(TeamFight) = 27, "TeamFights", "Event: TeamFight";
        Other(NoData) = 4294967295, "Others", "Event: Other";
        AutoDrawGroup(AutoDrawGroup) = 22, "AutoDrawGroups", "Event: AutoDrawGroup";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), own_id(i32, type_index), fields(unk14_base), offset(common),
        offset(type: type_data), offset(unk28),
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
        when_kind(PseudoMultiplayer) {
            align(4),
        },
        when_kind(TeamFight) {
            align(4),
        },
        unless_kind(PseudoMultiplayer, TeamFight) {
            align(8),
        },
        at(unk28) {
            map_id(map_id), fields(unk04_map, unk08_map, source_event_id, unk10_map, unk14_map, unk18_map, unk1c_map),
            when_kind(TeamFight) {
                align(8),
            },
        },
    }
}

structs! {
    /// An item pickup in the open or inside a container.
    pub struct Treasure as "SoulsFormats.MSB_NR+Event+Treasure" {
        /// The ItemLotParam_map row given by the treasure.
        item_lot_id "ItemLotID": i32 = -1,
        /// A second item lot, copied with ItemLotID into the treasure's setup. -1 for none (543 of 1,010 retail
        /// treasures).
        uncommon_item_lot_id "UncommonItemLotID": i32 = -1,
        /// Player animation when taking the treasure; -1 (the default) on every retail treasure.
        pickup_anim_id "PickupAnimID": i32 = -1,
        /// The treasure's kind, copied into its setup and compared with 1 (see Unk42). 1 on 1,002 retail treasures,
        /// else 0, 3 or 4. Not a bool despite the name.
        in_chest "InChest": u8 = 1,
        /// The pickup starts hidden and can't be taken until enabled; set on 532 retail treasures.
        start_disabled "StartDisabled": u8 = 0,
        /// Enables a check with Unk48: only when InChest is 1, Unk4A is 4 and a session query returns 2 (14056F0F7).
        /// ON for 448 retail treasures.
        unk42 "Unk42": u8 = 0,
        /// Copied into the treasure's setup as a bool. 1 on every retail treasure.
        unk43 "Unk43": u8 = 1,
        /// A third item lot-like ID copied into the treasure's setup (often ItemLotID's family + 500). -1 for none.
        unk44 "Unk44": i32 = -1,
        /// Read as an unsigned short for the Unk42 check (0xFFFF = none). -1, or 10 to 170 in steps of 10.
        unk48 "Unk48": i16 = -1,
        /// Read as a byte and copied into the treasure's setup; 4 is required by the Unk42 check. 0 or 4 in retail.
        unk4a "Unk4A": i16 = 0,
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            Option<String> = None,
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = -1,
        unk18 "Unk18" (hidden): i32 = -1,
        unk1c "Unk1C" (hidden): i32 = -1,
        unk20 "Unk20" (hidden): i32 = -1,
        unk24 "Unk24" (hidden): i32 = -1,
        unk28 "Unk28" (hidden): i32 = -1,
        unk2c "Unk2C" (hidden): i32 = -1,
        unk30 "Unk30" (hidden): i32 = -1,
        unk34 "Unk34" (hidden): i32 = -1,
        unk4c "Unk4C" (hidden): i32 = 0,
    }
}

layout! {
    Treasure in Section {
        type_data {
            fields(unk00, unk04), refs(i32, Parts, treasure_part_name),
            fields(unk0c, item_lot_id, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                uncommon_item_lot_id, pickup_anim_id, in_chest, start_disabled, unk42, unk43, unk44, unk48, unk4a,
                unk4c),
        }
    }
}

structs! {
    /// An enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a spawn region
    /// and revived, one at a time within a batch (same step machine and offsets as ER).
    pub struct Generator as "SoulsFormats.MSB_NR+Event+Generator" {
        max_num "MaxNum": u8 = 1,
        gen_type "GenType": i8 = 0,
        limit_num "LimitNum": i16 = -1,
        min_gen_num "MinGenNum": i16 = 1,
        max_gen_num "MaxGenNum": i16 = 1,
        min_interval "MinInterval": f32 = 0.0,
        max_interval "MaxInterval": f32 = 0.0,
        initial_spawn_count "InitialSpawnCount": i8 = -1,
        min_spawn_delay "MinSpawnDelay": f32 = 0.0,
        max_spawn_delay "MaxSpawnDelay": f32 = 0.0,
        spawn_region_names "SpawnRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        spawn_part_names "SpawnPartNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            [Option<String>; 32] = [const { None }; 32],
        unk11 "Unk11" (hidden): u8 = 0,
        unk12 "Unk12" (hidden): i16 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
        unk20 "Unk20" (hidden): i32 = 0,
        unk24 "Unk24" (hidden): i32 = 0,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk50 "Unk50" (hidden): i32 = 0,
        unk54 "Unk54" (hidden): i32 = 0,
        unk58 "Unk58" (hidden): i32 = 0,
        unk5c "Unk5C" (hidden): i32 = 0,
        unk_e0 "UnkE0" (hidden): i32 = 0,
        unk_e4 "UnkE4" (hidden): i32 = 0,
        unk_e8 "UnkE8" (hidden): i32 = 0,
        unk_ec "UnkEC" (hidden): i32 = 0,
        unk_f0 "UnkF0" (hidden): i32 = 0,
        unk_f4 "UnkF4" (hidden): i32 = 0,
        unk_f8 "UnkF8" (hidden): i32 = 0,
        unk_fc "UnkFC" (hidden): i32 = 0,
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
    /// An interactive object.
    pub struct ObjAct as "SoulsFormats.MSB_NR+Event+ObjAct" {
        obj_act_entity_id "ObjActEntityId": u32 = 0,
        obj_act_param_id "ObjActParamId": i32 = 0,
        state_type "StateType": u8 = 5,
        event_flag_id "EventFlagID": i32 = 0,
        obj_act_part_name "ObjActPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            Option<String> = None,
        unk0d "unk0D" (hidden): u8 = 0,
        unk0e "unk0E" (hidden): i16 = -1,
        unk14 "Unk14" (hidden): i32 = -1,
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
    pub struct MapOffset as "SoulsFormats.MSB_NR+Event+MapOffset" {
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
    /// A fake multiplayer interaction where the player goes to an NPC's world.
    pub struct PseudoMultiplayer as "SoulsFormats.MSB_NR+Event+PseudoMultiplayer" {
        /// Data that isn't known, as it is in the file.
        rest "Rest" (hidden): Vec<u8> = Vec::new(),
    }
}

layout! {
    PseudoMultiplayer in Section {
        type_data {
            rest(rest),
        }
    }
}

structs! {
    pub struct PatrolInfo as "SoulsFormats.MSB_NR+Event+PatrolInfo" {
        /// Data that isn't known, as it is in the file.
        rest "Rest" (hidden): Vec<u8> = Vec::new(),
    }
}

layout! {
    PatrolInfo in Section {
        type_data {
            rest(rest),
        }
    }
}

structs! {
    pub struct PlatoonInfo as "SoulsFormats.MSB_NR+Event+PlatoonInfo" {
        platoon_script_id "PlatoonScriptId": i32 = -1,
        /// The platoon's initial reflect state (AI scripts change it with SetReflectState). Same as MSBE. Was Unk04.
        /// 1 on 28 of 78 retail platoons.
        state "State": u8 = 0,
        /// The initial value of the platoon's enable-deactive-move flag (AI: SetEnableDeactiveMove). Same as MSBE.
        /// Was the hidden Unk05. 0 in retail.
        enable_deactive_move "EnableDeactiveMove": u8 = 0,
        /// If set, the characters in MemberEntityIDs also join the platoon. Same as MSBE. Was the high byte of the
        /// hidden short Unk06. 0 in retail.
        use_member_entity_ids "UseMemberEntityIDs": u8 = 0,
        /// Characters that join the platoon when UseMemberEntityIDs is set (ER: 10000 is the player). 0 for none. Was
        /// the hidden Unk08 / Unk0C. 0 in retail.
        member_entity_ids "MemberEntityIDs": [i32; 2] = [0; 2],
        group_parts_names "GroupPartsNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            [Option<String>; 32] = [const { None }; 32],
        unk06 "Unk06" (hidden): u8 = 0,
    }
}

layout! {
    PlatoonInfo in Section {
        type_data {
            fields(platoon_script_id, state, enable_deactive_move, unk06, use_member_entity_ids, member_entity_ids),
            refs(i32, Parts, group_parts_names),
        }
    }
}

structs! {
    pub struct PatrolRoute as "SoulsFormats.MSB_NR+Event+PatrolRoute" {
        patrol_type "PatrolType": u8 = 0,
        /// If set, all 64 walk regions are used; otherwise only the first 24 (140322981). Same as MSBE. Was Unk03. 1
        /// on every retail walk route.
        use_all_walk_regions "UseAllWalkRegions": u8 = 1,
        region_names "RegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]:
            [Option<String>; 64] = [const { None }; 64],
        unk01 "Unk01" (hidden): u8 = 0,
        unk02 "Unk02" (hidden): u8 = 0,
        unk04 "Unk04" (hidden): i32 = -1,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
    }
}

layout! {
    PatrolRoute in Section {
        type_data {
            fields(patrol_type, unk01, unk02, use_all_walk_regions, unk04, unk08, unk0c),
            refs(i16, Regions, region_names),
        }
    }
}

structs! {
    pub struct Riding as "SoulsFormats.MSB_NR+Event+Riding" {
        rider_part_name "RiderPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            Option<String> = None,
        mount_part_name "MountPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            Option<String> = None,
    }
}

layout! {
    Riding in Section {
        type_data {
            refs(i32, Parts, rider_part_name, mount_part_name),
        }
    }
}

structs! {
    pub struct SignPuddle as "SoulsFormats.MSB_NR+Event+SignPuddle" {
        /// Data that isn't known, as it is in the file.
        rest "Rest" (hidden): Vec<u8> = Vec::new(),
    }
}

layout! {
    SignPuddle in Section {
        type_data {
            rest(rest),
        }
    }
}

structs! {
    pub struct RetryPoint as "SoulsFormats.MSB_NR+Event+RetryPoint" {
        /// Data that isn't known, as it is in the file.
        rest "Rest" (hidden): Vec<u8> = Vec::new(),
    }
}

layout! {
    RetryPoint in Section {
        type_data {
            rest(rest),
        }
    }
}

structs! {
    pub struct BirdRoute as "SoulsFormats.MSB_NR+Event+BirdRoute" {
        /// Unknown; not seen read. 0, or 7601-7605 on 7 retail routes.
        unk04 "Unk04": i32 = 0,
        /// Unknown; not seen read. 6001 on 30 retail routes, else 0, 7601 or 7603.
        unk08 "Unk08": i32 = 0,
        /// Unknown; not seen read. 0, or 7602 / 7605 on 4 retail routes.
        unk0c "Unk0C": i32 = 0,
        region_names "RegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]:
            [Option<String>; 32] = [const { None }; 32],
        unk00 "Unk00" (hidden): i32 = 0,
    }
}

layout! {
    BirdRoute in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c), refs(i16, Regions, region_names),
        }
    }
}

structs! {
    pub struct TalkInfo as "SoulsFormats.MSB_NR+Event+TalkInfo" {
        /// Talk ESD IDs; entry i is spoken by EnemyPartNames[i + 1]. 0 or less for none.
        talk_entries "TalkEntries": [i32; 3] = [0; 3],
        /// A per-entry value for TalkEntries[0], read with it. 1 on 18 of 24 retail events, else 0, 3 or 7.
        unk44 "Unk44": u8 = 0,
        /// The same per-entry value for TalkEntries[1]. 0, 1 or 4 in retail.
        unk45 "Unk45": u8 = 0,
        /// The same per-entry value for TalkEntries[2]. Was the low byte of the short Unk46. 0, or 3 once.
        unk46 "Unk46": u8 = 0,
        /// [0]: the main character (read by the talk setup), [1]-[3]: the character of TalkEntries[0]-[2]. Was
        /// get-only.
        enemy_part_names "EnemyPartNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part+EnemyBase")]:
            [Option<String>; 4] = [const { None }; 4],
        unk10 "Unk10" (hidden): i32 = -1,
        unk14 "Unk14" (hidden): i32 = -1,
        unk18 "Unk18" (hidden): i32 = -1,
        unk1c "Unk1C" (hidden): i32 = -1,
        unk20 "Unk20" (hidden): i32 = -1,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
        unk40 "Unk40" (hidden): i32 = 0,
        unk47 "Unk47" (hidden): u8 = 0,
        unk48 "Unk48" (hidden): i32 = 0,
        unk4c "Unk4C" (hidden): i32 = 0,
        unk50 "Unk50" (hidden): i32 = 0,
        unk54 "Unk54" (hidden): i32 = 0,
        unk58 "Unk58" (hidden): i32 = 0,
        unk5c "Unk5C" (hidden): i32 = 0,
        unk60 "Unk60" (hidden): i32 = 0,
        unk64 "Unk64" (hidden): i32 = 0,
        unk68 "Unk68" (hidden): i32 = 0,
        unk6c "Unk6C" (hidden): i32 = 0,
        unk70 "Unk70" (hidden): i32 = 0,
        unk74 "Unk74" (hidden): i32 = 0,
        unk78 "Unk78" (hidden): i32 = 0,
        unk7c "Unk7C" (hidden): i32 = 0,
    }
}

layout! {
    TalkInfo in Section {
        type_data {
            refs(i32, Parts.Enemy, enemy_part_names),
            fields(unk10, unk14, unk18, unk1c, unk20, talk_entries, unk30, unk34, unk38, unk3c, unk40, unk44, unk45,
                unk46, unk47, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c, unk70, unk74,
                unk78, unk7c),
        }
    }
}

structs! {
    pub struct TeamFight as "SoulsFormats.MSB_NR+Event+TeamFight" {
        target_entity_group_id "TargetEntityGroupID": i32 = 0,
        item_lot_standard "ItemLot_Standard": i32 = 0,
        item_lot_cataclysm "ItemLot_Cataclysm": i32 = -1,
        leader_entity_id "LeaderEntityID": i32 = 0,
        item_lot_deep_night "ItemLot_DeepNight": i32 = -1,
        override_item_lot_event_flag_id0 "OverrideItemLotEventFlagID0": i32 = 0,
        override_item_lot_param_id0 "OverrideItemLotParamID0": i32 = -1,
        override_item_lot_event_flag_id1 "OverrideItemLotEventFlagID1": i32 = 0,
        override_item_lot_param_id1 "OverrideItemLotParamID1": i32 = -1,
        version "Version" (hidden): i32 = -1,
    }
}

layout! {
    TeamFight in Section {
        type_data {
            hook(team_fight_type_data),
            fields(target_entity_group_id, item_lot_standard, item_lot_cataclysm, leader_entity_id),
            when(version >= 78) {
                fields(item_lot_deep_night),
            },
            when(version >= 80) {
                fields(override_item_lot_event_flag_id0, override_item_lot_param_id0,
                    override_item_lot_event_flag_id1, override_item_lot_param_id1),
            },
        }
    }
}

structs! {
    pub struct AutoDrawGroup as "SoulsFormats.MSB_NR+Event+AutoDrawGroup" {
        /// Data that isn't known, as it is in the file.
        rest "Rest" (hidden): Vec<u8> = Vec::new(),
    }
}

layout! {
    AutoDrawGroup in Section {
        type_data {
            rest(rest),
        }
    }
}
