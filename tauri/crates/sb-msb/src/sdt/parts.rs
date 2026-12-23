//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { unk1, unk2, type_data, gparam_config, scene_gparam_config, unk7 }

entries! {
    Parts "PARTS_PARAM_ST" version 35, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// Common data for all types of part.
    pub struct Part as "SoulsFormats.MSBS+Part" {
        /// The name of this entry.
        name "Name": String = String::from("mXXXXXX_XXXX"),
        /// The model used by this part; requires an entry in ModelParam.
        model_name "ModelName": Option<String> = None,
        model_index "ModelIndex": i32 = 0,
        /// A path to a .sib file, presumably some kind of editor placeholder.
        sib_path "SibPath": String = String::new(),
        /// Location of the part.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the part.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Scale of the part; only works for map pieces and objects.
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        /// Identifies the part in event scripts.
        entity_id "EntityID": i32 = -1,
        unk_e04 "UnkE04": u8 = 0,
        unk_e05 "UnkE05": u8 = 0,
        unk_e06 "UnkE06": u8 = 0,
        lantern_id "LanternID": u8 = 0,
        lod_param_id "LodParamID": u8 = 0,
        unk_e09 "UnkE09": u8 = 0,
        is_point_light_shadow_src "IsPointLightShadowSrc": bool = false,
        unk_e0b "UnkE0B": u8 = 0,
        is_shadow_src "IsShadowSrc": bool = false,
        is_static_shadow_src "IsStaticShadowSrc": u8 = 0,
        is_cascade3_shadow_src "IsCascade3ShadowSrc": u8 = 0,
        unk_e0f "UnkE0F": u8 = 0,
        unk_e10 "UnkE10": u8 = 0,
        is_shadow_dest "IsShadowDest": bool = false,
        is_shadow_only "IsShadowOnly": bool = false,
        draw_by_reflect_cam "DrawByReflectCam": bool = false,
        draw_only_reflect_cam "DrawOnlyReflectCam": bool = false,
        enable_on_above_shadow "EnableOnAboveShadow": u8 = 0,
        disable_point_light_effect "DisablePointLightEffect": bool = false,
        unk_e17 "UnkE17": u8 = 0,
        unk_e18 "UnkE18": i32 = 0,
        /// Allows multiple parts to be identified by the same entity ID.
        entity_group_ids "EntityGroupIDs": [i32; 8] = [-1; 8],
        unk_e3c "UnkE3C": i32 = 0,
        unk_e40 "UnkE40": i32 = 0,
    }

    pub enum PartData {
        /// Fixed visual geometry.
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
        /// A dynamic or interactible element in the map.
        Object(Object) = 1, "Objects", "oXXXXXX_XXXX";
        /// Any non-player character.
        Enemy(Enemy) = 2, "Enemies", "cXXXX_XXXX";
        /// A spawn point for the player, or something.
        Player(Player) = 4, "Players", "c0000_XXXX";
        /// Invisible but physical geometry.
        Collision(Collision) = 5, "Collisions", "hXXXXXX";
        /// An object that either isn't used, or is used for a cutscene.
        DummyObject(DummyObject) = 9, "DummyObjects", "oXXXXXX_XXXX";
        /// An enemy that either isn't used, or is used for a cutscene.
        DummyEnemy(DummyEnemy) = 10, "DummyEnemies", "cXXXX_XXXX";
        /// References an actual collision and causes another map to be loaded while on it.
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXXX_XXXX";
    }
}

layout! {
    Part {
        offset(name), kind(u32), id(i32), shown_refs(i32, Models, model_name, model_index), consts(i32: 0),
        offset(sib), fields(position, rotation, scale), consts(i32: -1, -1, 0), offset(unk1: unk1),
        offset(unk2: unk2), offset(entity_data), offset(type_data), offset(gparam: gparam_config),
        offset(scene_gparam: scene_gparam_config), offset(unk7: unk7), consts(i64: 0, 0, 0),
        at(name) {
            name(utf16),
        },
        at(sib) {
            text(utf16, sib_path), align(8),
        },
        at(unk1: unk1) {
            section(unk1),
        },
        at(unk2: unk2) {
            section(unk2),
        },
        at(entity_data) {
            fields(entity_id, unk_e04, unk_e05, unk_e06, lantern_id, lod_param_id, unk_e09,
                is_point_light_shadow_src, unk_e0b, is_shadow_src, is_static_shadow_src, is_cascade3_shadow_src,
                unk_e0f, unk_e10, is_shadow_dest, is_shadow_only, draw_by_reflect_cam, draw_only_reflect_cam,
                enable_on_above_shadow, disable_point_light_effect, unk_e17, unk_e18, entity_group_ids, unk_e3c,
                unk_e40),
            pattern(0x10, 0x00), align(8),
        },
        at(type_data) {
            section(type_data),
        },
        at(gparam: gparam_config) {
            section(gparam_config),
        },
        at(scene_gparam: scene_gparam_config) {
            section(scene_gparam_config),
        },
        at(unk7: unk7) {
            section(unk7),
        },
    }
}

