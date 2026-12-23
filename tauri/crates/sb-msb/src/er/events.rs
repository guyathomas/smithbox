//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, enums, layout, sections, structs, NoData};

sections! { type_data }

entries! {
    Events "EVENT_PARAM_ST" version 73, names Utf16 unique,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// A dynamic or interactive system.
    pub struct Event as "SoulsFormats.MSBE+Event" {
        event_id "EventID": i32 = -1,
        part_name "PartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]: Option<String> = None,
        region_name "RegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]: Option<String> = None,
        /// Identifies the Event in event scripts.
        entity_id "EntityID": u32 = 0,
        unk14 "Unk14": i32 = 0,
        map_id "MapID": i32 = 0,
        unk_e0c "UnkE0C": u8 = 0,
        /// Unknown. The game reads it as a byte.
        unk_s04 "UnkS04": u8 = 0,
        /// Unknown; not read by the game.
        unk_s05 "UnkS05": u8 = 0,
        /// Unknown; not read by the game.
        unk_s06 "UnkS06": u8 = 0,
        /// Unknown; not read by the game.
        unk_s07 "UnkS07": u8 = 0,
        unk_s08 "UnkS08": i32 = 0,
        unk_s0c "UnkS0C": i32 = 0,
        /// The name of this entry.
        name "Name": String = String::from("Event: Treasure"),
        /// "Other" events, which are likely unused, seem to have no logic to their ID, so we store it
        other_id "OtherID" (hidden): i32 = -1,
    }

    pub enum EventData {
        /// An item pickup in the open or inside a container. On map load the lot's items are placed as one grouped
        /// pickup at the treasure part; a chest's ObjAct on the same part enables a disabled one.
        Treasure(Treasure) = 4, "Treasures", "Event: Treasure";
        /// An enemy spawner. It reuses its own enemy parts: dead (or not yet spawned) parts are warped to a spawn
        /// region and revived. Runtime steps: Check (every 1-2 s) -> Wait (interval) -> Regist (batch size) ->
        /// Recovery (one spawn per spawn delay) -> Check.
        Generator(Generator) = 5, "Generators", "Event: Generator";
        /// An interactive object.
        ObjAct(ObjAct) = 7, "ObjActs", "Event: ObjAct";
        Navmesh(Navmesh) = 10, "Navmeshes", "Event: Navmesh";
        /// A fake multiplayer interaction where the player goes to an NPC's world.
        PseudoMultiplayer(PseudoMultiplayer) = 12, "PseudoMultiplayers", "Event: PseudoMultiplayer";
        PlatoonInfo(PlatoonInfo) = 15, "PlatoonInfo", "Event: PlatoonInfo";
        PatrolInfo(PatrolInfo) = 20, "PatrolInfo", "Event: PatrolInfo";
        Mount(Mount) = 21, "Mounts", "Event: Mount";
        SignPool(SignPool) = 23, "SignPools", "Event: SignPool";
        RetryPoint(RetryPoint) = 24, "RetryPoints", "Event: RetryPoint";
        OnlinePseudoMultiplayer(OnlinePseudoMultiplayer) = 25, "OnlinePseudoMultiplayers",
            "Event: OnlinePseudoMultiplayer";
        Other(NoData) = 4294967295, "Others", "Event: Other";
    }
}

layout! {
    Event {
        offset(name), fields(event_id), kind(u32), own_id(i32, other_id), one_of(i32, unk14, [0, 1]),
        offset(base_data), offset(type_data: type_data), offset(unk3),
        at(name) {
            name(utf16), align(8),
        },
        at(base_data) {
            refs(i32, Parts, part_name), refs(i32, Regions, region_name), fields(entity_id, unk_e0c),
            consts(u8: 0, 0, 0),
        },
        at(type_data: type_data) {
            section(type_data),
        },
        when_kind(PseudoMultiplayer) {
            align(4),
        },
        when_kind(OnlinePseudoMultiplayer) {
            align(4),
        },
        unless_kind(PseudoMultiplayer, OnlinePseudoMultiplayer) {
            align(8),
        },
        at(unk3) {
            fields(map_id, unk_s04, unk_s05, unk_s06, unk_s07, unk_s08, unk_s0c), consts(i32: 0, 0, 0, 0), align(8),
            when_kind(OnlinePseudoMultiplayer) {
                align(8),
            },
        },
    }
}

