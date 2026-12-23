//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { unk1, unk2, type_data, gparam_config, scene_gparam_config, grass_config, unk8, unk9, tile_load, unk11 }

entries! {
    Parts "PARTS_PARAM_ST" version 73, names Utf16 unique,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    /// Common data for all types of part.
    pub struct Part as "SoulsFormats.MSBE+Part" {
        /// The name of this entry.
        name "Name": String = String::from("mXXXXXX_XXXX"),
        /// The model used by this part; requires an entry in ModelParam.
        model_name "ModelName": Option<String> = None,
        /// Involved with serialization.
        instance_id "InstanceID": i32 = 0,
        /// A path to a .sib file, presumably some kind of editor placeholder.
        sib_path "SibPath": String = String::new(),
        /// Location of the part.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the part.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Scale of the part; only works for map pieces and objects.
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        /// 1 disables the part, 2 and 3 are unknown.
        game_edition_disable "GameEditionDisable": u32 = 0,
        /// Very speculative
        map_studio_layer "MapStudioLayer": u32 = 4294967295,
        /// Identifies the part in event scripts.
        entity_id "EntityID": u32 = 0,
        /// Enables use of PartsDrawParamID. If false, asset param is used instead.
        is_use_parts_draw_param_id "isUsePartsDrawParamID": u8 = 0,
        /// The PartsDrawParam row used when isUsePartsDrawParamID is set; -1 for none. The draw flags below fall back
        /// to it when their override is off.
        parts_draw_param_id "PartsDrawParamID": i32 = -1,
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
        is_shadow_dest "IsShadowDest": u8 = 0,
        /// Unknown; not read by the game.
        unk_e12 "UnkE12": u8 = 0,
        /// Unknown; not read by the game.
        unk_e13 "UnkE13": u8 = 0,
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
        /// Unknown; not read by the game.
        unk_e1a "UnkE1A": u8 = 0,
        /// Unknown; not read by the game.
        unk_e1b "UnkE1B": u8 = 0,
        /// Allows multiple parts to be identified by the same entity ID.
        entity_group_ids "EntityGroupIDs": [u32; 8] = [0; 8],
        /// Unknown. -1 when unused. For an asset it is copied into its geometry instance info (CSWorldGeomInfo +148h,
        /// under a condition) and into the grass setup (+7Ch); no further reader was found statically.
        unk_e3c "UnkE3C": i16 = 0,
        /// Unknown. Becomes a render flag of the part (byte 2 bit 0 of its draw flags).
        unk_e3e "UnkE3E": u8 = 0,
        /// Disables Ray Traced Ambient Occlusion on this part.
        disable_rtao "DisableRTAO": bool = false,
    }

    pub enum PartData {
        /// Fixed visual geometry. Doesn't seem used much in ER?
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
        /// Any non-player character.
        Enemy(EnemyBase) = 2, "Enemies", "cXXXX_XXXX";
        /// A spawn point for the player, or something.
        Player(Player) = 4, "Players", "c0000_XXXX";
        /// Invisible but physical geometry.
        Collision(Collision) = 5, "Collisions", "hXXXXXX";
        /// This is in the same type of a legacy DummyObject, but struct is pretty gutted
        DummyAsset(DummyAsset) = 9, "DummyAssets", "AEGxxx_xxx_xxxx";
        /// An enemy that either isn't used, or is used for a cutscene.
        DummyEnemy(EnemyBase) = 10, "DummyEnemies", "cXXXX_XXXX";
        /// References an actual collision and causes another map to be loaded while on it.
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXXX_XXXX";
        /// An asset placement in Elden Ring
        Asset(Asset) = 13, "Assets", "AEGxxx_xxx_xxxx";
    }
}

layout! {
    Part {
        offset(name), fields(instance_id), kind(u32), id(i32), refs(i32, Models, model_name), offset(sib),
        fields(position, rotation, scale, game_edition_disable, map_studio_layer), consts(i32: 0), offset(unk1: unk1),
        offset(unk2: unk2), offset(entity_data), offset(type_data), offset(gparam: gparam_config),
        offset(scene_gparam: scene_gparam_config), offset(unk7: grass_config), offset(unk8: unk8), offset(unk9: unk9),
        offset(unk10: tile_load), offset(unk11: unk11), consts(i64: 0, 0, 0),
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
            fields(entity_id, is_use_parts_draw_param_id), consts(u8: 0, 0, 0),
            fields(parts_draw_param_id, override_point_light_shadow_src, is_point_light_shadow_src,
                override_dir_light_shadow_src, is_dir_light_shadow_src, override_shadow_dest, is_shadow_dest,
                unk_e12, unk_e13, override_shadow_only, is_shadow_only, override_draw_by_reflect_cam,
                draw_by_reflect_cam, override_draw_only_reflect_cam, draw_only_reflect_cam, unk_e1a, unk_e1b,
                entity_group_ids, unk_e3c, unk_e3e, disable_rtao),
            align(8),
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
        at(unk7: grass_config) {
            section(grass_config),
        },
        at(unk8: unk8) {
            section(unk8),
        },
        at(unk9: unk9) {
            section(unk9),
        },
        at(unk10: tile_load) {
            section(tile_load),
        },
        at(unk11: unk11) {
            section(unk11),
        },
    }
}

structs! {
    /// Fixed visual geometry. Doesn't seem used much in ER?
    pub struct MapPiece as "SoulsFormats.MSBE+Part+MapPiece" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        grass_config_struct "GrassConfigStruct": GrassConfigStruct = GrassConfigStruct::default(),
        unk_struct8 "UnkStruct8": UnkStruct8 = UnkStruct8::default(),
        unk_struct9 "UnkStruct9": UnkStruct9 = UnkStruct9::default(),
        tile_load_config "TileLoadConfig": TileLoadConfig = TileLoadConfig::default(),
        unk_struct11 "UnkStruct11": UnkStruct11 = UnkStruct11::default(),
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
            nested(gparam_config_struct),
        }
        grass_config {
            nested(grass_config_struct),
        }
        unk8 {
            nested(unk_struct8),
        }
        unk9 {
            nested(unk_struct9),
        }
        tile_load {
            nested(tile_load_config),
        }
        unk11 {
            nested(unk_struct11),
        }
    }
}