structs! {
    /// Fixed visual geometry.
    pub struct MapPiece as "SoulsFormats.MSBS+Part+MapPiece" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        grass_config_struct "GrassConfigStruct": GrassConfigStruct = GrassConfigStruct::default(),
    }
}

layout! {
    MapPiece in Section {
        unk1 {
            nested(display_data_struct),
        }
        type_data {
            consts(i32: 0, 0),
        }
        gparam_config {
            nested(gparam_config),
        }
        unk7 {
            nested(grass_config_struct),
        }
    }
}

structs! {
    pub struct DisplayDataStruct as "SoulsFormats.MSBS+Part+DisplayDataStruct" {
        display_groups "DisplayGroups" (private_set): [u32; 8] = [0; 8],
        draw_groups "DrawGroups" (private_set): [u32; 8] = [0; 8],
        collision_mask "CollisionMask" (private_set): [u32; 32] = [0; 32],
        condition1 "Condition1": u8 = 0,
        condition2 "Condition2": u8 = 0,
    }
}

layout! {
    DisplayDataStruct {
        fields(display_groups, draw_groups, collision_mask, condition1, condition2), consts(i16: 0),
        pattern(0xC0, 0x00),
    }
}

structs! {
    /// Gparam value IDs for various part types.
    pub struct GparamConfig as "SoulsFormats.MSBS+Part+GparamConfig" {
        /// ID of the value set from LightSet ParamEditor to use.
        light_set_id "LightSetID": i32 = 0,
        /// ID of the value set from FogParamEditor to use.
        fog_param_id "FogParamID": i32 = 0,
        /// ID of the value set from LightScattering : ParamEditor to use.
        light_scattering_id "LightScatteringID": i32 = 0,
        /// ID of the value set from Env Map:Editor to use.
        env_map_id "EnvMapID": i32 = 0,
    }
}

layout! {
    GparamConfig {
        fields(light_set_id, fog_param_id, light_scattering_id, env_map_id), pattern(0x10, 0x00),
    }
}

structs! {
    pub struct GrassConfigStruct as "SoulsFormats.MSBS+Part+GrassConfigStruct" {
        grass_type_param_id0 "GrassTypeParamID0" [MSBParamReference(ParamName = "GrassTypeParam")]: i32 = 0,
        grass_type_param_id1 "GrassTypeParamID1" [MSBParamReference(ParamName = "GrassTypeParam")]: i32 = 0,
        /// ID in GrassTypeParam determining properties of dynamic grass on a map piece.
        grass_type_param_id2 "GrassTypeParamID2" [MSBParamReference(ParamName = "GrassTypeParam")]: i32 = 0,
        grass_type_param_id3 "GrassTypeParamID3" [MSBParamReference(ParamName = "GrassTypeParam")]: i32 = 0,
        grass_type_param_id4 "GrassTypeParamID4" [MSBParamReference(ParamName = "GrassTypeParam")]: i32 = 0,
        grass_type_param_id5 "GrassTypeParamID5" [MSBParamReference(ParamName = "GrassTypeParam")]: i32 = 0,
    }
}

layout! {
    GrassConfigStruct {
        fields(grass_type_param_id0, grass_type_param_id1, grass_type_param_id2, grass_type_param_id3,
            grass_type_param_id4, grass_type_param_id5),
        consts(i32: -1, 0),
    }
}

structs! {
    /// A dynamic or interactible element in the map.
    pub struct Object as "SoulsFormats.MSBS+Part+Object" {
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        /// Reference to a map piece or collision; believed to determine when the object is loaded.
        obj_part_name1 "ObjPartName1" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]:
            Option<String> = None,
        obj_part_index1 "ObjPartIndex1": i32 = 0,
        break_term "BreakTerm": u8 = 0,
        net_sync_type "NetSyncType": bool = false,
        unk_t0e "UnkT0E": u8 = 0,
        set_main_obj_structure_booleans "SetMainObjStructureBooleans": bool = false,
        anim_id "AnimID": i16 = 0,
        model_sfx_param_relative_id "ModelSfxParamRelativeID": i16 = 0,
        unk_t1a "UnkT1A": i16 = 0,
        /// Reference to a collision; believed to be involved with loading when grappling to the object.
        obj_part_name2 "ObjPartName2" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision")]:
            Option<String> = None,
        obj_part_index2 "ObjPartIndex2": i32 = 0,
        /// Reference to a collision; believed to be involved with loading when grappling to the object.
        obj_part_name3 "ObjPartName3" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision")]:
            Option<String> = None,
        obj_part_index3 "ObjPartIndex3": i32 = 0,
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
    }
}

