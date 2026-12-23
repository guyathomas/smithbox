//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Parts "PARTS_PARAM_ST" version 0, names ShiftJis unique,
    kind |r| u32 at 4;
    label |v| v.kind().type_name.to_string();

    /// Common information for all concrete entities.
    pub struct Part as "SoulsFormats.MSB1+Part" {
        /// The name of this entry.
        name "Name": String = String::from("mXXXXBX"),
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
        draw_groups "DrawGroups" (read_only): [u32; 4] = [4294967295; 4],
        /// Controls when the part is visible.
        disp_groups "DispGroups" (read_only): [u32; 4] = [4294967295; 4],
        /// Identifies the part in external files.
        entity_id "EntityID": i32 = -1,
        light_id "LightID": u8 = 0,
        fog_id "FogID": u8 = 0,
        scatter_id "ScatterID": u8 = 0,
        lens_flare_id "LensFlareID": u8 = 0,
        shadow_id "ShadowID": u8 = 0,
        dof_id "DofID": u8 = 0,
        tone_map_id "ToneMapID": u8 = 0,
        tone_correct_id "ToneCorrectID": u8 = 0,
        lantern_id "LanternID": u8 = 0,
        lod_param_id "LodParamID": u8 = 0,
        is_shadow_src "IsShadowSrc": u8 = 0,
        is_shadow_dest "IsShadowDest": u8 = 0,
        is_shadow_only "IsShadowOnly": u8 = 0,
        draw_by_reflect_cam "DrawByReflectCam": u8 = 0,
        draw_only_reflect_cam "DrawOnlyReflectCam": u8 = 0,
        use_depth_bias_float "UseDepthBiasFloat": u8 = 0,
        disable_point_light_effect "DisablePointLightEffect": u8 = 0,
    }

    pub enum PartData {
        /// A visible but not physical model making up the map.
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXBX";
        /// A dynamic or interactible part of the map.
        Object(ObjectBase) = 1, "Objects", "oXXXX_XXXX";
        /// Any living entity besides the player character.
        Enemy(EnemyBase) = 2, "Enemies", "cXXXX_XXXX";
        /// Unknown exactly what these do.
        Player(Player) = 4, "Players", "c0000_XXXX";
        /// Invisible but physical geometry.
        Collision(Collision) = 5, "Collisions", "hXXXXBX";
        /// An AI navigation mesh.
        Navmesh(Navmesh) = 8, "Navmeshes", "nXXXXBX";
        /// A normally invisible object, either unused or for a cutscene.
        DummyObject(ObjectBase) = 9, "DummyObjects", "oXXXX_XXXX";
        /// A normally invisible enemy, either unused or for a cutscene.
        DummyEnemy(EnemyBase) = 10, "DummyEnemies", "cXXXX_XXXX";
        /// Attaches to an actual Collision and causes another map to be loaded when standing on it.
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXBX_XXXX";
    }
}