structs! {
    /// The part's display and draw groups, with an alternate set of each the loader can swap or merge in. Layout from
    /// MsbResCap loading in eldenring.exe (0x140CF9B62): for MapPiece, Enemy, Collision and Asset parts.
    pub struct DisplayDataStruct as "SoulsFormats.MSBE+Part+DisplayDataStruct" {
        /// Groups this part shows when it is the collision the player stands on (collisions), or the groups it
        /// belongs to for display.
        display_groups "DisplayGroups": [u32; 8] = [0; 8],
        /// Display groups that replace or are merged into DisplayGroups when UseAltGroups is set.
        alt_display_groups "AltDisplayGroups": [u32; 8] = [0; 8],
        /// When merging, the DisplayGroups bits set here are kept; the rest come from AltDisplayGroups.
        alt_display_groups_mask "AltDisplayGroupsMask": [u32; 8] = [0; 8],
        /// Draw groups the part belongs to: it is drawn while any of them is shown. A collision is always also in its
        /// own display groups.
        draw_groups "DrawGroups": [u32; 8] = [0; 8],
        /// Draw groups merged into DrawGroups when UseAltGroups is set.
        alt_draw_groups "AltDrawGroups": [u32; 8] = [0; 8],
        /// When merging, the DrawGroups bits set here are kept; the rest come from AltDrawGroups.
        alt_draw_groups_mask "AltDrawGroupsMask": [u32; 8] = [0; 8],
        /// If set, the alternate groups are never merged in, only swapped in whole (see UseAltGroups).
        no_alt_group_merge "NoAltGroupMerge": u8 = 0,
        /// Enables the alternate groups. On load, when a GameMan state byte (+B71h) is 1 the display groups are
        /// replaced by AltDisplayGroups; otherwise, unless that byte is -1 or NoAltGroupMerge is set, both sets are
        /// merged in through their masks.
        use_alt_groups "UseAltGroups": u8 = 0,
        unk_c2 "UnkC2": u8 = 0,
        unk_c3 "UnkC3": u8 = 0,
        unk_c4 "UnkC4": i16 = 0,
        unk_c6 "UnkC6": i16 = 0,
    }
}

layout! {
    DisplayDataStruct {
        fields(display_groups, alt_display_groups, alt_display_groups_mask, draw_groups, alt_draw_groups,
            alt_draw_groups_mask, no_alt_group_merge, use_alt_groups, unk_c2, unk_c3, unk_c4, unk_c6),
        pattern(0xC0, 0x00),
    }
}