layout! {
    Object in Section {
        unk1 {
            nested(display_data_struct),
        }
        type_data {
            consts(i32: 0, 0), shown_refs(i32, Parts, obj_part_name1, obj_part_index1),
            fields(break_term, net_sync_type, unk_t0e, set_main_obj_structure_booleans, anim_id), consts(i16: -1),
            consts(i32: -1), fields(model_sfx_param_relative_id, unk_t1a), consts(i32: -1),
            shown_refs(i32, Parts, obj_part_name2, obj_part_index2),
            shown_refs(i32, Parts, obj_part_name3, obj_part_index3),
        }
        gparam_config {
            nested(gparam_config),
        }
    }
}

structs! {
    /// Any non-player character.
    pub struct Enemy as "SoulsFormats.MSBS+Part+Enemy" {
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        /// An ID in NPCThinkParam that determines the enemy's AI characteristics.
        think_param_id "ThinkParamID": i32 = -1,
        /// An ID in NPCParam that determines a variety of enemy properties.
        npc_param_id "NPCParamID": i32 = -1,
        /// Unknown; previously talk ID, now always 0 or 1 except for the Memorial Mob in Senpou.
        unk_t10 "UnkT10": i32 = -1,
        platoon_id "PlatoonID": i16 = 0,
        /// An ID in CharaInitParam that determines a human's inventory and stats.
        chara_init_id "CharaInitID": i32 = -1,
        /// Should reference the collision the enemy starts on.
        collision_part_name "CollisionPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision")]:
            Option<String> = None,
        collision_part_index "CollisionPartIndex": i32 = 0,
        /// References which PatrolInfo index to use for patrol information.
        walk_route_name "WalkRouteName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Event+PatrolInfo")]:
            Option<String> = None,
        walk_route_index "WalkRouteIndex": i16 = 0,
        /// Enum that refers to an animation ID to use.
        init_anim_id_type "InitAnimIDType": i16 = 0,
        unk_t24 "UnkT24": i32 = 0,
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        event_flag_id "EventFlagID": i32 = -1,
        event_flag_compare_state "EventFlagCompareState": i32 = 0,
        unk_t48 "UnkT48": i32 = 0,
        unk_t4c "UnkT4C": i32 = 0,
        unk_t50 "UnkT50": i32 = 0,
        unk_t78 "UnkT78": i32 = 0,
        unk_t84 "UnkT84": f32 = 0.0,
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
    }
}

layout! {
    Enemy in Section {
        unk1 {
            nested(display_data_struct),
        }
        type_data {
            consts(i32: 0, 0), fields(think_param_id, npc_param_id, unk_t10), consts(i16: 0),
            fields(platoon_id, chara_init_id), shown_refs(i32, Parts, collision_part_name, collision_part_index),
            shown_refs(i16, Events.PatrolInfo, walk_route_name, walk_route_index), fields(init_anim_id_type, unk_t24),
            pattern(0x10, 0xFF), fields(backup_event_anim_id), consts(i32: -1),
            fields(event_flag_id, event_flag_compare_state, unk_t48, unk_t4c, unk_t50), consts(i32: 1, -1, 1),
            pattern(0x18, 0x00), fields(unk_t78), consts(i32: 0, 0), fields(unk_t84),
            repeat(5) {
                consts(i32: -1), consts(i16: -1, 10),
            },
            pattern(0x10, 0x00),
        }
        gparam_config {
            nested(gparam_config),
        }
    }
}

structs! {
    /// A spawn point for the player, or something.
    pub struct Player as "SoulsFormats.MSBS+Part+Player" {
    }
}

layout! {
    Player in Section {
        type_data {
            pattern(0x10, 0x00),
        }
    }
}

