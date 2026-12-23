//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Parts "PARTS_PARAM_ST" version 0, names ShiftJis unique,
    kind |r| u32 at 4;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// Common information for all concrete entities.
    pub struct Part as "SoulsFormats.MSBD+Part" {
        /// The name of the part.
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
        is_shadow_src "IsShadowSrc": u8 = 0,
        is_shadow_dest "IsShadowDest": u8 = 0,
        is_shadow_only "IsShadowOnly": u8 = 0,
        unk_e10 "UnkE10": u8 = 0,
        unk_e11 "UnkE11": u8 = 0,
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
        Protoboss(Protoboss) = 7, "Protobosses", "cXXXX_XXXX";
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
        consts(i32: 0, 0),
        at(name) {
            name(shift_jis),
        },
        at(sib) {
            text(shift_jis, sib_path), hook(part),
        },
        at(entity_data) {
            fields(entity_id, light_id, fog_id, scatter_id, lens_flare_id, shadow_id, dof_id, tone_map_id,
                tone_correct_id, lantern_id, is_shadow_src, is_shadow_dest, is_shadow_only, unk_e10, unk_e11,
                draw_by_reflect_cam, draw_only_reflect_cam, use_depth_bias_float, disable_point_light_effect),
            consts(u8: 0, 0),
        },
        at(type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A visible but not physical model making up the map.
    pub struct MapPiece as "SoulsFormats.MSBD+Part+MapPiece" {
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
    pub struct ObjectBase as "SoulsFormats.MSBD+Part+ObjectBase" {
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
            consts(i32: 0), fields(break_term, net_sync_type), consts(i16: 0), fields(init_anim_id, unk_t0e, unk_t10),
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// Common base data for enemies and dummy enemies.
    pub struct EnemyBase as "SoulsFormats.MSBD+Part+EnemyBase" {
        unk_t00 "UnkT00": i32 = 0,
        unk_t04 "UnkT04": i32 = 0,
        unk_t08 "UnkT08": f32 = 0.0,
        /// ID in NPCParam determining character properties.
        npc_param_id "NPCParamID": i32 = -1,
        /// ID of a talk ESD used by the character.
        talk_id "TalkID": i32 = -1,
        point_move_type "PointMoveType": u8 = 0,
        platoon_id "PlatoonID": u16 = 0,
        /// ID in CharaInitParam determining equipment and stats for humans.
        chara_init_id "CharaInitID": i32 = -1,
        /// Collision that controls loading of the enemy.
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSBD+Part+Collision")]:
            Option<String> = None,
        /// Regions for the enemy to patrol.
        move_point_names "MovePointNames" (read_only) [MSBReference(ReferenceType = "SoulsFormats.MSBD+Region")]:
            [Option<String>; 8] = [const { None }; 8],
        init_anim_id "InitAnimID": i32 = 0,
        damage_anim_id "DamageAnimID": i32 = 0,
    }
}

layout! {
    EnemyBase in Section {
        type_data {
            fields(unk_t00, unk_t04, unk_t08, npc_param_id, talk_id, point_move_type), consts(u8: 0),
            fields(platoon_id, chara_init_id), refs(i32, Parts, collision_name), consts(i32: 0, 0),
            refs(i16, Regions, move_point_names), fields(init_anim_id, damage_anim_id),
        }
    }
}

structs! {
    /// Unknown exactly what these do.
    pub struct Player as "SoulsFormats.MSBD+Part+Player" {
        unk_t00 "UnkT00": u8 = 0,
    }
}

layout! {
    Player in Section {
        type_data {
            fields(unk_t00), consts(u8: 0), consts(i16: 0), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// Invisible but physical geometry.
    pub struct Collision as "SoulsFormats.MSBD+Part+Collision" {
        hit_filter_id "HitFilterID": u8 = 0,
        /// Causes sounds to be modulated when standing on the collision.
        sound_space_type "SoundSpaceType": u8 = 0,
        env_light_map_spot_index "EnvLightMapSpotIndex": i16 = 0,
        reflect_plane_height "ReflectPlaneHeight": f32 = 0.0,
        nvm_groups "NvmGroups" (private_set): [u32; 4] = [4294967295; 4],
        ref_tex_ids "RefTexIDs" (private_set): [i16; 16] = [-1; 16],
        unk_t38 "UnkT38": i16 = 0,
        /// Controls displays of the map name on screen or the loading menu.
        map_name_id "MapNameID": i16 = -1,
    }
}

layout! {
    Collision in Section {
        type_data {
            fields(hit_filter_id, sound_space_type, env_light_map_spot_index, reflect_plane_height, nvm_groups,
                ref_tex_ids, unk_t38, map_name_id),
            consts(i32: 0, 0, 0, 0),
        }
    }
}

structs! {
    pub struct Protoboss as "SoulsFormats.MSBD+Part+Protoboss" {
        unk_t00 "UnkT00": f32 = 0.0,
        unk_t04 "UnkT04": f32 = 0.0,
        unk_t08 "UnkT08": f32 = 0.0,
        unk_t0c "UnkT0C": f32 = 0.0,
        unk_t10 "UnkT10": i32 = 0,
        unk_t14 "UnkT14": i32 = 0,
        unk_t18 "UnkT18": f32 = 0.0,
        unk_t1c "UnkT1C": f32 = 0.0,
        unk_t20 "UnkT20": i32 = 0,
        unk_t24 "UnkT24": i32 = 0,
        unk_t28 "UnkT28": f32 = 0.0,
        unk_t2c "UnkT2C": i32 = 0,
        unk_t30 "UnkT30": i32 = 0,
    }
}

layout! {
    Protoboss in Section {
        type_data {
            fields(unk_t00, unk_t04, unk_t08, unk_t0c, unk_t10, unk_t14, unk_t18, unk_t1c, unk_t20, unk_t24,
                unk_t28, unk_t2c, unk_t30),
            consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// An AI navigation mesh.
    pub struct Navmesh as "SoulsFormats.MSBD+Part+Navmesh" {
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
    pub struct ConnectCollision as "SoulsFormats.MSBD+Part+ConnectCollision" {
        /// The collision which will load another map.
        collision_name "CollisionName" [MSBReference(ReferenceType = "SoulsFormats.MSBD+Part+Collision")]:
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