structs! {
    /// Gparam value IDs for various part types. Struct seems similar to Sekiro
    pub struct GparamConfigStruct as "SoulsFormats.MSBE+Part+GparamConfigStruct" {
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
    /// Unknown. Grass related?
    pub struct GrassConfigStruct as "SoulsFormats.MSBE+Part+GrassConfigStruct" {
        grass_param_id0 "GrassParamId0": i32 = 0,
        grass_param_id1 "GrassParamId1": i32 = 0,
        grass_param_id2 "GrassParamId2": i32 = 0,
        grass_param_id3 "GrassParamId3": i32 = 0,
        grass_param_id4 "GrassParamId4": i32 = 0,
        grass_param_id5 "GrassParamId5": i32 = 0,
        /// Unknown. Returned (signed) by virtual #1 of CSGrassMapPart_Geom / _Map. -1 in retail, 0 on two map pieces.
        grass_config_struct_unk18 "GrassConfigStruct_Unk18": i16 = 0,
        /// Unknown. Returned (signed) by virtual #2 of CSGrassMapPart_Geom / _Map. -1 in retail, 0 on two map pieces.
        grass_config_struct_unk1a "GrassConfigStruct_Unk1a": i16 = 0,
    }
}

layout! {
    GrassConfigStruct {
        fields(grass_param_id0, grass_param_id1, grass_param_id2, grass_param_id3, grass_param_id4, grass_param_id5,
            grass_config_struct_unk18, grass_config_struct_unk1a),
        consts(i32: 0),
    }
}

structs! {
    pub struct UnkStruct8 as "SoulsFormats.MSBE+Part+UnkStruct8" {
        /// Unknown. 0 or 1; the game reads it as a byte. For an asset, non-zero skips the setup that uses the asset
        /// geometry param's autoBreakAnimDistance (break animation when the player comes close).
        unk_struct8_unk00 "UnkStruct8_Unk00": u8 = 0,
    }
}

layout! {
    UnkStruct8 {
        fields(unk_struct8_unk00), consts(u8: 0, 0, 0), consts(i32: 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct UnkStruct9 as "SoulsFormats.MSBE+Part+UnkStruct9" {
        /// Unknown. The game reads it as a byte and compares it to 1, 2 and 3. In the draw setup, 1 or 2 sets bit 6
        /// and 2 also bit 7 of byte 1 of the part's render flags (copied into CS::CSGeomModelIns +150h and on into
        /// the renderer). 0 on most parts; 1, 2 (and 3 on five map pieces) in retail.
        unk_struct9_unk00 "UnkStruct9_Unk00": u8 = 0,
        /// Unknown; not read by the game.
        unk_struct9_unk01 "UnkStruct9_Unk01": u8 = 0,
        /// Unknown; not read by the game.
        unk_struct9_unk02 "UnkStruct9_Unk02": u8 = 0,
        /// Unknown; not read by the game.
        unk_struct9_unk03 "UnkStruct9_Unk03": u8 = 0,
        /// Unknown. Read by the MSB loader.
        unk_struct9_unk04 "UnkStruct9_Unk04": i32 = 0,
    }
}

layout! {
    UnkStruct9 {
        fields(unk_struct9_unk00, unk_struct9_unk01, unk_struct9_unk02, unk_struct9_unk03, unk_struct9_unk04),
        consts(i32: 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct TileLoadConfig as "SoulsFormats.MSBE+Part+TileLoadConfig" {
        /// The map the part comes from (on LOD tiles, the detailed tile it was copied from), as four bytes (block,
        /// ..., area); the game uses it to find that map's data.
        map_id "MapID": [u8; 4] = [0; 4],
        /// Number of characters at the start of the part's name that the game skips to get its plain name: 13 for
        /// parts named "mAA_BB_CC_DD-" + name (open-world tiles), else 0.
        name_prefix_length "NamePrefixLength": u8 = 0,
        /// Unknown; not read by the game.
        tile_load_config_unk05 "TileLoadConfig_Unk05": u8 = 0,
        /// Unknown; not read by the game.
        tile_load_config_unk06 "TileLoadConfig_Unk06": u8 = 0,
        /// Unknown; not read by the game.
        tile_load_config_unk07 "TileLoadConfig_Unk07": u8 = 0,
        /// Unknown. Used as an index into the collision instances (CS::HitIns) of the map in MapID; -1 for none,
        /// which sets a flag on the part's geometry. -1 or 0 to 9 in retail, always less than the source tile's
        /// collision count where that tile has an MSB.
        tile_load_config_unk0c "TileLoadConfig_Unk0C": i32 = 0,
        /// Unknown. 0 in retail except three parts (1).
        tile_load_config_unk10 "TileLoadConfig_Unk10": i32 = 0,
        /// Unknown culling behaviour field for extreme height differences. Values 0000 - 10000.
        culling_height_behavior "CullingHeightBehavior": i32 = 0,
    }
}

layout! {
    TileLoadConfig {
        fields(map_id, name_prefix_length, tile_load_config_unk05, tile_load_config_unk06, tile_load_config_unk07),
        consts(i32: 0), fields(tile_load_config_unk0c), one_of(i32, tile_load_config_unk10, [0, 1]),
        fields(culling_height_behavior), consts(i32: 0, 0),
    }
}

structs! {
    pub struct UnkStruct11 as "SoulsFormats.MSBE+Part+UnkStruct11" {
        unk_struct11_unk00 "UnkStruct11_Unk00": i32 = 0,
        /// Unknown. For an asset, non-zero adds its instance to a list of the geometry manager (+428h); the value is
        /// also copied into the geometry instance info (+74h).
        unk_struct11_unk04 "UnkStruct11_Unk04": i32 = 0,
    }
}

layout! {
    UnkStruct11 {
        fields(unk_struct11_unk00, unk_struct11_unk04), consts(i32: 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    /// Common base data for enemies and dummy enemies.
    pub struct EnemyBase as "SoulsFormats.MSBE+Part+EnemyBase" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        unk_struct8 "UnkStruct8": UnkStruct8 = UnkStruct8::default(),
        tile_load_config "TileLoadConfig": TileLoadConfig = TileLoadConfig::default(),
        /// An ID in NPCThinkParam that determines the enemy's AI characteristics.
        think_param_id "ThinkParamID": i32 = -1,
        /// An ID in NPCParam that determines a variety of enemy properties.
        npc_param_id "NPCParamID": i32 = -1,
        /// Talk ID
        talk_id "TalkID": i32 = -1,
        /// Unknown. Always 0 in retail; read by the game (getter 0x140CF17C0).
        unk_t14 "UnkT14": u8 = 0,
        unk_t15 "UnkT15": bool = false,
        platoon_id "PlatoonID": i16 = -1,
        /// An ID in CharaInitParam that determines a human's inventory and stats.
        chara_init_id "CharaInitID": i32 = -1,
        /// Should reference the collision the enemy starts on.
        collision_part_name "CollisionPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part+Collision")]:
            Option<String> = None,
        /// Walk route followed by this enemy.
        walk_route_name "WalkRouteName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Event+PatrolInfo")]:
            Option<String> = None,
        unk_t24 "UnkT24": i32 = -1,
        /// Hour of the in-game clock the enemy starts appearing at. When the four ActivateTime values are all 0, the
        /// times of its ChrActivateConditionParam row are used instead (e.g. 20:00-05:00 for night-only enemies).
        activate_time_start_hour "ActivateTimeStartHour": u8 = 0,
        /// Minute of the in-game clock the enemy starts appearing at.
        activate_time_start_minute "ActivateTimeStartMinute": u8 = 0,
        /// Hour of the in-game clock the enemy stops appearing at.
        activate_time_end_hour "ActivateTimeEndHour": u8 = 0,
        /// Minute of the in-game clock the enemy stops appearing at.
        activate_time_end_minute "ActivateTimeEndMinute": u8 = 0,
        /// ID in ChrActivateConditionParam that affects enemy appearance conditions.
        chr_activate_cond_param_id "ChrActivateCondParamID": i32 = 0,
        unk_t34 "UnkT34": i32 = 0,
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        unk_t3c "UnkT3C": i32 = 0,
        /// Refers to SpEffectSetParam ID. Applies SpEffects to an enemy.
        sp_effect_set_param_id "SpEffectSetParamID": [i32; 4] = [0; 4],
        unk_t84 "UnkT84": f32 = 0.0,
    }
}

layout! {
    EnemyBase in Section {
        unk1 {
            nested(display_data_struct),
        }
        type_data {
            consts(i32: 0, 0),
            fields(think_param_id, npc_param_id, talk_id, unk_t14, unk_t15, platoon_id, chara_init_id),
            refs(i32, Parts, collision_part_name), refs(i16, Events.PatrolInfo, walk_route_name), consts(i16: 0),
            fields(unk_t24, activate_time_start_hour, activate_time_start_minute, activate_time_end_hour,
                activate_time_end_minute, chr_activate_cond_param_id),
            consts(i32: 0), fields(unk_t34, backup_event_anim_id, unk_t3c, sp_effect_set_param_id), pattern(40, 0x00),
            consts(u64: 128), consts(i32: 0), fields(unk_t84),
            repeat(5) {
                consts(i32: -1), consts(i16: -1, 10),
            },
            pattern(0x10, 0x00),
        }
        gparam_config {
            nested(gparam_config_struct),
        }
        unk8 {
            nested(unk_struct8),
        }
        tile_load {
            nested(tile_load_config),
        }
    }
}

structs! {
    /// A spawn point for the player, or something.
    pub struct Player as "SoulsFormats.MSBE+Part+Player" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        unk_struct8 "UnkStruct8": UnkStruct8 = UnkStruct8::default(),
        tile_load_config "TileLoadConfig": TileLoadConfig = TileLoadConfig::default(),
        unk00 "Unk00": i32 = 0,
    }
}

layout! {
    Player in Section {
        unk1 {
            nested(display_data_struct),
        }
        type_data {
            fields(unk00), pattern(0x0C, 0x00),
        }
        unk8 {
            nested(unk_struct8),
        }
        tile_load {
            nested(tile_load_config),
        }
    }
}

structs! {
    /// Invisible but physical geometry.
    pub struct Collision as "SoulsFormats.MSBE+Part+Collision" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        display_group_struct "DisplayGroupStruct": DisplayGroupStruct = DisplayGroupStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        scene_gparam_config_struct "SceneGparamConfigStruct":
            SceneGparamConfigStruct = SceneGparamConfigStruct::default(),
        unk_struct8 "UnkStruct8": UnkStruct8 = UnkStruct8::default(),
        tile_load_config "TileLoadConfig": TileLoadConfig = TileLoadConfig::default(),
        unk_struct11 "UnkStruct11": UnkStruct11 = UnkStruct11::default(),
        /// Sets collision behavior. Fall collision, death collision, enemy-only collision, etc.
        hit_filter_id "HitFilterID": u8 = 8,
        unk_t01 "UnkT01": u8 = 0,
        /// Sound space of a character standing on this collision: 0 outdoor, 1 half indoor, 2 fully indoor (Wwise
        /// states Outdoor, IndoorHalf, IndoorAll of OutdoorIndoor, OutdoorIndoorForEnv and OutdoorIndoorForRain). 255
        /// keeps the default.
        outdoor_indoor_type "OutdoorIndoorType": u8 = 255,
        /// Wwise state of EasyOcclusionID ("_N") while a character stands on this collision. 0 or 1 in retail.
        easy_occlusion_id "EasyOcclusionID": u8 = 0,
        unk_t04 "UnkT04": f32 = 0.0,
        /// MapGridCreateHeightDetailLimitInfo row used while a character stands on this collision; 0 or less uses the
        /// map's own row.
        map_grid_create_height_detail_limit_info_id "MapGridCreateHeightDetailLimitInfoID": i32 = 0,
        /// Overrides MapDefaultInfoParam PlayerLigntScale (the player light intensity) while a character stands on
        /// this collision; negative keeps the map's value. -1 in retail, 0 on 12 collisions.
        player_light_scale "PlayerLightScale": f32 = -1.0,
        /// ID of location text to display when stepping onto this collision.
        location_text_id "LocationTextID": i32 = 0,
        /// Unknown. A second place-name text ID read with LocationTextID when a character steps onto this collision;
        /// -1 falls back to the absolute value of LocationTextID. In retail it is -1, LocationTextID, or its absolute
        /// value.
        unk_t1c "UnkT1C": i32 = 0,
        /// Used to determine invasion eligibility. Read for parts param version 0x33 and later; older versions read
        /// LegacyPlayRegionID instead.
        play_region_id "PlayRegionID": i32 = 0,
        unk_t24 "UnkT24": i16 = 0,
        unk_t26 "UnkT26": i16 = 0,
        unk_t30 "UnkT30": i32 = 0,
        unk_t34 "UnkT34": u8 = 0,
        /// Overrides the gparam set by the collision with this sub-ID mXX_XX_AABB This value replaces BB in the
        /// gparam file lookup
        gparam_override "GparamOverride": u8 = 0,
        /// Disable being able to summon/ride Torrent.
        disable_torrent "DisableTorrent": bool = false,
        /// Unknown. Always 0 in retail; read by the game (an asset's AssetStruct1_Unk0C falls back to it).
        unk_t37 "UnkT37": u8 = 0,
        /// The play region ID for parts param versions below 0x33; newer versions read PlayRegionID. Always -1 in
        /// retail (every retail MSB is version 0x33 or later). An asset's AssetStruct1_Unk10 falls back to it.
        legacy_play_region_id "LegacyPlayRegionID": i32 = -1,
        unk_t3c "UnkT3C": i16 = 0,
        unk_t3e "UnkT3E": i16 = 0,
        unk_t40 "UnkT40": f32 = 0.0,
        /// Disables Fast Travel if Event Flag is not set.
        enable_fast_travel_event_flag_id "EnableFastTravelEventFlagID": u32 = 0,
        /// Unknown. 0, 1 or 2 in retail (only in m21, m25 and m39). Copied to the character standing on the
        /// collision; 1 adds and 2 subtracts an offset in a per-frame comparison of a float against a threshold
        /// (1406D7E90).
        unk_t4c "UnkT4C": u8 = 0,
        /// Overrides MapDefaultInfoParam IsEnableTimezonnePlayerLigntScale while a character stands on this
        /// collision: 1 enables, 2 disables the time-of-day change of the player light; 0 keeps the map's value.
        /// Always 0 in retail.
        timezone_player_light_scale_override "TimezonePlayerLightScaleOverride": u8 = 0,
        /// Overrides MapDefaultInfoParam OpenChrActivateThreshold while a character stands on this collision;
        /// negative keeps the map's value. -1 in retail, 0 on 12 collisions.
        open_chr_activate_threshold "OpenChrActivateThreshold": i16 = -1,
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
            fields(hit_filter_id, unk_t01, outdoor_indoor_type, easy_occlusion_id, unk_t04,
                map_grid_create_height_detail_limit_info_id),
            consts(i32: 0, 0), fields(player_light_scale, location_text_id, unk_t1c, play_region_id, unk_t24),
            one_of(i16, unk_t26, [0, 1]), consts(i32: 0, -1),
            fields(unk_t30, unk_t34, gparam_override, disable_torrent, unk_t37, legacy_play_region_id, unk_t3c,
                unk_t3e, unk_t40),
            consts(i32: 0),
            fields(enable_fast_travel_event_flag_id, unk_t4c, timezone_player_light_scale_override,
                open_chr_activate_threshold),
        }
        gparam_config {
            nested(gparam_config_struct),
        }
        scene_gparam_config {
            nested(scene_gparam_config_struct),
        }
        unk8 {
            nested(unk_struct8),
        }
        tile_load {
            nested(tile_load_config),
        }
        unk11 {
            nested(unk_struct11),
        }
    }
}