structs! {
    /// An item pickup in the open or inside a container. On map load the lot's items are placed as one grouped pickup
    /// at the treasure part; a chest's ObjAct on the same part enables a disabled one.
    pub struct Treasure as "SoulsFormats.MSBE+Event+Treasure" {
        /// The part the pickup is placed at (an Asset or DummyAsset in retail).
        treasure_part_name "TreasurePartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
        /// The ItemLotParam_map row to be given; no pickup is placed when the row doesn't exist.
        item_lot_id "ItemLotID": i32 = -1,
        /// If not -1, an ActionButtonParam row for the prompt; the pickup is then placed at that row's region instead
        /// of the part's origin.
        action_button_id "ActionButtonID": i32 = -1,
        /// Player animation to play when taking this treasure; -1 for the default.
        pickup_anim_id "PickupAnimID": i32 = -1,
        /// Container type, not a bool: 0 corpse or loose, 1 chest, 2 item glow (names from retail use).
        in_chest "InChest": u8 = 0,
        /// If nonzero, the pickup is placed disabled (hidden, can't be taken) until enabled, e.g. by a chest's ObjAct
        /// opening.
        start_disabled "StartDisabled": u8 = 0,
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
    /// and revived. Runtime steps: Check (every 1-2 s) -> Wait (interval) -> Regist (batch size) -> Recovery (one
    /// spawn per spawn delay) -> Check.
    pub struct Generator as "SoulsFormats.MSBE+Event+Generator" {
        /// Most of the generator's parts that may be alive at once.
        max_num "MaxNum": u8 = 1,
        /// 2 = starts disabled until EMEVD Set Generator State enables it; 3 = spawns only when EMEVD Invoke Enemy
        /// Generator runs; any other value (1 in retail) = spawns on its own.
        gen_type "GenType": i8 = 0,
        /// Total spawns over the generator's life (the initial parts don't count); negative = unlimited.
        limit_num "LimitNum": i16 = -1,
        /// Fewest parts spawned per batch; clamped to MaxNum minus the parts alive.
        min_gen_num "MinGenNum": i16 = 1,
        /// Most parts spawned per batch (inclusive); at or below MinGenNum, MinGenNum is used.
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
        spawn_region_names "SpawnRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        /// The enemy parts the generator spawns and revives. Held-back parts go first, then the dead part farthest
        /// from the player.
        spawn_part_names "SpawnPartNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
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
    pub struct ObjAct as "SoulsFormats.MSBE+Event+ObjAct" {
        /// Unknown why objacts need an extra entity ID.
        obj_act_entity_id "ObjActEntityID": u32 = 0,
        /// The part to be interacted with.
        obj_act_part_name "ObjActPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
        /// A row in ObjActParam.
        obj_act_id "ObjActID": i32 = -1,
        state_type "StateType": u8 = 0,
        event_flag_id "EventFlagID": u32 = 0,
    }
}

layout! {
    ObjAct in Section {
        type_data {
            fields(obj_act_entity_id), refs(i32, Parts, obj_act_part_name), fields(obj_act_id, state_type),
            consts(u8: 0), consts(i16: 0), fields(event_flag_id), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    pub struct Navmesh as "SoulsFormats.MSBE+Event+Navmesh" {
        navmesh_region_name "NavmeshRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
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
    /// A fake multiplayer interaction where the player goes to an NPC's world.
    pub struct PseudoMultiplayer as "SoulsFormats.MSBE+Event+PseudoMultiplayer" {
        /// The NPC whose world you're entering.
        host_entity_id "HostEntityID": u32 = 0,
        /// Set when inside the event's region, unset when outside it.
        event_flag_id "EventFlagID": u32 = 0,
        activate_goods_id "ActivateGoodsID" [MSBParamReference(ParamName = "EquipParamGoods")]: i32 = -1,
        /// The ceremony ID.
        ceremony_id "CeremonyID": u32 = 20,
        /// The entity ID of the invasion point.
        invasion_point_entity_id "InvasionPointEntityID": u32 = 0,
        /// The type of ceremony.
        ceremony_type "CeremonyType": CeremonyType = CeremonyType(0),
        /// Npc type to use as field in NetworkMsgParam.
        network_msg_npc_type "NetworkMsgNpcType": i8 = -1,
        /// The map ID for event text.
        event_text_for_map_id "EventTextForMapID": i32 = -1,
        /// A reference to a row in CeremonyParam.
        ceremony_param_id "CeremonyParamID" [MSBParamReference(ParamName = "Ceremony")]: i32 = -1,
        /// A reference to a row in RoleParam that overrides default role.
        role_param_id_override "RoleParamIDOverride" [MSBParamReference(ParamName = "RoleParam")]: i32 = -1,
    }
}

layout! {
    PseudoMultiplayer in Section {
        type_data {
            fields(host_entity_id, event_flag_id, activate_goods_id, ceremony_id, invasion_point_entity_id,
                ceremony_type, network_msg_npc_type),
            consts(u8: 0, 0), fields(event_text_for_map_id, ceremony_param_id, role_param_id_override),
        }
    }
}

structs! {
    pub struct PlatoonInfo as "SoulsFormats.MSBE+Event+PlatoonInfo" {
        platoon_id_script_activate "PlatoonIDScriptActivate": i32 = 0,
        /// The initial reflect state of the platoon; 0 or 1 in retail. AI scripts change it later with the platoon
        /// Lua function SetReflectState.
        state "State": u8 = 0,
        /// The initial value of the platoon's enable-deactive-move flag (0 or 1), which AI scripts change later with
        /// the platoon Lua function SetEnableDeactiveMove. 1 on two retail platoons.
        enable_deactive_move "EnableDeactiveMove": u8 = 0,
        /// Unknown; not read by the game.
        unk_t06 "UnkT06": u8 = 0,
        /// If set, the characters in MemberEntityIDs also join the platoon. 0 in retail.
        use_member_entity_ids "UseMemberEntityIDs": u8 = 0,
        /// Entity IDs of characters that join the platoon when UseMemberEntityIDs is set; 10000 is the player, 0 or
        /// -1 for none.
        member_entity_ids "MemberEntityIDs": [i32; 2] = [0; 2],
        /// The enemies in the platoon.
        group_parts_names "GroupPartsNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            [Option<String>; 32] = [const { None }; 32],
    }
}

layout! {
    PlatoonInfo in Section {
        type_data {
            fields(platoon_id_script_activate, state, enable_deactive_move, unk_t06, use_member_entity_ids,
                member_entity_ids),
            refs(i32, Parts, group_parts_names),
        }
    }
}

structs! {
    pub struct PatrolInfo as "SoulsFormats.MSBE+Event+PatrolInfo" {
        /// Determines patrol behavior. 0 = return to first region on loop, 1 = go through list backwards on loop,
        /// etc.
        patrol_type "PatrolType": u8 = 0,
        /// If set (always, in retail), all 64 walk regions are used; otherwise only the first 24.
        use_all_walk_regions "UseAllWalkRegions": u8 = 1,
        walk_region_names "WalkRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
            [Option<String>; 64] = [const { None }; 64],
    }
}

layout! {
    PatrolInfo in Section {
        type_data {
            fields(patrol_type), consts(u8: 0, 0), fields(use_all_walk_regions), consts(i32: -1, 0, 0),
            refs(i16, Regions, walk_region_names),
        }
    }
}

structs! {
    pub struct Mount as "SoulsFormats.MSBE+Event+Mount" {
        rider_part_name "RiderPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
        mount_part_name "MountPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
    }
}

layout! {
    Mount in Section {
        type_data {
            refs(i32, Parts, rider_part_name, mount_part_name),
        }
    }
}

structs! {
    pub struct SignPool as "SoulsFormats.MSBE+Event+SignPool" {
        sign_part_name "SignPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
        sign_puddle_param_id "SignPuddleParamID": i32 = 0,
    }
}

layout! {
    SignPool in Section {
        type_data {
            refs(i32, Parts, sign_part_name), fields(sign_puddle_param_id), consts(i32: 0, 0),
        }
    }
}

structs! {
    pub struct RetryPoint as "SoulsFormats.MSBE+Event+RetryPoint" {
        /// The asset name that the stake is represented by.
        retry_part_name "RetryPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
        /// Flag that must be set for stake to be available.
        trigger_event_flag_id "TriggerEventFlagID": u32 = 0,
        /// The distance at which the retry point is active (only used if no retry region is set).
        retry_distance "RetryDistance": f32 = 0.0,
        /// The region in which the retry point is active.
        retry_region_name "RetryRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
            Option<String> = None,
    }
}

layout! {
    RetryPoint in Section {
        type_data {
            refs(i32, Parts, retry_part_name), fields(trigger_event_flag_id, retry_distance),
            refs(i16, Regions, retry_region_name), consts(i16: 0),
        }
    }
}

structs! {
    pub struct OnlinePseudoMultiplayer as "SoulsFormats.MSBE+Event+OnlinePseudoMultiplayer" {
        host_entity_id "HostEntityID": u32 = 0,
        event_flag_id "EventFlagID": u32 = 0,
        activate_goods_id "ActivateGoodsID" [MSBParamReference(ParamName = "EquipParamGoods")]: i32 = -1,
        ceremony_id "CeremonyID": u32 = 20,
        host_invasion_point_entity_id "HostInvasionPointEntityID": u32 = 0,
        guest1_invasion_point_entity_id "Guest1InvasionPointEntityID": u32 = 0,
        guest2_invasion_point_entity_id "Guest2InvasionPointEntityID": u32 = 0,
        ceremony_type "CeremonyType": CeremonyType = CeremonyType(0),
        network_msg_npc_type "NetworkMsgNpcType": i8 = -1,
        event_text_for_map_id "EventTextForMapID": i32 = -1,
        ceremony_param_id "CeremonyParamID" [MSBParamReference(ParamName = "Ceremony")]: i32 = -1,
        role_param_id_override "RoleParamIDOverride" [MSBParamReference(ParamName = "RoleParam")]: i32 = -1,
    }
}

layout! {
    OnlinePseudoMultiplayer in Section {
        type_data {
            fields(host_entity_id, event_flag_id, activate_goods_id, ceremony_id, host_invasion_point_entity_id,
                guest1_invasion_point_entity_id, guest2_invasion_point_entity_id, ceremony_type,
                network_msg_npc_type),
            consts(u8: 0, 0), fields(event_text_for_map_id, ceremony_param_id, role_param_id_override),
        }
    }
}

enums! {
    pub CeremonyType: u8 as "SoulsFormats.MSBE+CeremonyType" {
        WHITE_SPIRIT "WhiteSpirit" = 0,
        INVASION_A "InvasionA" = 1,
        PHANTASM_EVENT "PhantasmEvent" = 2,
        INVASION_B "InvasionB" = 3,
    }
}