structs! {
    /// Invisible but physical geometry.
    pub struct Collision as "SoulsFormats.MSBS+Part+Collision" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        display_group_struct "DisplayGroupStruct": DisplayGroupStruct = DisplayGroupStruct::default(),
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        scene_gparam_config "SceneGparamConfig": SceneGparamConfig = SceneGparamConfig::default(),
        hit_filter_id "HitFilterID": u8 = 0,
        /// Adds reverb to sounds while on this collision to simulate echoes.
        sound_space_type "SoundSpaceType": u8 = 0,
        reflect_plane_height "ReflectPlaneHeight": f32 = 0.0,
        /// Determines the text to display for map popups and save files.
        map_name_id "MapNameID": i16 = 0,
        disable_start "DisableStart": bool = false,
        unk_t17 "UnkT17": u8 = 0,
        /// If not -1, the bonfire with this ID will be disabled when enemies are on this collision.
        disable_bonfire_entity_id "DisableBonfireEntityID": i32 = -1,
        unk_t24 "UnkT24": u8 = 0,
        unk_t25 "UnkT25": u8 = 0,
        unk_t26 "UnkT26": u8 = 0,
        /// Should alter visibility while on this collision, but doesn't seem to do much.
        map_visibility "MapVisibility": u8 = 0,
        /// Used to determine invasion eligibility.
        play_region_id "PlayRegionID": i32 = 0,
        /// Alters camera properties while on this collision.
        lock_cam_param_id "LockCamParamID": i16 = 0,
        unk_t3c "UnkT3C": i32 = 0,
        unk_t40 "UnkT40": i32 = 0,
        unk_t44 "UnkT44": f32 = 0.0,
        unk_t48 "UnkT48": f32 = 0.0,
        unk_t4c "UnkT4C": i32 = 0,
        unk_t50 "UnkT50": f32 = 0.0,
        unk_t54 "UnkT54": f32 = 0.0,
    }
}

layout! {
    Collision in Section {
        unk1 {
            nested(display_data_struct),
        }
        unk2 {
            nested(display_group_struct),
        }
        type_data {
            fields(hit_filter_id, sound_space_type), consts(i16: 0), fields(reflect_plane_height),
            consts(i32: -1, -1, -1), fields(map_name_id, disable_start, unk_t17, disable_bonfire_entity_id),
            consts(i32: -1, -1), fields(unk_t24, unk_t25, unk_t26, map_visibility, play_region_id, lock_cam_param_id),
            consts(i16: -1), consts(i32: -1, -1, -1),
            fields(unk_t3c, unk_t40, unk_t44, unk_t48, unk_t4c, unk_t50, unk_t54), consts(i32: 0, 0),
        }
        gparam_config {
            nested(gparam_config),
        }
        scene_gparam_config {
            nested(scene_gparam_config),
        }
    }
}

structs! {
    pub struct DisplayGroupStruct as "SoulsFormats.MSBS+Part+DisplayGroupStruct" {
        condition "Condition": i32 = 0,
        disp_groups "DispGroups" (private_set): [i32; 8] = [0; 8],
        unk24 "Unk24": i16 = 0,
        unk26 "Unk26": i16 = 0,
    }
}

layout! {
    DisplayGroupStruct {
        fields(condition, disp_groups, unk24, unk26), pattern(0x20, 0x00),
    }
}

structs! {
    /// Unknown; sceneGParam Struct according to Pav.
    pub struct SceneGparamConfig as "SoulsFormats.MSBS+Part+SceneGparamConfig" {
        event_ids "EventIDs" (private_set): [i8; 4] = [0; 4],
        /// Amount of time it takes for GParam to transition (in seconds). -1 = Some default time.
        transition_time "TransitionTime": f32 = 0.0,
    }
}

layout! {
    SceneGparamConfig {
        pattern(0x3C, 0x00), fields(event_ids, transition_time), consts(i32: 0, 0, 0),
    }
}

structs! {
    /// An object that either isn't used, or is used for a cutscene.
    pub struct DummyObject as "SoulsFormats.MSBS+Part+DummyObject" {
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        /// Reference to a map piece or collision; believed to determine when the object is loaded.
        obj_part_name1 "ObjPartName1" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part")]:
            Option<String> = None,
        obj_part_index1 "ObjPartIndex1": i32 = 0,
        break_term "BreakTerm": u8 = 0,
        net_sync_type "NetSyncType": bool = false,
        unk_t0e "UnkT0E": u8 = 0,
        set_main_obj_structure_booleans "SetMainObjStructureBooleans": bool = false,
        anim_id "AnimID": i16 = 0,
        model_sfx_param_relative_id "ModelSfxParamRelativeID": i16 = 0,
        unk_t1a "UnkT1A": i16 = 0,
        /// Reference to a collision; believed to be involved with loading when grappling to the object.
        obj_part_name2 "ObjPartName2" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision")]:
            Option<String> = None,
        obj_part_index2 "ObjPartIndex2": i32 = 0,
        /// Reference to a collision; believed to be involved with loading when grappling to the object.
        obj_part_name3 "ObjPartName3" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision")]:
            Option<String> = None,
        obj_part_index3 "ObjPartIndex3": i32 = 0,
    }
}