layout! {
    Part {
        offset(name), kind(u32), id(i32), refs(i32, Models, model_name), offset(sib),
        fields(position, rotation, scale, draw_groups, disp_groups), offset(entity_data), offset(type_data),
        consts(i32: 0),
        at(name) {
            name(shift_jis),
        },
        at(sib) {
            text(shift_jis, sib_path), hook(part),
        },
        at(entity_data) {
            fields(entity_id, light_id, fog_id, scatter_id, lens_flare_id, shadow_id, dof_id, tone_map_id,
                tone_correct_id, lantern_id, lod_param_id),
            consts(u8: 0),
            fields(is_shadow_src, is_shadow_dest, is_shadow_only, draw_by_reflect_cam, draw_only_reflect_cam,
                use_depth_bias_float, disable_point_light_effect),
            consts(u8: 0, 0),
        },
        at(type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A visible but not physical model making up the map.
    pub struct MapPiece as "SoulsFormats.MSB1+Part+MapPiece" {
    }
}

layout! {
    MapPiece in Section {
        type_data {
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// Common base data for objects and dummy objects.
    pub struct ObjectBase as "SoulsFormats.MSB1+Part+ObjectBase" {
        /// Collision that controls loading of the object.
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB1+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        collision_index "CollisionIndex": i32 = 0,
        break_term "BreakTerm": i8 = 0,
        net_sync_type "NetSyncType": i8 = 0,
        init_anim_id "InitAnimID": i16 = 0,
        unk_t0e "UnkT0E": i16 = 0,
        unk_t10 "UnkT10": i32 = 0,
    }
}

layout! {
    ObjectBase in Section {
        type_data {
            consts(i32: 0), shown_refs(i32, Parts, collision_name, collision_index),
            fields(break_term, net_sync_type), consts(i16: 0), fields(init_anim_id, unk_t0e, unk_t10), consts(i32: 0),
        }
    }
}

structs! {
    /// Common base data for enemies and dummy enemies.
    pub struct EnemyBase as "SoulsFormats.MSB1+Part+EnemyBase" {
        /// ID in NPCThinkParam determining AI properties.
        think_param_id "ThinkParamID": i32 = -1,
        /// ID in NPCParam determining character properties.
        npc_param_id "NPCParamID": i32 = -1,
        /// ID of a talk ESD used by the character.
        talk_id "TalkID": i32 = -1,
        point_move_type "PointMoveType": u8 = 0,
        platoon_id "PlatoonID": u16 = 0,
        /// ID in CharaInitParam determining equipment and stats for humans.
        chara_init_id "CharaInitID": i32 = -1,
        /// Collision that controls loading of the enemy.
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Part+Collision")]:
            Option<String> = None,
        collision_index "CollisionIndex": i32 = 0,
        /// Regions for the enemy to patrol.
        move_point_names "MovePointNames" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        move_point_indices "MovePointIndices": [i16; 8] = [0; 8],
        init_anim_id "InitAnimID": i32 = 0,
        damage_anim_id "DamageAnimID": i32 = 0,
    }
}

layout! {
    EnemyBase in Section {
        type_data {
            consts(i32: 0, 0), fields(think_param_id, npc_param_id, talk_id, point_move_type), consts(u8: 0),
            fields(platoon_id, chara_init_id), shown_refs(i32, Parts, collision_name, collision_index),
            consts(i32: 0, 0), shown_refs(i16, Regions, move_point_names, move_point_indices),
            fields(init_anim_id, damage_anim_id),
        }
    }
}

structs! {
    /// Unknown exactly what these do.
    pub struct Player as "SoulsFormats.MSB1+Part+Player" {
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
    pub struct Collision as "SoulsFormats.MSB1+Part+Collision" {
        hit_filter_id "HitFilterID": u8 = 0,
        /// Causes sounds to be modulated when standing on the collision.
        sound_space_type "SoundSpaceType": u8 = 0,
        /// Environment lighting
        env_light_map_spot_name "EnvLightMapSpotName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB1+Event+Environment")]: Option<String> = None,
        env_light_map_spot_index "EnvLightMapSpotIndex": i16 = 0,
        reflect_plane_height "ReflectPlaneHeight": f32 = 0.0,
        nvm_groups "NvmGroups" (private_set): [u32; 4] = [4294967295; 4],
        vagrant_entity_ids "VagrantEntityIDs" (private_set): [i32; 3] = [-1; 3],
        /// Controls displays of the map name on screen or the loading menu.
        map_name_id "MapNameID": i16 = -1,
        disable_start "DisableStart": bool = false,
        unk_t27 "UnkT27": u8 = 0,
        /// If set, disables a bonfire when any enemy is on the collision.
        disable_bonfire_entity_id "DisableBonfireEntityID": i32 = -1,
        /// Unknown value only used in m99 maps.
        m99_unk00 "M99Unk00": i32 = 0,
        /// Unknown value only used in m99 maps.
        m99_unk04 "M99Unk04": i32 = 0,
        /// Unknown value only used in m99 maps.
        m99_unk08 "M99Unk08": i32 = 0,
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
            fields(hit_filter_id, sound_space_type),
            shown_refs(i16, Events.Environment, env_light_map_spot_name, env_light_map_spot_index),
            fields(reflect_plane_height, nvm_groups, vagrant_entity_ids, map_name_id, disable_start, unk_t27,
                disable_bonfire_entity_id, m99_unk00, m99_unk04, m99_unk08, play_region_id, lock_cam_param_id1,
                lock_cam_param_id2),
            consts(i32: 0, 0, 0, 0),
        }
    }
}

structs! {
    /// An AI navigation mesh.
    pub struct Navmesh as "SoulsFormats.MSB1+Part+Navmesh" {
        nvm_groups "NvmGroups" (private_set): [u32; 4] = [4294967295; 4],
    }
}

layout! {
    Navmesh in Section {
        type_data {
            fields(nvm_groups), consts(i32: 0, 0, 0, 0),
        }
    }
}

structs! {
    /// Attaches to an actual Collision and causes another map to be loaded when standing on it.
    pub struct ConnectCollision as "SoulsFormats.MSB1+Part+ConnectCollision" {
        /// The collision which will load another map.
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSB1+Part+Collision")]:
            Option<String> = None,
        collision_index "CollisionIndex": i32 = 0,
        /// Four bytes specifying the map ID to load.
        map_id "MapID" (private_set): [u8; 4] = [10, 2, 0, 0],
    }
}

layout! {
    ConnectCollision in Section {
        type_data {
            shown_refs(i32, Parts.Collision, collision_name, collision_index), fields(map_id), consts(i32: 0, 0),
        }
    }
}