structs! {
    pub struct DisplayGroupStruct as "SoulsFormats.MSBE+Part+DisplayGroupStruct" {
        /// A group bit added to DispGroups when the game reads the struct as a mask; negative for none. On a
        /// collision, its own group. The game also reads it as separate bytes 0, 1 and 2 elsewhere.
        condition "Condition": i32 = -1,
        disp_groups "DispGroups": [u32; 8] = [0; 8],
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
    /// Unknown; Struct seems absolutely gutted compared to Sekiro
    pub struct SceneGparamConfigStruct as "SoulsFormats.MSBE+Part+SceneGparamConfigStruct" {
        transition_time "TransitionTime": f32 = 0.0,
        /// Value of the hundredths place of a Gparam to override use.
        gparam_sub_id_base "GparamSubID_Base": i8 = -1,
        /// Value of the hundredths place of a Gparam to override Base with.
        gparam_sub_id_override1 "GparamSubID_Override1": i8 = -1,
        /// Value of the hundredths place of a Gparam to override Base and Override 1 with.
        gparam_sub_id_override2 "GparamSubID_Override2": i8 = -1,
        /// Value of the hundredths place of a Gparam to override Base and Override 1 and Override 2 with.
        gparam_sub_id_override3 "GparamSubID_Override3": i8 = -1,
        unk1c "Unk1C": i8 = -1,
        unk1d "Unk1D": i8 = -1,
        unk20 "Unk20": i8 = -1,
        unk21 "Unk21": i8 = -1,
    }
}

layout! {
    SceneGparamConfigStruct {
        pattern(16, 0x00), fields(transition_time), consts(i32: 0),
        fields(gparam_sub_id_base, gparam_sub_id_override1, gparam_sub_id_override2, gparam_sub_id_override3, unk1c,
            unk1d),
        consts(i8: 0, 0), fields(unk20, unk21), consts(i8: 0, 0), pattern(44, 0x00),
    }
}

structs! {
    /// This is in the same type of a legacy DummyObject, but struct is pretty gutted
    pub struct DummyAsset as "SoulsFormats.MSBE+Part+DummyAsset" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        unk_struct8 "UnkStruct8": UnkStruct8 = UnkStruct8::default(),
        tile_load_config "TileLoadConfig": TileLoadConfig = TileLoadConfig::default(),
        unk_t18 "UnkT18": i32 = 0,
    }
}