layout! {
    DummyObject in Section {
        type_data {
            consts(i32: 0, 0), shown_refs(i32, Parts, obj_part_name1, obj_part_index1),
            fields(break_term, net_sync_type, unk_t0e, set_main_obj_structure_booleans, anim_id), consts(i16: -1),
            consts(i32: -1), fields(model_sfx_param_relative_id, unk_t1a), consts(i32: -1),
            shown_refs(i32, Parts, obj_part_name2, obj_part_index2),
            shown_refs(i32, Parts, obj_part_name3, obj_part_index3),
        }
        gparam_config {
            nested(gparam_config),
        }
    }
}

structs! {
    /// An enemy that either isn't used, or is used for a cutscene.
    pub struct DummyEnemy as "SoulsFormats.MSBS+Part+DummyEnemy" {
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        /// An ID in NPCThinkParam that determines the enemy's AI characteristics.
        think_param_id "ThinkParamID": i32 = -1,
        /// An ID in NPCParam that determines a variety of enemy properties.
        npc_param_id "NPCParamID": i32 = -1,
        /// Unknown; previously talk ID, now always 0 or 1 except for the Memorial Mob in Senpou.
        unk_t10 "UnkT10": i32 = -1,
        platoon_id "PlatoonID": i16 = 0,
        /// An ID in CharaInitParam that determines a human's inventory and stats.
        chara_init_id "CharaInitID": i32 = -1,
        /// Should reference the collision the enemy starts on.
        collision_part_name "CollisionPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision")]:
            Option<String> = None,
        collision_part_index "CollisionPartIndex": i32 = 0,
        /// References which PatrolInfo index to use for patrol information.
        walk_route_name "WalkRouteName" [MSBReference(ReferenceType = "SoulsFormats.MSBS+Event+PatrolInfo")]:
            Option<String> = None,
        walk_route_index "WalkRouteIndex": i16 = 0,
        /// Enum that refers to an animation ID to use.
        init_anim_id_type "InitAnimIDType": i16 = 0,
        unk_t24 "UnkT24": i32 = 0,
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        event_flag_id "EventFlagID": i32 = -1,
        event_flag_compare_state "EventFlagCompareState": i32 = 0,
        unk_t48 "UnkT48": i32 = 0,
        unk_t4c "UnkT4C": i32 = 0,
        unk_t50 "UnkT50": i32 = 0,
        unk_t78 "UnkT78": i32 = 0,
        unk_t84 "UnkT84": f32 = 0.0,
    }
}

layout! {
    DummyEnemy in Section {
        type_data {
            consts(i32: 0, 0), fields(think_param_id, npc_param_id, unk_t10), consts(i16: 0),
            fields(platoon_id, chara_init_id), shown_refs(i32, Parts, collision_part_name, collision_part_index),
            shown_refs(i16, Events.PatrolInfo, walk_route_name, walk_route_index), fields(init_anim_id_type, unk_t24),
            pattern(0x10, 0xFF), fields(backup_event_anim_id), consts(i32: -1),
            fields(event_flag_id, event_flag_compare_state, unk_t48, unk_t4c, unk_t50), consts(i32: 1, -1, 1),
            pattern(0x18, 0x00), fields(unk_t78), consts(i32: 0, 0), fields(unk_t84),
            repeat(5) {
                consts(i32: -1), consts(i16: -1, 10),
            },
            pattern(0x10, 0x00),
        }
        gparam_config {
            nested(gparam_config),
        }
    }
}

structs! {
    /// References an actual collision and causes another map to be loaded while on it.
    pub struct ConnectCollision as "SoulsFormats.MSBS+Part+ConnectCollision" {
        display_group_struct "DisplayGroupStruct": DisplayGroupStruct = DisplayGroupStruct::default(),
        /// The collision part to attach to.
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSBS+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        collision_index "CollisionIndex": i32 = 0,
        /// The map to load when on this collision.
        map_id "MapID" (private_set): [u8; 4] = [0; 4],
    }
}

layout! {
    ConnectCollision in Section {
        unk2 {
            nested(display_group_struct),
        }
        type_data {
            shown_refs(i32, Parts.Collision, collision_name, collision_index), fields(map_id), consts(i32: 0, 0),
        }
    }
}
