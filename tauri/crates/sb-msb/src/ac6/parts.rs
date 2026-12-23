//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { unk_offset_t50, unk_offset_t58, type_data, gparam_struct, scene_gparam_struct, grass_struct, unk_offset_t88, unk_offset_t90, unk_offset_t98, unk_offset_ta0 }

entries! {
    Parts "PARTS_PARAM_ST" version 52, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// Common data for all types of part.
    pub struct Part as "SoulsFormats.MSB_AC6+Part" {
        /// The name of this entry.
        name "Name": String = String::from("mXXXXXX_XXXX"),
        type_index "TypeIndex": i32 = 0,
        model_name "ModelName": Option<String> = None,
        /// A path to a .sib file, presumably some kind of editor placeholder.
        layout_path "LayoutPath": String = String::new(),
        /// Location of the part.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the part.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Scale of the part; only works for map pieces and objects.
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        /// Index into the MSB's layers (LayerParam); -1 for none. The game reads the layer's Unk08 (Unk14 for parts
        /// param version 0x24 and later) through it (armoredcore6.exe 141545450).
        layer_index "LayerIndex": i32 = -1,
        /// Identifies the part in event scripts.
        entity_id "EntityID": u32 = 0,
        /// Enables PartsDrawParamID; when off, the draw flags below fall back to no draw param row.
        use_parts_draw_param_id "UsePartsDrawParamID": u8 = 0,
        /// The PartsDrawParam row used when UsePartsDrawParamID is set (negative counts as 0). The draw flags below
        /// fall back to it when their override is off.
        parts_draw_param_id "PartsDrawParamID": i32 = 0,
        /// If set, IsPointLightShadowSrc is used instead of the draw param's isPointLightShadowSrc.
        override_point_light_shadow_src "OverridePointLightShadowSrc": u8 = 0,
        /// Whether the part casts point light shadows, when OverridePointLightShadowSrc is set.
        is_point_light_shadow_src "IsPointLightShadowSrc": u8 = 0,
        /// If set, IsDirLightShadowSrc is used instead of the draw param's isDirLightShadowSrc (default on).
        override_dir_light_shadow_src "OverrideDirLightShadowSrc": u8 = 0,
        /// Whether the part casts the sun's shadow, when OverrideDirLightShadowSrc is set.
        is_dir_light_shadow_src "IsDirLightShadowSrc": u8 = 0,
        /// If set, IsShadowDest is used instead of the draw param's isShadowDst (default on).
        override_shadow_dest "OverrideShadowDest": u8 = 0,
        /// Whether shadows fall on the part, when OverrideShadowDest is set.
        is_shadow_dest "IsShadowDest": u8 = 1,
        /// If set, IsShadowOnly is used instead of the draw param's isShadowOnly.
        override_shadow_only "OverrideShadowOnly": u8 = 0,
        /// Whether the part is drawn only into shadows, when OverrideShadowOnly is set.
        is_shadow_only "IsShadowOnly": u8 = 0,
        /// If set, DrawByReflectCam is used instead of the draw param's drawByReflectCam.
        override_draw_by_reflect_cam "OverrideDrawByReflectCam": u8 = 0,
        /// Whether the part is drawn by the reflection camera, when OverrideDrawByReflectCam is set.
        draw_by_reflect_cam "DrawByReflectCam": u8 = 0,
        /// If set, DrawOnlyReflectCam is used instead of the draw param's drawOnlyReflectCam.
        override_draw_only_reflect_cam "OverrideDrawOnlyReflectCam": u8 = 0,
        /// Whether the part is drawn only by the reflection camera, when OverrideDrawOnlyReflectCam is set.
        draw_only_reflect_cam "DrawOnlyReflectCam": u8 = 0,
        /// Allows multiple parts to be identified by the same entity ID.
        entity_group_ids "EntityGroupIDs": [u32; 8] = [0; 8],
        /// Unknown; -1 when unused. Read for parts param version 0x27 and later (141544CE0). Set on assets only.
        unk_e3c "UnkE3C": i16 = -1,
        /// Unknown flag; read as a bool (141545340), as MSBE's UnkE3E (a render flag there). 0 in every retail MSB.
        unk_e3e "UnkE3E": u8 = 0,
        /// Disables Ray Traced Ambient Occlusion on this part.
        disable_rtao "DisableRTAO": bool = false,
        unk_e05 "UnkE05" (hidden): u8 = 0,
        unk_e06 "UnkE06" (hidden): u8 = 0,
        unk_e07 "UnkE07" (hidden): u8 = 0,
        unk_e12 "UnkE12" (hidden): u8 = 0,
        unk_e13 "UnkE13" (hidden): u8 = 0,
        unk_e1a "UnkE1A" (hidden): u8 = 0,
        unk_e1b "UnkE1B" (hidden): u8 = 0,
        /// Which blocks the file lacked, as `Entry::missing_blocks` says.
        missing_blocks "MissingBlocks" (hidden): i64 = 0,
    }

    pub enum PartData {
        /// Fixed visual geometry. Doesn't seem used much in ER?
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
        /// Any non-player character.
        Enemy(EnemyBase) = 2, "Enemies", "cXXXX_XXXX";
        /// A place the player starts at. Warps and the mission checkpoint find one by Entity ID (armoredcore6.exe
        /// 141549A10, mode 7); with no ID (mode 6) the game takes a Player with Entity ID 0, preferring one whose
        /// DefaultStartType is 6, else the first Player of the map. Only the Entity ID, Position, Rotation and
        /// DefaultStartType are read (callers 140B2B2EB, 1411E1A7A, 1411F549A); the wrapper class (vtable 143AEA988)
        /// adds no getters.
        Player(Player) = 4, "Players", "c0000_XXXX";
        /// Invisible physical geometry (a CS::HitIns). Besides blocking movement, it gives the character standing on
        /// it the floor's sound space, indoor state, reflect plane height and display groups, and can be a trigger.
        Collision(Collision) = 5, "Collisions", "hXXXXXX";
        /// This is in the same type of a legacy DummyObject, but struct is pretty gutted
        DummyAsset(DummyAsset) = 9, "DummyAssets", "AEGxxx_xxx_xxxx";
        /// An enemy that either isn't used, or is used for a cutscene.
        DummyEnemy(EnemyBase) = 10, "DummyEnemies", "cXXXX_XXXX";
        /// References an actual collision and causes another map to be loaded while on it.
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXXX_XXXX";
        /// An asset placement in AC6
        Asset(Asset) = 13, "Assets", "AEGxxx_xxx_xxxx";
    }
}

