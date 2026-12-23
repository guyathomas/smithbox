//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs, NoData};
use sb_io::Vector3;

sections! { type_data, gparam_config, scene_gparam_config }

entries! {
    Parts "PARTS_PARAM_ST" version 3, names Utf16 unique offset 1,
    kind |r| u32 at 20;
    label |v| hooks::part_label(v);

    /// Common information for all concrete entities.
    pub struct Part as "SoulsFormats.MSBB+Part" {
        /// A description of the part, usually left blank.
        description "Description": String = String::new(),
        /// The name of the part.
        name "Name": String = String::from("mXXXXXX_XXXX"),
        /// Unknown; appears to count up with each instance of a model that was added.
        instance_id "InstanceID": i32 = 0,
        /// The model of the Part, corresponding to an entry in the ModelParam.
        model_name "ModelName": Option<String> = None,
        /// A path to a .sib file, presumed to be some kind of editor placeholder.
        sib_path "SibPath": String = String::new(),
        /// Location of the part.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the part, in degrees.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Scale of the part, only meaningful for map pieces and objects.
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        /// Controls when the part is visible.
        draw_groups "DrawGroups" (read_only): [u32; 8] = [4294967295; 8],
        /// Controls when the part is visible.
        disp_groups "DispGroups" (read_only): [u32; 8] = [4294967295; 8],
        backread_groups "BackreadGroups" (read_only): [u32; 8] = [4294967295; 8],
        /// Identifies the part in external files.
        entity_id "EntityID": i32 = -1,
        resident_fx_param_id "ResidentFXParamID": i32 = 0,
        lantern_id "LanternID": u8 = 0,
        lod_param_id "LodParamID": u8 = 0,
        /// Unknown. Is a BitFlag.
        point_light_shadow_source "PointLightShadowSource": bool = false,
        /// Unknown. Is a BitFlag.
        shadow_source "ShadowSource": bool = false,
        /// Unknown. Is a BitFlag.
        shadow_dest "ShadowDest": bool = false,
        /// Unknown. Is a BitFlag.
        is_shadow_only "IsShadowOnly": bool = false,
        /// Unknown. Is a BitFlag.
        draw_by_reflect_cam "DrawByReflectCam": bool = false,
        /// Unknown. Is a BitFlag.
        draw_only_reflect_cam "DrawOnlyReflectCam": bool = false,
        /// Unknown. Is a BitFlag.
        use_depth_bias_float "UseDepthBiasFloat": bool = false,
        /// Unknown. Is a BitFlag.
        disable_point_light_effect "DisablePointLightEffect": bool = false,
        unk_e0f "UnkE0F": u8 = 0,
    }

    pub enum PartData {
        /// A visible but not physical model making up the map.
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
        /// A dynamic or interactible part of the map.
        Object(ObjectBase) = 1, "Objects", "oXXXXXX_XXXX";
        /// Any living entity besides the player character.
        Enemy(EnemyBase) = 2, "Enemies", "cXXXX_XXXX";
        /// Unknown exactly what these do.
        Player(Player) = 4, "Players", "c0000_XXXX";
        /// Invisible but physical geometry.
        Collision(Collision) = 5, "Collisions", "hXXXXXX_XXXX";
        /// An AI navigation mesh.
        Navmesh(Navmesh) = 8, "Navmeshes", "nXXXXBX";
        /// A normally invisible object, either unused or for a cutscene.
        DummyObject(ObjectBase) = 9, "DummyObjects", "oXXXXXX_XXXX";
        /// A normally invisible enemy, either unused or for a cutscene.
        DummyEnemy(EnemyBase) = 10, "DummyEnemies", "cXXXX_XXXX";
        /// Attaches to an actual Collision and causes another map to be loaded when standing on it.
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXBX_XXXX";
        Other(NoData) = 4294967295, "Others", "hXXXXBX_XXXX";
    }
}