layout! {
    DummyAsset in Section {
        unk1 {
            nested(display_data_struct),
        }
        type_data {
            consts(i32: 0, 0, -1, 0, -1, -1), fields(unk_t18), consts(i32: -1),
        }
        gparam_config {
            nested(gparam_config_struct),
        }
        unk8 {
            nested(unk_struct8),
        }
        tile_load {
            nested(tile_load_config),
        }
    }
}

structs! {
    /// References an actual collision and causes another map to be loaded while on it.
    pub struct ConnectCollision as "SoulsFormats.MSBE+Part+ConnectCollision" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        display_group_struct "DisplayGroupStruct": DisplayGroupStruct = DisplayGroupStruct::default(),
        unk_struct8 "UnkStruct8": UnkStruct8 = UnkStruct8::default(),
        tile_load_config "TileLoadConfig": TileLoadConfig = TileLoadConfig::default(),
        unk_struct11 "UnkStruct11": UnkStruct11 = UnkStruct11::default(),
        /// The collision part to attach to.
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        /// The map to load when on this collision.
        map_id "MapID": [u8; 4] = [0; 4],
        unk_t08 "UnkT08": u8 = 0,
        unk_t09 "UnkT09": bool = false,
        unk_t0a "UnkT0A": u8 = 0,
        unk_t0b "UnkT0B": bool = false,
    }
}

layout! {
    ConnectCollision in Section {
        unk1 {
            nested(display_data_struct),
        }
        unk2 {
            nested(display_group_struct),
        }
        type_data {
            refs(i32, Parts.Collision, collision_name), fields(map_id, unk_t08, unk_t09, unk_t0a, unk_t0b),
            consts(i32: 0),
        }
        unk8 {
            nested(unk_struct8),
        }
        tile_load {
            nested(tile_load_config),
        }
        unk11 {
            nested(unk_struct11),
        }
    }
}