layout! {
    Part {
        offset(name: any), kind(u32), fields(type_index), refs(i32, Models, model_name), consts(i32: 0),
        offset(source: any), fields(position, rotation, scale, layer_index), consts(i32: -1, 1), offset(unk_t50: any),
        offset(unk_t58: unk_offset_t58 or missing), offset(common: any), offset(type_data: any),
        offset(gparam: gparam_struct or missing), offset(scene_gparam: scene_gparam_struct or missing),
        offset(grass: grass_struct or missing), offset(unk_t88: any), offset(unk_t90: unk_offset_t90 or missing),
        offset(unk_t98: any), offset(unk_ta0: unk_offset_ta0 or missing), consts(i64: 0, 0, 0),
        at(name) {
            name(utf16),
        },
        at(source) {
            text(utf16, layout_path), align(8),
        },
        at(unk_t50: unk_offset_t50) {
            section(unk_offset_t50),
        },
        at(unk_t58: unk_offset_t58 or missing) {
            section(unk_offset_t58),
        },
        at(common) {
            fields(entity_id, use_parts_draw_param_id, unk_e05, unk_e06, unk_e07, parts_draw_param_id,
                override_point_light_shadow_src, is_point_light_shadow_src, override_dir_light_shadow_src,
                is_dir_light_shadow_src, override_shadow_dest, is_shadow_dest, unk_e12, unk_e13,
                override_shadow_only, is_shadow_only, override_draw_by_reflect_cam, draw_by_reflect_cam,
                override_draw_only_reflect_cam, draw_only_reflect_cam, unk_e1a, unk_e1b, entity_group_ids, unk_e3c,
                unk_e3e, disable_rtao),
        },
        at(type_data) {
            section(type_data),
        },
        at(gparam: gparam_struct or missing) {
            section(gparam_struct),
        },
        at(scene_gparam: scene_gparam_struct or missing) {
            section(scene_gparam_struct),
        },
        at(grass: grass_struct or missing) {
            section(grass_struct),
        },
        at(unk_t88: unk_offset_t88) {
            section(unk_offset_t88),
        },
        at(unk_t90: unk_offset_t90 or missing) {
            section(unk_offset_t90),
        },
        at(unk_t98: unk_offset_t98) {
            section(unk_offset_t98),
        },
        at(unk_ta0: unk_offset_ta0 or missing) {
            section(unk_offset_ta0),
        },
    }
}

structs! {
    /// Fixed visual geometry. Doesn't seem used much in ER?
    pub struct MapPiece as "SoulsFormats.MSB_AC6+Part+MapPiece" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        grass_config_struct "GrassConfigStruct": GrassConfigStruct = GrassConfigStruct::default(),
        unk_struct88 "UnkStruct88": UnkStruct88 = UnkStruct88::default(),
        unk_struct90 "UnkStruct90": UnkStruct90 = UnkStruct90::default(),
        unk_struct98 "UnkStruct98": UnkStruct98 = UnkStruct98::default(),
        unk_struct_a0 "UnkStructA0": UnkStructA0 = UnkStructA0::default(),
    }
}

layout! {
    MapPiece in Section {
        unk_offset_t50 {
            nested(display_data_struct),
        }
        type_data {
            consts(i32: 0, 0),
        }
        gparam_struct {
            nested(gparam_config_struct),
        }
        grass_struct {
            nested(grass_config_struct),
        }
        unk_offset_t88 {
            nested(unk_struct88),
        }
        unk_offset_t90 {
            nested(unk_struct90),
        }
        unk_offset_t98 {
            nested(unk_struct98),
        }
        unk_offset_ta0 {
            nested(unk_struct_a0),
        }
    }
}