layout! {
    Part {
        offset(desc), offset(name), fields(instance_id), kind(u32), hook(part), refs(i32, Models, model_name),
        offset(sib), fields(position, rotation, scale, draw_groups, disp_groups, backread_groups), consts(i32: 0),
        offset(entity_data), offset(type_data: type_data), offset(gparam: gparam_config),
        offset(scene_gparam: scene_gparam_config),
        at(desc) {
            text(utf16, description),
        },
        at(name) {
            name(utf16),
        },
        at(sib) {
            text(utf16, sib_path), hook(part_2),
        },
        at(entity_data) {
            fields(entity_id, resident_fx_param_id), consts(i32: 0), fields(lantern_id, lod_param_id), hook(part_3),
            fields(unk_e0f),
            unless_kind(MapPiece) {
                align(8),
            },
        },
        at(type_data: type_data) {
            section(type_data),
        },
        align(8),
        at(gparam: gparam_config) {
            section(gparam_config),
        },
        at(scene_gparam: scene_gparam_config) {
            section(scene_gparam_config),
        },
    }
}

structs! {
    /// A visible but not physical model making up the map.
    pub struct MapPiece as "SoulsFormats.MSBB+Part+MapPiece" {
        /// Gparam IDs for this map piece.
        gparam_config "GparamConfig": GparamConfigStruct = GparamConfigStruct::default(),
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
    pub struct GparamConfigStruct as "SoulsFormats.MSBB+Part+GparamConfigStruct" {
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
    GparamConfigStruct {
        fields(light_set_id, fog_param_id, light_scattering_id, env_map_id), pattern(0x10, 0x00),
    }
}

structs! {
    /// Common base data for objects and dummy objects.
    pub struct ObjectBase as "SoulsFormats.MSBB+Part+ObjectBase" {
        /// Gparam IDs for this object.
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        /// Collision that controls loading of the object.
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        break_term "BreakTerm": i8 = 0,
        net_sync_type "NetSyncType": i8 = 0,
        collision_filter "CollisionFilter": bool = false,
        set_main_obj_structure_booleans "SetMainObjStructureBooleans": bool = false,
        /// Automatically playing animations; only the first is actually used, according to Pav.
        anim_ids "AnimIDs" (read_only): [i16; 4] = [-1; 4],
        /// Something to do with breakobj functionality. Possibly decides which part of a shared-map (chalice)
        /// .breakobj file to use.
        breakobj_id "BreakobjID" (read_only): [i32; 2] = [0; 2],
    }
}

layout! {
    ObjectBase in Section {
        type_data {
            consts(i32: 0, 0), refs(i32, Parts, collision_name),
            fields(break_term, net_sync_type, collision_filter, set_main_obj_structure_booleans, anim_ids,
                breakobj_id),
        }
        gparam_config {
            nested(gparam_config_struct),
        }
    }
}

structs! {
    /// Common base data for enemies and dummy enemies.
    pub struct EnemyBase as "SoulsFormats.MSBB+Part+EnemyBase" {
        /// Gparam IDs for this enemy.
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        /// ID in NPCThinkParam determining AI properties.
        think_param_id "ThinkParamID": i32 = -1,
        /// ID in NPCParam determining character properties.
        npc_param_id "NPCParamID": i32 = -1,
        /// ID of a talk ESD used by the character.
        talk_id "TalkID": i32 = -1,
        patrol_type "PatrolType": i16 = 0,
        fallback_platoon_id "FallbackPlatoonID": i16 = 0,
        /// ID in CharaInitParam determining equipment and stats for humans.
        chara_init_id "CharaInitID": i32 = -1,
        /// Collision that controls loading of the enemy.
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part+Collision")]:
            Option<String> = None,
        patrol_info_name "PatrolInfoName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Event+PatrolInfo")]:
            Option<String> = None,
        /// Regions for the enemy to patrol.
        move_point_names "MovePointNames" (read_only) [MSBReference(ReferenceType = "SoulsFormats.MSBB+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        init_anim_id "InitAnimID": i32 = 0,
        damage_anim_id "DamageAnimID": i32 = 0,
    }
}

layout! {
    EnemyBase in Section {
        type_data {
            consts(i32: 0, 0),
            fields(think_param_id, npc_param_id, talk_id, patrol_type, fallback_platoon_id, chara_init_id),
            refs(i32, Parts, collision_name), refs_in(i16, Events.PatrolInfo, patrol_info_name), consts(i16: 0),
            consts(i32: 0), refs(i16, Regions, move_point_names), fields(init_anim_id, damage_anim_id),
        }
        gparam_config {
            nested(gparam_config_struct),
        }
    }
}

structs! {
    /// Unknown exactly what these do.
    pub struct Player as "SoulsFormats.MSBB+Part+Player" {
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
    /// Invisible but physical geometry.
    pub struct Collision as "SoulsFormats.MSBB+Part+Collision" {
        /// Gparam IDs for this collision.
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        scene_gparam_config_struct "SceneGparamConfigStruct":
            SceneGparamConfigStruct = SceneGparamConfigStruct::default(),
        hit_filter_id "HitFilterID": u8 = 0,
        /// Causes sounds to be modulated when standing on the collision.
        sound_space_type "SoundSpaceType": u8 = 0,
        env_light_map_spot_index "EnvLightMapSpotIndex": i16 = 0,
        reflect_plane_height "ReflectPlaneHeight": f32 = 0.0,
        /// Controls displays of the map name on screen or the loading menu.
        map_name_id "MapNameID": i16 = -1,
        disable_start "DisableStart": bool = false,
        /// Determines if enemy think will use dark and pitch dark eye distances.
        map_visibility_type "MapVisibilityType": u8 = 0,
        /// If set, disables a bonfire when any enemy is on the collision.
        disable_bonfire_entity_id "DisableBonfireEntityID": i32 = -1,
        /// An ID used for multiplayer eligibility.
        play_region_id "PlayRegionID": i32 = 0,
        /// ID in LockCamParam determining camera properties.
        lock_cam_param_id1 "LockCamParamID1": i16 = -1,
        /// ID in LockCamParam determining camera properties.
        lock_cam_param_id2 "LockCamParamID2": i16 = -1,
    }
}

layout! {
    Collision in Section {
        type_data {
            fields(hit_filter_id, sound_space_type, env_light_map_spot_index, reflect_plane_height, map_name_id,
                disable_start, map_visibility_type, disable_bonfire_entity_id, play_region_id, lock_cam_param_id1,
                lock_cam_param_id2),
        }
        gparam_config {
            nested(gparam_config_struct),
        }
        scene_gparam_config {
            nested(scene_gparam_config_struct),
        }
    }
}

structs! {
    pub struct SceneGparamConfigStruct as "SoulsFormats.MSBB+Part+SceneGparamConfigStruct" {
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
    SceneGparamConfigStruct {
        fields(shadow_param_id, dof_glare_quality_id, tone_map_id, dof_id, bloom_id, color_grading_id),
        consts(i32: 0, 0, 0, 0),
        fields(feedback_blur_id, motion_blur_id, anti_alias_id, ssao_id, light_shaft_id, event_ids, transition_time),
        consts(i32: 0, 0, 0),
    }
}

structs! {
    /// An AI navigation mesh.
    pub struct Navmesh as "SoulsFormats.MSBB+Part+Navmesh" {
    }
}

layout! {
    Navmesh in Section {
        type_data {
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// Attaches to an actual Collision and causes another map to be loaded when standing on it.
    pub struct ConnectCollision as "SoulsFormats.MSBB+Part+ConnectCollision" {
        /// The collision which will load another map.
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSBB+Part+Collision")]:
            Option<String> = None,
        /// Four bytes specifying the map ID to load.
        map_id "MapID" (private_set): [u8; 4] = [10, 2, 0, 0],
    }
}

layout! {
    ConnectCollision in Section {
        type_data {
            refs(i32, Parts.Collision, collision_name), fields(map_id), consts(i32: 0, 0),
        }
    }
}