structs! {
    /// An asset placement in Elden Ring
    pub struct Asset as "SoulsFormats.MSBE+Part+Asset" {
        display_data_struct "DisplayDataStruct": DisplayDataStruct = DisplayDataStruct::default(),
        display_group_struct "DisplayGroupStruct": DisplayGroupStruct = DisplayGroupStruct::default(),
        gparam_config_struct "GparamConfigStruct": GparamConfigStruct = GparamConfigStruct::default(),
        grass_config_struct "GrassConfigStruct": GrassConfigStruct = GrassConfigStruct::default(),
        unk_struct8 "UnkStruct8": UnkStruct8 = UnkStruct8::default(),
        unk_struct9 "UnkStruct9": UnkStruct9 = UnkStruct9::default(),
        tile_load_config "TileLoadConfig": TileLoadConfig = TileLoadConfig::default(),
        unk_struct11 "UnkStruct11": UnkStruct11 = UnkStruct11::default(),
        /// Unknown; not read by the game.
        unk_t00 "UnkT00": u8 = 0,
        /// Overrides the asset geometry param's collisionType: 11 to 16 use that type, 0 uses the param's, anything
        /// else gives 0 (default). 12 on one retail asset, 0 elsewhere.
        collision_type_override "CollisionTypeOverride": u8 = 0,
        /// Unknown. The game reads the low byte as a flag: when set, the asset's instance gets a small helper struct
        /// (+4F0h) and joins a list of the geometry manager (+580h). 1 on one retail asset.
        unk_t02 "UnkT02": i16 = 0,
        /// Unknown. Always 0 in retail. The game treats it as a pointer to a linked list of entries (type at +0Ch,
        /// next at +20h) and looks for type 4.
        unk_t08 "UnkT08": i64 = 0,
        /// Unknown. A condition on a flag the caller passes (from a virtual of the owning object): 0 always, 1 only
        /// when it is set, 2 only when it is not, 3 never. 0, 1, 2 or 3 in retail.
        unk_t10 "UnkT10": u8 = 0,
        /// If enabled, any destructible objects touching this object will always be destroyed when it is destroyed.
        apply_destruction_to_adjacent_assets "ApplyDestructionToAdjacentAssets": bool = false,
        unk_t12 "UnkT12": u8 = 0,
        /// Overrides the asset geometry param's excludeActivateRatio_PS4 (Grid or Legacy) when not 0. Only read when
        /// running as the PS4 build; 0 in retail.
        exclude_activate_ratio_override_ps4 "ExcludeActivateRatioOverride_PS4": u8 = 0,
        /// Value added onto model ID determining AssetModelSfxParam to use.
        asset_sfx_param_relative_id "AssetSfxParamRelativeID": i16 = 0,
        unk_t1e "UnkT1E": i16 = 0,
        unk_t24 "UnkT24": u8 = 0,
        unk_t25 "UnkT25": u8 = 0,
        /// Unknown. Read by the game.
        unk_t26 "UnkT26": u8 = 0,
        unk_t27 "UnkT27": u8 = 0,
        /// Unknown. The game reads it as four shorts; each non-zero one is registered with the sound manager
        /// (CSSoundImp) for the asset's map, reference-counted per map. 0 in retail except three assets (10).
        unk_t28 "UnkT28": i32 = 0,
        /// Overrides the asset geometry param's pickUpItemLotParamId (ItemLotParam_map) when greater than 0. -1 in
        /// retail.
        pick_up_item_lot_param_id "PickUpItemLotParamID": i32 = -1,
        /// Overrides the asset geometry param's breakItemLotParamId (ItemLotParam_map) when greater than 0. -1 in
        /// retail (one asset has 3, three have 0).
        break_item_lot_param_id "BreakItemLotParamID": i32 = -1,
        /// Parts referenced by the asset. [4] and [5] are its Collision: the game uses [5] if set, else [4], and
        /// reads that collision's type data (e.g. DisableTorrent). On open-world tiles the loader clears both.
        part_names "PartNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            [Option<String>; 6] = [const { None }; 6],
        /// Unknown. When not set, an asset whose collision type is 0, 11 or 12 is added to group bit 0 of its
        /// geometry instance's group mask (CSWorldGeomInfo +78h). True on 8,097 retail assets.
        unk_t50 "UnkT50": bool = false,
        /// Unknown category, 0, 1 or 2 (0 for nearly all retail assets). 1 and 2 put the asset in two separate
        /// instance lists of the geometry manager, checked next to DisableRTAO.
        unk_t51 "UnkT51": u8 = 0,
        /// Overrides the asset geometry param's excludeActivateRatio_Xboxone (Grid or Legacy) when not 0. Only read
        /// when running as the Xbox One build, for MSB version 0x45 and later; 0 in retail.
        exclude_activate_ratio_override_xbox_one "ExcludeActivateRatioOverride_XboxOne": u8 = 0,
        unk_t53 "UnkT53": u8 = 0,
        unk_t54_part_name "UnkT54PartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
        unk_model_mask_and_anim_id "UnkModelMaskAndAnimID" [EldenRingAssetMask]: i32 = 0,
        unk_t5c "UnkT5C": i32 = 0,
        unk_t60 "UnkT60": i32 = 0,
        unk_t64 "UnkT64": i32 = 0,
        asset_collision_setting "AssetCollisionSetting": AssetCollisionSettings = AssetCollisionSettings::default(),
        asset_unk2 "AssetUnk2": AssetUnkStruct2 = AssetUnkStruct2::default(),
        asset_gparam_setting "AssetGparamSetting": AssetGparamSettings = AssetGparamSettings::default(),
        asset_sound_setting "AssetSoundSetting": AssetSoundSettings = AssetSoundSettings::default(),
    }
}