structs! {
    /// The part's display and draw groups. Same six-array layout as MSBE.Part.DisplayDataStruct, but armoredcore6.exe
    /// only reads DisplayGroups (+00) and DrawGroups (+60): collisions show DisplayGroups | DrawGroups (141549CE0).
    /// The alternate arrays are never read and stay hidden.
    pub struct DisplayDataStruct as "SoulsFormats.MSB_AC6+Part+DisplayDataStruct" {
        /// The groups shown while the player stands on this part (collisions), or the groups it belongs to for
        /// display.
        display_groups "DisplayGroups" (private_set): [u32; 8] = [0; 8],
        /// Draw groups the part belongs to: it is drawn while any of them is shown.
        draw_groups "DrawGroups" (private_set): [u32; 8] = [0; 8],
        /// Unknown flag (141545FD0 returns it as a bool; true when the part has no display data).
        struct50_unk_c0 "Struct50_UnkC0": u8 = 0,
        /// When 0, an asset whose DisplayGroupSourcePartNames is set takes that part's display groups at map load
        /// (MsbResCap loader 141559D25); when set, the asset keeps its own. 0 in every retail MSB.
        struct50_unk_c1 "Struct50_UnkC1": u8 = 0,
        /// Unknown; read as a byte (1415448D0). 0 in every retail MSB.
        struct50_unk_c2 "Struct50_UnkC2": u8 = 0,
        /// Unknown; read as a byte (1415448F0). 0 in every retail MSB.
        struct50_unk_c3 "Struct50_UnkC3": u8 = 0,
        /// Unknown; read as a short (141544910). -1 in every retail MSB.
        struct50_unk_c4 "Struct50_UnkC4": i16 = -1,
        alt_display_groups "AltDisplayGroups" (hidden): [u32; 8] = [0; 8],
        alt_display_groups_mask "AltDisplayGroupsMask" (hidden): [u32; 8] = [0; 8],
        alt_draw_groups "AltDrawGroups" (hidden): [u32; 8] = [0; 8],
        alt_draw_groups_mask "AltDrawGroupsMask" (hidden): [u32; 8] = [0; 8],
        unk_c6 "UnkC6" (hidden): i16 = 0,
    }
}

layout! {
    DisplayDataStruct {
        fields(display_groups, alt_display_groups, alt_display_groups_mask, draw_groups, alt_draw_groups,
            alt_draw_groups_mask, struct50_unk_c0, struct50_unk_c1, struct50_unk_c2, struct50_unk_c3,
            struct50_unk_c4, unk_c6),
        repeat(48) {
            consts(i32: 0),
        },
    }
}

structs! {
    /// Unknown. Is Gparam struct in Elden Ring.
    pub struct GparamConfigStruct as "SoulsFormats.MSB_AC6+Part+GparamConfigStruct" {
        /// The GPARAM light set ID of the part; -1 for none. Read by the part getters (141544960, 141544E10).
        light_id "LightId": i32 = -1,
        fog_id "FogId" (hidden): i32 = -1,
    }
}

