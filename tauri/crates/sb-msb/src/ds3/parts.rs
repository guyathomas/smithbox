//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data, gparam_config, scene_gparam_config }

entries! {
    Parts "PARTS_PARAM_ST" version 3, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} : {}", v.kind().name, v.name);

    /// Any instance of some "thing" in a map.
    pub struct Part as "SoulsFormats.MSB3+Part" {
        /// The name of this part.
        name "Name": String = String::from("mXXXXXX_XXXX"),
        /// Unknown network path to a .sib file.
        sib_path "SibPath": Option<String> = None,
        /// The name of this part's model.
        model_name "ModelName": Option<String> = None,
        model_index "ModelIndex": i32 = 0,
        /// The center of the part.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// The rotation of the part.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// The scale of the part, which only really works right for map pieces.
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        /// A bitmask that determines which ceremonies the part appears in.
        map_studio_layer "MapStudioLayer": u32 = 4294967295,
        draw_groups "DrawGroups" (read_only): [u32; 8] = [4294967295; 8],
        disp_groups "DispGroups" (read_only): [u32; 8] = [4294967295; 8],
        backread_groups "BackreadGroups" (read_only): [u32; 8] = [4294967295; 8],
        /// Used to identify the part in event scripts.
        entity_id "EntityID": i32 = -1,
        /// Used to identify multiple parts with the same ID in event scripts.
        entity_groups "EntityGroups": [i32; 8] = [-1; 8],
        unk_e04 "UnkE04": i8 = 0,
        unk_e05 "UnkE05": i8 = 0,
        lantern_id "LanternID": i8 = 0,
        lod_param_id "LodParamID": i8 = 0,
        unk_e0e "UnkE0E": i8 = 0,
        point_light_shadow_source "PointLightShadowSource": bool = false,
        shadow_source "ShadowSource": bool = false,
        shadow_dest "ShadowDest": bool = false,
        is_shadow_only "IsShadowOnly": bool = false,
        draw_by_reflect_cam "DrawByReflectCam": bool = false,
        draw_only_reflect_cam "DrawOnlyReflectCam": bool = false,
        use_depth_bias_float "UseDepthBiasFloat": bool = false,
        disable_point_light_effect "DisablePointLightEffect": bool = false,
        unk_e18 "UnkE18": i32 = 0,
    }

    pub enum PartData {
        /// A static model making up the map.
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
        /// Any dynamic object such as elevators, crates, ladders, etc.
        Object(ObjectBase) = 1, "Objects", "oXXXXXX_XXXX";
        /// Any non-player character, not necessarily hostile.
        Enemy(EnemyBase) = 2, "Enemies", "cXXXX_XXXX";
        /// A player spawn point.
        Player(Player) = 4, "Players", "c0000_XXXX";
        /// An invisible collision mesh, also used for death planes.
        Collision(Collision) = 5, "Collisions", "hXXXXXX";
        /// An object that is either unused, or used for a cutscene.
        DummyObject(ObjectBase) = 9, "DummyObjects", "oXXXXXX_XXXX";
        /// An enemy that is either unused, or used for a cutscene.
        DummyEnemy(EnemyBase) = 10, "DummyEnemies", "cXXXX_XXXX";
        /// Determines which collision parts load other maps.
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXXX_XXXX";
    }
}