layout! {
    Asset in Section {
        unk1 {
            nested(display_data_struct),
        }
        unk2 {
            nested(display_group_struct),
        }
        type_data {
            fields(unk_t00, collision_type_override), one_of(i16, unk_t02, [0, 1]), consts(i32: 0),
            fields(unk_t08, unk_t10, apply_destruction_to_adjacent_assets, unk_t12,
                exclude_activate_ratio_override_ps4),
            consts(i32: 0, 0), fields(asset_sfx_param_relative_id, unk_t1e), consts(i32: -1),
            fields(unk_t24, unk_t25, unk_t26, unk_t27, unk_t28), consts(i32: 0),
            fields(pick_up_item_lot_param_id, break_item_lot_param_id), refs(i32, Parts, part_names),
            fields(unk_t50, unk_t51, exclude_activate_ratio_override_xbox_one, unk_t53),
            refs(i32, Parts, unk_t54_part_name), fields(unk_model_mask_and_anim_id, unk_t5c, unk_t60, unk_t64),
            consts(i64: 136, 200, 264, 328), nested(asset_collision_setting), nested(asset_unk2),
            nested(asset_gparam_setting), nested(asset_sound_setting),
        }
        gparam_config {
            nested(gparam_config_struct),
        }
        grass_config {
            nested(grass_config_struct),
        }
        unk8 {
            nested(unk_struct8),
        }
        unk9 {
            nested(unk_struct9),
        }
        tile_load {
            nested(tile_load_config),
        }
        unk11 {
            nested(unk_struct11),
        }
    }
}

structs! {
    /// The asset's own collision settings. When OverrideCollisionSettings is set the game uses these, otherwise the
    /// same fields of the Collision part in PartNames[5] (or [4]); each field below names its Collision counterpart
    /// (getters 0x140CF2800..0x140CF47E0 in eldenring.exe).
    pub struct AssetCollisionSettings as "SoulsFormats.MSBE+Part+Asset+AssetCollisionSettings" {
        /// If set, the fields of this struct are used instead of those of the asset's collision.
        override_collision_settings "OverrideCollisionSettings": u8 = 0,
        /// Unknown; not read by the game.
        asset_struct1_unk01 "AssetStruct1_Unk01": u8 = 0,
        /// Unknown. The asset's own value of Collision UnkT26.
        asset_struct1_unk04 "AssetStruct1_Unk04": bool = false,
        /// Disable being able to summon/ride Torrent; the asset's own value of Collision DisableTorrent.
        disable_torrent_asset_only "DisableTorrentAssetOnly": bool = false,
        /// The asset's own Collision.OpenChrActivateThreshold. Always -1 in retail.
        open_chr_activate_threshold "OpenChrActivateThreshold": i16 = -1,
        /// Unknown. The asset's own value of Collision UnkT37. Always 0 in retail.
        asset_struct1_unk0c "AssetStruct1_Unk0C": u8 = 0,
        /// The asset's own value of Collision LegacyPlayRegionID (play region ID for parts param versions below
        /// 0x33). Always -1 in retail.
        asset_struct1_unk10 "AssetStruct1_Unk10": i32 = -1,
        /// Unknown. The asset's own value of Collision UnkT30.
        asset_struct1_unk1c "AssetStruct1_Unk1C": i32 = 0,
        /// Disables fast travel unless this event flag is set; the asset's own value of Collision
        /// EnableFastTravelEventFlagID.
        enable_fast_travel_event_flag_id "EnableFastTravelEventFlagID": u32 = 0,
        /// Place name text shown when stepping onto the asset; the asset's own value of Collision LocationTextID.
        location_text_id "LocationTextID": i32 = -1,
        /// Unknown. The asset's own value of Collision UnkT1C.
        asset_struct1_unk28 "AssetStruct1_Unk28": i32 = 0,
        /// Used to determine invasion eligibility; the asset's own value of Collision PlayRegionID.
        play_region_id "PlayRegionID": i32 = -1,
    }
}

layout! {
    AssetCollisionSettings {
        fields(override_collision_settings, asset_struct1_unk01), consts(i16: -1),
        fields(asset_struct1_unk04, disable_torrent_asset_only, open_chr_activate_threshold), consts(i32: 0),
        fields(asset_struct1_unk0c), consts(u8: 0, 0, 0), fields(asset_struct1_unk10), consts(i32: -1, -1),
        fields(asset_struct1_unk1c, enable_fast_travel_event_flag_id, location_text_id, asset_struct1_unk28,
            play_region_id),
        consts(i32: 0, 0, 0, 0),
    }
}

structs! {
    pub struct AssetUnkStruct2 as "SoulsFormats.MSBE+Part+Asset+AssetUnkStruct2" {
        /// Unknown. Read by the game as a byte.
        asset_unk_struct2_unk00 "AssetUnkStruct2_Unk00": u8 = 0,
        /// Unknown; not read by the game.
        asset_unk_struct2_unk01 "AssetUnkStruct2_Unk01": u8 = 0,
        /// Unknown; not read by the game.
        asset_unk_struct2_unk02 "AssetUnkStruct2_Unk02": u8 = 0,
        /// Unknown; not read by the game.
        asset_unk_struct2_unk03 "AssetUnkStruct2_Unk03": u8 = 0,
        asset_unk_struct2_unk04 "AssetUnkStruct2_Unk04": i32 = 0,
        /// Unknown. Always -1 in retail; read by the game (sign tested).
        asset_unk_struct2_unk08 "AssetUnkStruct2_Unk08": i32 = -1,
        asset_unk_struct2_unk14 "AssetUnkStruct2_Unk14": f32 = 0.0,
        asset_unk_struct2_unk1c "AssetUnkStruct2_Unk1C": u8 = 0,
        asset_unk_struct2_unk1d "AssetUnkStruct2_Unk1D": u8 = 0,
        asset_unk_struct2_unk1e "AssetUnkStruct2_Unk1E": u8 = 0,
        asset_unk_struct2_unk1f "AssetUnkStruct2_Unk1F": u8 = 0,
    }
}