layout! {
    GparamConfigStruct {
        fields(light_id, fog_id), consts(i32: 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct GrassConfigStruct as "SoulsFormats.MSB_AC6+Part+GrassConfigStruct" {
        grass_type_param_ids "GrassTypeParamIds": [i32; 6] = [0; 6],
    }
}

layout! {
    GrassConfigStruct {
        fields(grass_type_param_ids), consts(i32: -1, 0),
    }
}

structs! {
    pub struct UnkStruct88 as "SoulsFormats.MSB_AC6+Part+UnkStruct88" {
        /// Unknown. 0 or 1. Boolean?
        struct88_unk00 "Struct88_Unk00": u8 = 0,
        /// Unknown. 0 or 1. Boolean?
        struct88_unk01 "Struct88_Unk01": u8 = 0,
    }
}

layout! {
    UnkStruct88 {
        fields(struct88_unk00, struct88_unk01), consts(i16: 0), consts(i32: 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct UnkStruct90 as "SoulsFormats.MSB_AC6+Part+UnkStruct90" {
        struct90_unk00 "Struct90_Unk00": i32 = 0,
    }
}

layout! {
    UnkStruct90 {
        fields(struct90_unk00), consts(i32: 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct UnkStruct98 as "SoulsFormats.MSB_AC6+Part+UnkStruct98" {
    }
}

layout! {
    UnkStruct98 {
        consts(i32: -1, 0, 0, -1, 0, -1, 0, 0),
    }
}

structs! {
    pub struct UnkStructA0 as "SoulsFormats.MSB_AC6+Part+UnkStructA0" {
    }
}

layout! {
    UnkStructA0 {
        consts(i32: 0, 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    /// Common base data for enemies and dummy enemies.
    pub struct EnemyBase as "SoulsFormats.MSB_AC6+Part+EnemyBase" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        unk_struct88 "UnkStruct88": UnkStruct88 = UnkStruct88::default(),
        unk_struct98 "UnkStruct98": UnkStruct98 = UnkStruct98::default(),
        enemy_action_button_param_id "Enemy_ActionButtonParamID": i32 = -1,
        /// An ID in NPCParam that determines a variety of enemy properties.
        npc_param_id "NPCParamID": i32 = 0,
        /// An ID in NPCThinkParam that determines the enemy's AI characteristics.
        think_param_id "ThinkParamID": i32 = 0,
        /// Talk ID
        talk_id "TalkID": i32 = 0,
        /// Unknown. 10, 30, 100, 200, 210, 300, 600
        enemy_unk16 "Enemy_Unk16": i16 = 0,
        /// An ID in CharaInitParam that determines a human's inventory and stats.
        chara_init_id "CharaInitID": i32 = -1,
        /// Should reference the collision the enemy starts on.
        collision_part_name "CollisionPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part+Collision")]:
            Option<String> = None,
        /// Walk route followed by this enemy.
        walk_route_name "WalkRouteName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Event+PatrolRoute")]:
            Option<String> = None,
        /// Unknown. Anim ID? 1, 11, 12, 13, 14, 20, 30, 31, 70, 100, 103, 110, 120, 122, 131, 150, 200, 300, 330,
        /// 400, 451, 480, 500, 600, 900, 6010
        enemy_unk22 "Enemy_Unk22": i16 = -1,
        /// Default idle anim ID.
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        /// Unknown. Appears to be a secondary Entity ID?
        enemy_linked_entity_id "Enemy_LinkedEntityID": i32 = 0,
        enemy_unk44 "Enemy_Unk44": i32 = -1,
        /// Unknown. 0 or 60. Only 60 in m01_04_80_00 (Xylem)
        enemy_unk48 "Enemy_Unk48": i32 = 0,
        /// Unknown. 0 or 2. Only used in m01_03_70_00 for AC enemy Nosaac.
        enemy_unk55 "Enemy_Unk55": u8 = 0,
        /// Determines the kill payout classification when this enemy is killed during destruction-pay missions.
        /// Differs in each mission.
        kill_payout_classification "KillPayoutClassification": i8 = -1,
        /// PartsTokenParam
        parts_token_param_id "PartsTokenParamID": i32 = -1,
        unk_enemy_struct70 "UnkEnemyStruct70": Option<EnemyUnkStruct70> = Some(EnemyUnkStruct70::default()),
        unk_enemy_struct78 "UnkEnemyStruct78": EnemyUnkStruct78 = EnemyUnkStruct78::default(),
        enemy_unk3c "Enemy_Unk3C" (hidden): i32 = -1,
        enemy_unk50 "Enemy_Unk50" (hidden): i32 = -1,
        enemy_unk54 "Enemy_Unk54" (hidden): u8 = 0,
    }
}

layout! {
    EnemyBase in Section {
        unk_offset_t50 {
            nested(display_data_struct),
        }
        type_data {
            fields(enemy_action_button_param_id), consts(i32: 0), fields(think_param_id, npc_param_id, talk_id),
            consts(i16: 0), fields(enemy_unk16, chara_init_id), refs(i32, Parts, collision_part_name),
            refs(i16, Events.PatrolRoute, walk_route_name), fields(enemy_unk22), consts(i32: -1, 0, 0, 0, 0),
            fields(backup_event_anim_id, enemy_unk3c, enemy_linked_entity_id, enemy_unk44, enemy_unk48),
            consts(i32: 0), fields(enemy_unk50, enemy_unk54, enemy_unk55, kill_payout_classification), consts(u8: 0),
            fields(parts_token_param_id), consts(i32: 0, 0, 0, 0, 0), offset(unk_enemy70: any),
            offset(unk_enemy78: any), hook(enemy_base_type_data),
            at(unk_enemy78) {
                nested(unk_enemy_struct78),
            },
            hook(enemy_base_type_data_2),
        }
        gparam_struct {
            nested(gparam_config_struct),
        }
        unk_offset_t88 {
            nested(unk_struct88),
        }
        unk_offset_t98 {
            nested(unk_struct98),
        }
    }
}

structs! {
    pub struct EnemyUnkStruct70 as "SoulsFormats.MSB_AC6+Part+EnemyBase+EnemyUnkStruct70" {
        enemy_struct70_unk00 "EnemyStruct70_Unk00": i16 = -1,
        enemy_struct70_unk02 "EnemyStruct70_Unk02": i16 = -1,
        enemy_struct70_unk04 "EnemyStruct70_Unk04": i16 = -1,
        enemy_struct70_unk06 "EnemyStruct70_Unk06": i16 = -1,
        enemy_struct70_unk08 "EnemyStruct70_Unk08": i16 = -1,
    }
}

layout! {
    EnemyUnkStruct70 {
        fields(enemy_struct70_unk00, enemy_struct70_unk02, enemy_struct70_unk04, enemy_struct70_unk06,
            enemy_struct70_unk08),
        consts(i16: 0), consts(i32: 0),
    }
}

structs! {
    pub struct EnemyUnkStruct78 as "SoulsFormats.MSB_AC6+Part+EnemyBase+EnemyUnkStruct78" {
    }
}

layout! {
    EnemyUnkStruct78 {
        consts(i32: 0), consts(f32: 1.0),
        repeat(5) {
            consts(i32: -1), consts(i16: -1, 10),
        },
        consts(i32: 0, 0, 0, 0),
    }
}

structs! {
    /// A place the player starts at. Warps and the mission checkpoint find one by Entity ID (armoredcore6.exe
    /// 141549A10, mode 7); with no ID (mode 6) the game takes a Player with Entity ID 0, preferring one whose
    /// DefaultStartType is 6, else the first Player of the map. Only the Entity ID, Position, Rotation and
    /// DefaultStartType are read (callers 140B2B2EB, 1411E1A7A, 1411F549A); the wrapper class (vtable 143AEA988) adds
    /// no getters.
    pub struct Player as "SoulsFormats.MSB_AC6+Part+Player" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        unk_struct88 "UnkStruct88": UnkStruct88 = UnkStruct88::default(),
        unk_struct98 "UnkStruct98": UnkStruct98 = UnkStruct98::default(),
        /// Type data +00 (sbyte, armoredcore6.exe 141549B6F): compared with the lookup mode, so a value of 6 makes
        /// this the preferred default start among the Player parts with Entity ID 0. 0 on every retail Player.
        default_start_type "DefaultStartType": i8 = 0,
    }
}

layout! {
    Player in Section {
        unk_offset_t50 {
            nested(display_data_struct),
        }
        type_data {
            fields(default_start_type), consts(u8: 0), consts(i16: 0), consts(i32: 0, 0, 0),
        }
        unk_offset_t88 {
            nested(unk_struct88),
        }
        unk_offset_t98 {
            nested(unk_struct98),
        }
    }
}

structs! {
    /// Invisible physical geometry (a CS::HitIns). Besides blocking movement, it gives the character standing on it
    /// the floor's sound space, indoor state, reflect plane height and display groups, and can be a trigger.
    pub struct Collision as "SoulsFormats.MSB_AC6+Part+Collision" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        display_struct "DisplayStruct": DisplayStruct = DisplayStruct::default(),
        part_struct_gparam "PartStructGparam": GparamConfigStruct = GparamConfigStruct::default(),
        part_struct_scene_gparam "PartStructSceneGparam":
            SceneGparamConfigStruct = SceneGparamConfigStruct::default(),
        unk_struct88 "UnkStruct88": UnkStruct88 = UnkStruct88::default(),
        unk_struct98 "UnkStruct98": UnkStruct98 = UnkStruct98::default(),
        unk_struct_a0 "UnkStructA0": UnkStructA0 = UnkStructA0::default(),
        /// Collision behaviour. CS::HitIns maps it to a physics layer (switch on ID - 9, 140C15670); 8 and any value
        /// outside 9-31 is normal solid collision. Trigger IDs (13, 14, 15, 17, 20, 21, 23) run an action on the
        /// character that touches them (1408C3550). 24 always starts disabled.
        hit_filter_id "HitFilterID": u8 = 8,
        /// Reverb (sound space) for a character standing on this collision; -1 for the default. The game's debug line
        /// prints it as "SoundSpace" (14074CA72). The rows of WwiseValueToStrParam_ReverbAuxBusType name the values.
        sound_space_type "SoundSpaceType": i8 = -1,
        /// Wwise OutdoorIndoor state while a character stands on this collision: 0 Outdoor, 1 IndoorHalf, 2
        /// IndoorAll; -1 keeps the default (141643650). 1 and 2 also count as indoor for 14164A0BD.
        outdoor_indoor_type "OutdoorIndoorType": i8 = -1,
        /// Height of the reflective (water) surface, relative to the collision's position: the character's surface
        /// height is the hit's world Y plus this (140C15E80). Foot effects of HitMtrlParam rows with
        /// footEffectHeightType 1 spawn at that height.
        reflect_plane_height "ReflectPlaneHeight": f32 = 0.0,
        /// If set (1), the collision starts disabled (140C15890), and so do assets that use it as their collision
        /// unless they override it.
        start_disabled "StartDisabled": u8 = 0,
        /// Read as a flag (byte == 1, 140C15D00). 0 on every retail collision.
        collision_unk27 "Collision_Unk27": u8 = 0,
        /// If set, a map-wide pass over the map's hits (140C259A0, beside the handler of HitFilterID 29 areas)
        /// switches this collision off. On for 10 HitFilterID 29 collisions in m20_30_00_00 and one in m41_00_00_00.
        collision_unk36 "Collision_Unk36": u8 = 0,
        /// Copied to the character standing on this collision (ChrIns +40DFh, 140C15AA0); 1 and 2 add a value there
        /// (140C3A5E9). 0 on every retail collision.
        collision_unk37 "Collision_Unk37": i8 = 0,
        collision_unk03 "Collision_Unk03" (hidden): i8 = -1,
    }
}

layout! {
    Collision in Section {
        unk_offset_t50 {
            nested(display_data_struct),
        }
        unk_offset_t58 {
            nested(display_struct),
        }
        type_data {
            fields(hit_filter_id, sound_space_type, outdoor_indoor_type, collision_unk03, reflect_plane_height),
            consts(i32: 0, 0, 0, 0, 0, 0, 0), consts(i16: -1), fields(start_disabled, collision_unk27),
            consts(i32: 0, -1, 0), consts(i8: -1), consts(u8: 0), fields(collision_unk36, collision_unk37),
            consts(i32: 0, -1, 0, 0, 0, 0, 0, 0),
        }
        gparam_struct {
            nested(part_struct_gparam),
        }
        scene_gparam_struct {
            nested(part_struct_scene_gparam),
        }
        unk_offset_t88 {
            nested(unk_struct88),
        }
        unk_offset_t98 {
            nested(unk_struct98),
        }
        unk_offset_ta0 {
            nested(unk_struct_a0),
        }
    }
}

structs! {
    /// Groups the part (collisions, connect collisions) shows, as MSBE.Part.DisplayGroupStruct: bit Condition (if not
    /// negative) ORed into DispGroups (141549DE0).
    pub struct DisplayStruct as "SoulsFormats.MSB_AC6+Part+DisplayStruct" {
        /// A display group bit added to DispGroups; -1 for none. Set on collisions in m10_20_00_00 only (10-40).
        condition "Condition": i32 = -1,
        /// The display groups this struct adds.
        disp_groups "DispGroups" (private_set): [u32; 8] = [0; 8],
    }
}

layout! {
    DisplayStruct {
        fields(condition, disp_groups), consts(i16: 0, -1), consts(i32: 0, 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    /// Unknown; Is SceneGparam in Elden Ring.
    pub struct SceneGparamConfigStruct as "SoulsFormats.MSB_AC6+Part+SceneGparamConfigStruct" {
        /// GPARAM transition time in seconds; -1 for the default. Read for collisions (1415492C0).
        transition_time "TransitionTime": f32 = -1.0,
        /// GPARAM sub ID; not found read by armoredcore6.exe, kept public for Smithbox's lighting preview.
        gparam_sub_id_base "GparamSubID_Base": i8 = -1,
        gparam_sub_id_override1 "GparamSubID_Override1" (hidden): i8 = -1,
        gparam_sub_id_override2 "GparamSubID_Override2" (hidden): i8 = -1,
    }
}

layout! {
    SceneGparamConfigStruct {
        consts(i32: 0, 0, 0, 0), fields(transition_time), consts(i32: -1),
        fields(gparam_sub_id_base, gparam_sub_id_override1, gparam_sub_id_override2), consts(i8: -1),
        consts(i32: 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    /// This is in the same type of a legacy DummyObject, but struct is pretty gutted
    pub struct DummyAsset as "SoulsFormats.MSB_AC6+Part+DummyAsset" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        unk_struct88 "UnkStruct88": UnkStruct88 = UnkStruct88::default(),
        unk_struct98 "UnkStruct98": UnkStruct98 = UnkStruct98::default(),
    }
}

layout! {
    DummyAsset in Section {
        unk_offset_t50 {
            nested(display_data_struct),
        }
        type_data {
            consts(i32: 0, 0, -1, 0, -1, -1, -1, -1),
        }
        gparam_struct {
            nested(gparam_config_struct),
        }
        unk_offset_t88 {
            nested(unk_struct88),
        }
        unk_offset_t98 {
            nested(unk_struct98),
        }
    }
}

structs! {
    /// References an actual collision and causes another map to be loaded while on it.
    pub struct ConnectCollision as "SoulsFormats.MSB_AC6+Part+ConnectCollision" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        display_struct "DisplayStruct": DisplayStruct = DisplayStruct::default(),
        unk_struct88 "UnkStruct88": UnkStruct88 = UnkStruct88::default(),
        unk_struct98 "UnkStruct98": UnkStruct98 = UnkStruct98::default(),
        unk_struct_a0 "UnkStructA0": UnkStructA0 = UnkStructA0::default(),
        /// The collision part to attach to.
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        /// The map to load when on this collision.
        map_id "MapID" (private_set): [i8; 4] = [0; 4],
    }
}

layout! {
    ConnectCollision in Section {
        unk_offset_t50 {
            nested(display_data_struct),
        }
        unk_offset_t58 {
            nested(display_struct),
        }
        type_data {
            refs(i32, Parts.Collision, collision_name), fields(map_id), consts(i32: 0, 0),
        }
        unk_offset_t88 {
            nested(unk_struct88),
        }
        unk_offset_t98 {
            nested(unk_struct98),
        }
        unk_offset_ta0 {
            nested(unk_struct_a0),
        }
    }
}

structs! {
    /// An asset placement in AC6
    pub struct Asset as "SoulsFormats.MSB_AC6+Part+Asset" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        display_struct "DisplayStruct": DisplayStruct = DisplayStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        grass_config_struct "GrassConfigStruct": GrassConfigStruct = GrassConfigStruct::default(),
        unk_struct88 "UnkStruct88": UnkStruct88 = UnkStruct88::default(),
        unk_struct90 "UnkStruct90": UnkStruct90 = UnkStruct90::default(),
        unk_struct98 "UnkStruct98": UnkStruct98 = UnkStruct98::default(),
        unk_struct_a0 "UnkStructA0": UnkStructA0 = UnkStructA0::default(),
        /// Puts the asset's physics node in the second of its container's two groups (getter 141548F40 via thunk
        /// 140BDDFC0 → 140BEA4F5 → 1410F4D20 → 1412C3A30(node, [inst+330h], flag): container [+8] instead of [+0]).
        /// Also set by instance +278h, and by 140BEF740 in the world-slide mission (0x820) for params with
        /// isImportantGridForWorldSlide / isHugeGridForWorldSlide or bounds over 20,000. Dump of m50_40_00_00: the
        /// second group holds all 72 bodied assets with this flag plus 2 with +278h, the first the other 2,340. On
        /// for 291 retail assets.
        asset_unk00 "Asset_Unk00": bool = false,
        /// Overrides the AssetGeometryParam collisionType (140BDDCC0): 0 uses the param's, 8 / 25 / 26 give types 1 /
        /// 2 / 3, 50-56 that type; any other value gives none. Retail: 0, or 25 on about 2,000 assets.
        collision_type_override "CollisionTypeOverride": u8 = 0,
        asset_unk04 "Asset_Unk04": i32 = -1,
        /// Unknown; a 0-4 mode for a check made when the asset is set up (140BD0060): 0 always passes, 1 passes when
        /// the caller's flag is set, 2 when it is not, 3 never, 4 when a linked object's state is 1. Retail: 0, or 3
        /// on 8 assets.
        asset_unk10 "Asset_Unk10": u8 = 0,
        /// When the asset breaks, assets touching it break too (ER's name; same offset). Getter 141548FA0 (body out
        /// of line at 14171F0AA) → 140BD3329 runs 140BDAB10: a Havok overlap query with the asset's shape
        /// (hknpAllHitsCollector), then a break request (140BD0D10) to each other asset found whose param
        /// behaviorType is not 1. On for 999 retail assets.
        apply_destruction_to_adjacent_assets "ApplyDestructionToAdjacentAssets": bool = false,
        /// Unknown; when set, the asset reports the state of its Treasure event to code that watches it for changes
        /// (140BCF9A0, callers 1408EA236.., message 1Bh type 2). The state comes from [inst+738h] byte +9, or else
        /// from the Treasure (event type 4) the loader links into type data +08 (141548390, via 140BDEA20) and the
        /// [144E11FF8] list keyed by the instance handle. All 41 retail assets with it have a Treasure.
        asset_unk12 "Asset_Unk12": bool = false,
        /// Unknown; picks the collision filter of the adjacent-destruction query: 31 when set, 86 otherwise
        /// (140BDDAE0, used at 140BDAFEE). On for 93 retail assets, 60 of them with ApplyDestructionToAdjacentAssets.
        asset_unk13 "Asset_Unk13": bool = false,
        /// Animation IDs (+14, four shorts, read by index, 141548D20; the layout and values match DS3's AnimIDs). The
        /// first is applied when the asset is set up (140BD862F). Only the first is set in retail (0, 1, 10, 13, 100,
        /// 1110 ...); the rest are -1.
        anim_ids "AnimIDs" (private_set): [i16; 4] = [-1; 4],
        /// Values added to the model ID x 1000 to pick AssetModelSfxParam rows (+1C, four shorts, read by index
        /// 141548330 with a count of 4, 141548360). -1 for none. Retail: 0-3 in the first on about 2,700 assets, and
        /// 87% of those name an existing row.
        asset_sfx_param_relative_ids "AssetSfxParamRelativeIDs" (private_set): [i16; 4] = [-1; 4],
        /// The part whose display groups this asset takes at map load ([1] if set, else [0]), unless the asset's
        /// DisplayDataStruct.Struct50_UnkC1 is set (MsbResCap loader 141559CFE). Set on 19 retail assets.
        display_group_source_part_names "DisplayGroupSourcePartNames" (private_set)
            [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]: [Option<String>; 2] = [const { None }; 2],
        part_names "PartNames" (private_set) [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
            [Option<String>; 4] = [const { None }; 4],
        /// The asset's HP when above 0; otherwise the AssetGeometryParam hp (getter 141548420, used by 140BDEB40). -1
        /// on every retail asset (was an asserted constant).
        hp_override "HPOverride": i32 = -1,
        /// The asset's defense when above 0; otherwise the AssetGeometryParam defense (getter 141548400, used by
        /// 140BDEAF0). Retail: -1, or 999 on 25 assets.
        defense_override "DefenseOverride": i32 = -1,
        /// Unknown; a flag passed to each asset broken by ApplyDestructionToAdjacentAssets (getter 141548FC0 via
        /// 140BDF050, at 140BDB3B0 → 140BD0D10), stored in byte +2D of its break request (the character-contact path
        /// sets that byte to 1). 0 or 1; on for 151 retail assets, all with ApplyDestructionToAdjacentAssets.
        asset_unk4c "Asset_Unk4C": u8 = 0,
        /// Fixed break animation choices (+4E, three shorts read by index, 141547C80, parts version 0x33+). For
        /// AssetGeometryParam rows with isAnimBreak, the break animation is base x 100 + this value; -1 picks a
        /// random value up to the param's animBreakIdMax (140BDF9A7). Retail: -1, or 0 on 29 / 9 / 9 assets.
        break_anim_ids "BreakAnimIDs" (private_set): [i16; 3] = [-1; 3],
        /// Unknown; a 32-bit group mask: the low word of a 128-bit mask handed to the asset's physics object at setup
        /// (141548510, 140BE689E). Retail: 0, or a single bit (1, 4, 8 ... 32768) on 23 assets.
        asset_unk54 "Asset_Unk54": i32 = 0,
        unk_asset_struct60 "UnkAssetStruct60": AssetUnkStruct60 = AssetUnkStruct60::default(),
        unk_asset_struct68 "UnkAssetStruct68": AssetUnkStruct68 = AssetUnkStruct68::default(),
        unk_asset_struct70 "UnkAssetStruct70": AssetUnkStruct70 = AssetUnkStruct70::default(),
        unk_asset_struct78 "UnkAssetStruct78": AssetUnkStruct78 = AssetUnkStruct78::default(),
        asset_unk03 "Asset_Unk03" (hidden): i8 = 0,
        asset_unk24 "Asset_Unk24" (hidden): i32 = -1,
        asset_talk_id "Asset_TalkID" (hidden): i32 = 0,
        asset_unk4d "Asset_Unk4D" (hidden): u8 = 1,
        asset_unk5c "Asset_Unk5C" (hidden): i32 = -1,
    }
}

layout! {
    Asset in Section {
        unk_offset_t50 {
            nested(display_data_struct),
        }
        unk_offset_t58 {
            nested(display_struct),
        }
        type_data {
            fields(asset_unk00, collision_type_override), consts(u8: 0), fields(asset_unk03, asset_unk04),
            consts(i32: 0, 0),
            fields(asset_unk10, apply_destruction_to_adjacent_assets, asset_unk12, asset_unk13, anim_ids,
                asset_sfx_param_relative_ids, asset_unk24),
            refs(i32, Parts, display_group_source_part_names, part_names),
            fields(hp_override, defense_override, asset_talk_id, asset_unk4c, asset_unk4d, break_anim_ids,
                asset_unk54),
            consts(i32: -1), fields(asset_unk5c), offset(unk_asset60: any), offset(unk_asset68: any),
            offset(unk_asset70: any), offset(unk_asset78: any),
            when(version >= 52) {
                consts(i32: 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            },
            at(unk_asset60) {
                nested(unk_asset_struct60),
            },
            at(unk_asset68) {
                nested(unk_asset_struct68),
            },
            at(unk_asset70) {
                nested(unk_asset_struct70),
            },
            at(unk_asset78) {
                nested(unk_asset_struct78),
            },
        }
        gparam_struct {
            nested(gparam_config_struct),
        }
        grass_struct {
            nested(grass_config_struct),
        }
        unk_offset_t88 {
            nested(unk_struct88),
        }
        unk_offset_t90 {
            nested(unk_struct90),
        }
        unk_offset_t98 {
            nested(unk_struct98),
        }
        unk_offset_ta0 {
            nested(unk_struct_a0),
        }
    }
}

structs! {
    pub struct AssetUnkStruct60 as "SoulsFormats.MSB_AC6+Part+Asset+AssetUnkStruct60" {
        /// Unknown. 0 or 1. Boolean?
        asset_struct60_unk00 "AssetStruct60_Unk00": i16 = 0,
        /// The asset's own copy of the collision's +26 flag (getter 141547EA0, read as a byte). When on, the asset
        /// and its hit are switched off at setup (140BDDB20 → 140BE4930 / 140C06A10), the same switch the
        /// AssetGeometryParam isDisableForHugeMiningMission flag applies in mission 0x820.
        start_disabled "StartDisabled": bool = false,
    }
}

layout! {
    AssetUnkStruct60 {
        fields(asset_struct60_unk00), consts(i16: -1), fields(start_disabled), consts(u8: 0), consts(i16: 0),
        consts(i32: 0, 0, 0, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct AssetUnkStruct68 as "SoulsFormats.MSB_AC6+Part+Asset+AssetUnkStruct68" {
        asset_struct68_unk14 "AssetStruct68_Unk14" (hidden): f32 = -1.0,
        asset_struct68_unk1c "AssetStruct68_Unk1C" (hidden): i32 = -1,
    }
}

layout! {
    AssetUnkStruct68 {
        consts(i32: 0, -1, -1, 0, 0), fields(asset_struct68_unk14), consts(i32: -1), fields(asset_struct68_unk1c),
        consts(i32: 0, 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct AssetUnkStruct70 as "SoulsFormats.MSB_AC6+Part+Asset+AssetUnkStruct70" {
        asset_struct70_unk00 "AssetStruct70_Unk00": i32 = 0,
        asset_struct70_unk04 "AssetStruct70_Unk04": f32 = 0.0,
    }
}

layout! {
    AssetUnkStruct70 {
        fields(asset_struct70_unk00, asset_struct70_unk04), consts(i8: -1), consts(u8: 0), consts(i16: 0),
        consts(i32: 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct AssetUnkStruct78 as "SoulsFormats.MSB_AC6+Part+Asset+AssetUnkStruct78" {
        /// Unknown. 0 or 1. Boolean
        asset_struct78_unk00 "AssetStruct78_Unk00": u8 = 0,
        asset_struct78_unk01 "AssetStruct78_Unk01": i8 = -1,
        asset_struct78_unk02 "AssetStruct78_Unk02": i8 = -1,
    }
}

layout! {
    AssetUnkStruct78 {
        fields(asset_struct78_unk00, asset_struct78_unk01, asset_struct78_unk02), consts(i8: 0),
        consts(i32: 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
    }
}