layout! {
    Part {
        offset(name), kind(u32), id(i32), shown_refs(i32, Models, model_name, model_index), consts(i32: 0),
        offset(sib), fields(position, rotation, scale), consts(i32: -1),
        fields(map_studio_layer, draw_groups, disp_groups, backread_groups), consts(i32: 0), offset(entity_data),
        offset(type_data), offset(gparam: gparam_config), offset(scene_gparam: scene_gparam_config),
        at(name) {
            name(utf16),
        },
        at(sib) {
            text(utf16, sib_path), hook(part),
        },
        at(entity_data) {
            fields(entity_id, unk_e04, unk_e05), consts(i16: 0), consts(i32: 0),
            fields(lantern_id, lod_param_id, unk_e0e, point_light_shadow_source, shadow_source, shadow_dest,
                is_shadow_only, draw_by_reflect_cam, draw_only_reflect_cam, use_depth_bias_float,
                disable_point_light_effect),
            consts(u8: 0), fields(unk_e18, entity_groups), consts(i32: 0), align(8),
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
    }
}

structs! {
    /// A static model making up the map.
    pub struct MapPiece as "SoulsFormats.MSB3+Part+MapPiece" {
        /// Gparam IDs for this map piece.
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
    }
}

layout! {
    MapPiece in Section {
        type_data {
            consts(i32: 0, 0),
        }
        gparam_config {
            nested(gparam_config),
        }
    }
}

structs! {
    /// Gparam value IDs for various part types.
    pub struct GparamConfig as "SoulsFormats.MSB3+Part+GparamConfig" {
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
    /// Common base data for objects and dummy objects.
    pub struct ObjectBase as "SoulsFormats.MSB3+Part+ObjectBase" {
        /// Gparam IDs for this object.
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        collision_part_index "CollisionPartIndex": i32 = 0,
        break_term "BreakTerm": u8 = 0,
        net_sync_type "NetSyncType": bool = false,
        collision_filter "CollisionFilter": bool = false,
        set_main_obj_structure_booleans "SetMainObjStructureBooleans": bool = false,
        /// Automatically playing animations; only the first is actually used, according to Pav.
        anim_ids "AnimIDs" (read_only): [i16; 4] = [-1; 4],
        /// Value added to the base ModelSfxParam ID; only the first is actually used, according to Pav.
        model_sfx_param_relative_ids "ModelSfxParamRelativeIDs" (read_only): [i16; 4] = [-1; 4],
    }
}

layout! {
    ObjectBase in Section {
        type_data {
            consts(i32: 0, 0), shown_refs(i32, Parts, collision_name, collision_part_index),
            fields(break_term, net_sync_type, collision_filter, set_main_obj_structure_booleans, anim_ids,
                model_sfx_param_relative_ids),
        }
        gparam_config {
            nested(gparam_config),
        }
    }
}

structs! {
    /// Common base data for enemies and dummy enemies.
    pub struct EnemyBase as "SoulsFormats.MSB3+Part+EnemyBase" {
        /// Gparam IDs for this enemy.
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part+Collision")]:
            Option<String> = None,
        collision_part_index "CollisionPartIndex": i32 = 0,
        /// Controls enemy AI.
        think_param_id "ThinkParamID": i32 = 0,
        /// Controls enemy stats.
        npc_param_id "NPCParamID": i32 = 0,
        /// Controls enemy speech.
        talk_id "TalkID": i32 = 0,
        /// Controls enemy equipment.
        chara_init_id "CharaInitID": i32 = 0,
        point_move_type "PointMoveType": u8 = 0,
        platoon_id "PlatoonID": i16 = 0,
        /// Walk route followed by this enemy.
        walk_route_name "WalkRouteName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Event+PatrolInfo")]:
            Option<String> = None,
        walk_route_index "WalkRouteIndex": i16 = 0,
        backup_event_anim_id "BackupEventAnimID": i32 = 0,
        unk_t78 "UnkT78": i32 = 0,
        unk_t84 "UnkT84": f32 = 0.0,
    }
}

layout! {
    EnemyBase in Section {
        type_data {
            consts(i32: 0, 0), fields(think_param_id, npc_param_id, talk_id, point_move_type), consts(u8: 0),
            fields(platoon_id, chara_init_id), shown_refs(i32, Parts, collision_name, collision_part_index),
            shown_refs(i16, Events.PatrolInfo, walk_route_name, walk_route_index), consts(i16: 0),
            consts(i32: 0, -1, -1, -1, -1), fields(backup_event_anim_id),
            consts(i32: -1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0), fields(unk_t78), consts(i32: 0, 0),
            fields(unk_t84),
            repeat(5) {
                consts(i32: -1), consts(i16: -1, 10),
            },
            consts(i32: 0, 0, 0, 0),
        }
        gparam_config {
            nested(gparam_config),
        }
    }
}

structs! {
    /// A player spawn point.
    pub struct Player as "SoulsFormats.MSB3+Part+Player" {
    }
}

layout! {
    Player in Section {
        type_data {
            consts(i32: 0, 0, 0, 0),
        }
    }
}