layout! {
    AssetUnkStruct2 {
        fields(asset_unk_struct2_unk00, asset_unk_struct2_unk01, asset_unk_struct2_unk02, asset_unk_struct2_unk03,
            asset_unk_struct2_unk04, asset_unk_struct2_unk08),
        consts(i32: 0, 0), fields(asset_unk_struct2_unk14), consts(i32: 0),
        fields(asset_unk_struct2_unk1c, asset_unk_struct2_unk1d, asset_unk_struct2_unk1e, asset_unk_struct2_unk1f),
        consts(i32: 0, 0, 0, 0, 0, 0, 0, 0),
    }
}

structs! {
    pub struct AssetGparamSettings as "SoulsFormats.MSBE+Part+Asset+AssetGparamSettings" {
        /// If set, the gparam and other fields of this struct are used instead of those of the asset's collision.
        override_collision_gparam_settings "OverrideCollisionGparamSettings": u8 = 0,
        /// Unknown; not read by the game.
        asset_unk_struct3_unk01 "AssetUnkStruct3_Unk01": u8 = 0,
        /// Unknown; not read by the game.
        asset_unk_struct3_unk02 "AssetUnkStruct3_Unk02": u8 = 0,
        /// Unknown; not read by the game.
        asset_unk_struct3_unk03 "AssetUnkStruct3_Unk03": u8 = 0,
        asset_unk_struct3_unk04 "AssetUnkStruct3_Unk04": f32 = 0.0,
        /// Unknown gparam sub-ID; the asset's own value of Collision SceneGparam Unk1C. Only read for MSB versions
        /// before 0x31 (then Unk0C).
        asset_unk_struct3_unk08 "AssetUnkStruct3_Unk08": i8 = -1,
        /// Overrides the gparam sub-ID (mXX_XX_AABB, replacing BB) like Collision GparamOverride; 255 for none.
        gparam_override "GparamOverride": u8 = 0,
        /// Unknown. The asset's own value of Collision UnkT34.
        asset_unk_struct3_unk0a "AssetUnkStruct3_Unk0A": u8 = 0,
        /// Unknown. The asset's own value of Collision SceneGparam Unk1D.
        asset_unk_struct3_unk0b "AssetUnkStruct3_Unk0B": u8 = 0,
        /// Unknown gparam sub-ID; the asset's own value of Collision SceneGparam Unk20 (MSB version 0x31 and later).
        /// Usually equal to GparamOverride.
        asset_unk_struct3_unk0c "AssetUnkStruct3_Unk0C": i16 = 0,
        /// Unknown. The asset's own value of Collision UnkT4C.
        asset_unk_struct3_unk0e "AssetUnkStruct3_Unk0E": u8 = 0,
        /// The asset's own Collision.TimezonePlayerLightScaleOverride (1 on, 2 off, 0 map default).
        timezone_player_light_scale_override "TimezonePlayerLightScaleOverride": u8 = 0,
        /// The asset's own Collision.PlayerLightScale; negative keeps the map's value.
        player_light_scale "PlayerLightScale": f32 = 0.0,
        /// Disables the asset when the specified map is loaded.
        disable_when_map_loaded_map_id "DisableWhenMapLoadedMapID": [i8; 4] = [0; 4],
        asset_unk_struct3_unk18 "AssetUnkStruct3_Unk18": i32 = 0,
        asset_unk_struct3_unk1c "AssetUnkStruct3_Unk1C": i32 = 0,
        asset_unk_struct3_unk20 "AssetUnkStruct3_Unk20": i32 = 0,
        asset_unk_struct3_unk24 "AssetUnkStruct3_Unk24": i8 = 0,
        asset_unk_struct3_unk25 "AssetUnkStruct3_Unk25": bool = false,
        /// The asset's own Collision.MapGridCreateHeightDetailLimitInfoID; 0 or less uses the map's row.
        map_grid_create_height_detail_limit_info_id "MapGridCreateHeightDetailLimitInfoID": i32 = 0,
    }
}

layout! {
    AssetGparamSettings {
        fields(override_collision_gparam_settings, asset_unk_struct3_unk01, asset_unk_struct3_unk02,
            asset_unk_struct3_unk03, asset_unk_struct3_unk04, asset_unk_struct3_unk08, gparam_override,
            asset_unk_struct3_unk0a, asset_unk_struct3_unk0b, asset_unk_struct3_unk0c, asset_unk_struct3_unk0e,
            timezone_player_light_scale_override, player_light_scale, disable_when_map_loaded_map_id,
            asset_unk_struct3_unk18, asset_unk_struct3_unk1c, asset_unk_struct3_unk20, asset_unk_struct3_unk24,
            asset_unk_struct3_unk25),
        consts(u8: 0, 0), fields(map_grid_create_height_detail_limit_info_id), consts(i32: 0, 0, 0, 0, 0),
    }
}

structs! {
    /// Sound settings of the asset for a character standing on it; the same values as the start of a collision's type
    /// data.
    pub struct AssetSoundSettings as "SoulsFormats.MSBE+Part+Asset+AssetSoundSettings" {
        /// If set, a character standing on the asset uses OutdoorIndoorType and EasyOcclusionID from here; otherwise
        /// from the collision the asset refers to.
        override_collision_sound_settings "OverrideCollisionSoundSettings": bool = false,
        asset_unk_struct4_unk01 "AssetUnkStruct4_Unk01": u8 = 0,
        /// The asset's own Collision.OutdoorIndoorType. Read for parts param version 0x32 and later.
        outdoor_indoor_type "OutdoorIndoorType": u8 = 255,
        /// The asset's own Collision.EasyOcclusionID. Read for parts param version 0x36 and later.
        easy_occlusion_id "EasyOcclusionID": u8 = 0,
    }
}

layout! {
    AssetSoundSettings {
        fields(override_collision_sound_settings, asset_unk_struct4_unk01, outdoor_indoor_type, easy_occlusion_id),
        consts(i32: 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
    }
}