structs! {
    /// An invisible collision mesh, also used for death planes.
    pub struct Collision as "SoulsFormats.MSB3+Part+Collision" {
        /// Gparam IDs for this collision.
        gparam_config "GparamConfig": GparamConfig = GparamConfig::default(),
        scene_gparam_config "SceneGparamConfig": SceneGparamConfig = SceneGparamConfig::default(),
        /// Sets collision behavior. Fall collision, death collision, enemy-only collision, etc.
        hit_filter_id "HitFilterID": u8 = 8,
        /// Modifies sounds while the player is touching this collision.
        sound_space_type "SoundSpaceType": u8 = 0,
        env_light_map_spot_index "EnvLightMapSpotIndex": i16 = 0,
        reflect_plane_height "ReflectPlaneHeight": f32 = 0.0,
        map_name_id "MapNameID": i16 = -1,
        disable_start "DisableStart": bool = false,
        /// Disables a bonfire with this entity ID when an enemy is touching this collision.
        disable_bonfire_entity_id "DisableBonfireEntityID": i32 = -1,
        play_region_id "PlayRegionID": i32 = -1,
        lock_cam_id1 "LockCamID1": i16 = 0,
        lock_cam_id2 "LockCamID2": i16 = 0,
        /// Unknown. Always refers to another collision part.
        unk_hit_name "UnkHitName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part+Collision")]:
            Option<String> = None,
        unk_hit_index "UnkHitIndex": i32 = 0,
        /// ID in MapMimicryEstablishmentParam.
        chameleon_param_id "ChameleonParamID": i32 = 0,
        unk_t34 "UnkT34": u8 = 0,
        unk_t35 "UnkT35": u8 = 0,
        unk_t36 "UnkT36": u8 = 0,
        map_vis_type "MapVisType": u8 = 0,
    }
}

layout! {
    Collision in Section {
        type_data {
            fields(hit_filter_id, sound_space_type, env_light_map_spot_index, reflect_plane_height),
            consts(i32: 0, 0, 0, 0, -1, -1, -1), fields(map_name_id, disable_start), consts(u8: 0),
            fields(disable_bonfire_entity_id, chameleon_param_id),
            shown_refs(i32, Parts, unk_hit_name, unk_hit_index),
            fields(unk_t34, unk_t35, unk_t36, map_vis_type, play_region_id, lock_cam_id1, lock_cam_id2),
            consts(i32: 0, 0, 0, 0),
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
    pub struct SceneGparamConfig as "SoulsFormats.MSB3+Part+SceneGparamConfig" {
        shadow_param_id "ShadowParamID": i32 = 0,
        dof_glare_quality_id "DofGlareQualityID": i32 = 0,
        tone_map_id "ToneMapID": i32 = 0,
        dof_id "DofID": i32 = 0,
        bloom_id "BloomID": i32 = 0,
        color_grading_id "ColorGradingID": i32 = 0,
        feedback_blur_id "FeedbackBlurID": i32 = 0,
        motion_blur_id "MotionBlurID": i32 = 0,
        anti_alias_id "AntiAliasID": i32 = 0,
        ssao_id "SSAO_ID": i32 = 0,
        light_shaft_id "LightShaftID": i32 = 0,
        event_ids "EventIDs" (private_set): [i8; 4] = [0; 4],
        /// Amount of time it takes for GParam to transition (in seconds). -1 = Some default time.
        transition_time "TransitionTime": f32 = 0.0,
    }
}

layout! {
    SceneGparamConfig {
        fields(shadow_param_id, dof_glare_quality_id, tone_map_id, dof_id, bloom_id, color_grading_id),
        consts(i32: 0, 0, 0, 0),
        fields(feedback_blur_id, motion_blur_id, anti_alias_id, ssao_id, light_shaft_id, event_ids, transition_time),
        consts(i32: 0, 0, 0),
    }
}

structs! {
    /// Determines which collision parts load other maps.
    pub struct ConnectCollision as "SoulsFormats.MSB3+Part+ConnectCollision" {
        /// The name of the associated collision part.
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSB3+Part+Collision")]:
            Option<String> = None,
        collision_index "CollisionIndex": i32 = 0,
        /// The map to load when on this collision.
        map_id "MapID" (private_set): [u8; 4] = [0; 4],
    }
}

layout! {
    ConnectCollision in Section {
        type_data {
            shown_refs(i32, Parts.Collision, collision_name, collision_index), fields(map_id), consts(i32: 0, 0),
        }
    }
}
