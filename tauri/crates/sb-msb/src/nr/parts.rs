//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { display_data, display_group_data, entity_data, type_data, gparam_data, scene_gparam_data, grass_data, unk88_data, unk90_data, tile_data, unk_a0_data, unk_a8_data }

entries! {
    Parts "PARTS_PARAM_ST" version 78, names Utf16 unique,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    pub struct Part as "SoulsFormats.MSB_NR+Part" {
        /// The name of this entry.
        name "Name": String = String::from("mXXXXXX_XXXX"),
        instance_id "InstanceID": i32 = -1,
        model_name "ModelName": Option<String> = None,
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        map_studio_layer "MapStudioLayer": i32 = -1,
        sib_path "SibPath": String = String::new(),
        type_index "TypeIndex" (hidden): i32 = 0,
        unk44 "Unk44" (hidden): i32 = 0,
        unk4c "Unk4C" (hidden): i32 = 0,
        unk_b0 "UnkB0" (hidden): i64 = 0,
        unk_b8 "UnkB8" (hidden): i64 = 0,
    }

    pub enum PartData {
        /// Fixed visual geometry. Doesn't seem used much in ER?
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
        Enemy(Enemy) = 2, "Enemies", "cXXXX_XXXX";
        /// A spawn point for the player, or something.
        Player(Player) = 4, "Players", "c0000_XXXX";
        /// Invisible but physical geometry.
        Collision(Collision) = 5, "Collisions", "hXXXXXX";
        /// This is in the same type of a legacy DummyObject, but struct is pretty gutted
        DummyAsset(DummyAsset) = 9, "DummyAssets", "AEGxxx_xxx_xxxx";
        /// An enemy that either isn't used, or is used for a cutscene.
        DummyEnemy(DummyEnemy) = 10, "DummyEnemies", "cXXXX_XXXX";
        /// References an actual collision and causes another map to be loaded while on it.
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXXX_XXXX";
        /// An asset placement in Elden Ring
        Asset(Asset) = 13, "Assets", "AEGxxx_xxx_xxxx";
    }
}

layout! {
    Part {
        offset(name), fields(instance_id), kind(u32), shown_id(i32, type_index), refs(i32, Models, model_name),
        offset(file), fields(position, rotation, scale, unk44, map_studio_layer, unk4c),
        offset(display: display_data), offset(display_group: display_group_data), offset(entity), offset(type),
        offset(gparam: gparam_data), offset(scene_gparam: scene_gparam_data), offset(grass: grass_data),
        offset(unk88: unk88_data), offset(unk90: unk90_data), offset(tile: tile_data), offset(unk_a0: unk_a0_data),
        offset(unk_a8: unk_a8_data), fields(unk_b0, unk_b8),
        at(name) {
            name(utf16),
        },
        at(file) {
            text(utf16, sib_path), align(8),
        },
        at(display: display_data) {
            section(display_data),
        },
        at(display_group: display_group_data) {
            section(display_group_data),
        },
        at(entity) {
            section(entity_data),
        },
        at(type) {
            section(type_data),
        },
        at(gparam: gparam_data) {
            section(gparam_data),
        },
        at(scene_gparam: scene_gparam_data) {
            section(scene_gparam_data),
        },
        at(grass: grass_data) {
            section(grass_data),
        },
        at(unk88: unk88_data) {
            section(unk88_data),
        },
        at(unk90: unk90_data) {
            section(unk90_data),
        },
        at(tile: tile_data) {
            section(tile_data),
        },
        at(unk_a0: unk_a0_data) {
            section(unk_a0_data),
        },
        at(unk_a8: unk_a8_data) {
            section(unk_a8_data),
        },
    }
}

structs! {
    /// Fixed visual geometry. Doesn't seem used much in ER?
    pub struct MapPiece as "SoulsFormats.MSB_NR+Part+MapPiece" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        unk90_data "Unk90Data": Unk90Struct = Unk90Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
    }
}

layout! {
    MapPiece in Section {
        display_data {
            nested(display_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(unk00, unk04),
        }
        gparam_data {
            nested(gparam_data),
        }
        grass_data {
            nested(grass_data),
        }
        unk88_data {
            nested(unk88_data),
        }
        unk90_data {
            nested(unk90_data),
        }
        tile_data {
            nested(tile_data),
        }
        unk_a0_data {
            nested(unk_a0_data),
        }
    }
}

structs! {
    pub struct EntityStruct as "SoulsFormats.MSB_NR+Part+EntityStruct" {
        entity_id "EntityID": u32 = 0,
        /// Enables PartsDrawParamID; otherwise the asset / model param decides. Same as MSBE (nightreign.exe getter
        /// 140E35250).
        is_use_parts_draw_param_id "isUsePartsDrawParamID": u8 = 0,
        /// Assets in m16_00 / m19_00 only: the part is also placed when the block's variation is Variation + 10 (the
        /// block adds 10 when a session flag is set). nightreign.exe 14070078C; MSB Research.md §5.4a.
        variation_also_plus10 "VariationAlsoPlus10": u8 = 0,
        /// The PartsDrawParam row used when isUsePartsDrawParamID is set. Same as MSBE.
        parts_draw_param_id "PartsDrawParamID": i32 = 0,
        override_point_light_shadow_src "OverridePointLightShadowSrc": u8 = 0,
        is_point_light_shadow_src "IsPointLightShadowSrc": u8 = 0,
        override_dir_light_shadow_src "OverrideDirLightShadowSrc": u8 = 0,
        is_dir_light_shadow_src "IsDirLightShadowSrc": u8 = 1,
        override_shadow_dest "OverrideShadowDest": u8 = 0,
        is_shadow_dest "IsShadowDest": u8 = 1,
        override_shadow_only "OverrideShadowOnly": u8 = 0,
        is_shadow_only "IsShadowOnly": u8 = 0,
        override_draw_by_reflect_cam "OverrideDrawByReflectCam": u8 = 0,
        draw_by_reflect_cam "DrawByReflectCam": u8 = 0,
        override_draw_only_reflect_cam "OverrideDrawOnlyReflectCam": u8 = 0,
        draw_only_reflect_cam "DrawOnlyReflectCam": u8 = 0,
        entity_group_ids "EntityGroupIDs": [u32; 8] = [0; 8],
        /// Unknown. Read by nightreign.exe (getter 140E33FA0); ER UnkE3C (copied to the geometry and grass
        /// instances). -1 in retail except 16 assets (2 to 900).
        unk3c "Unk3C": i16 = -1,
        /// Unknown. Read as its own byte (140E34830); ER UnkE3E (a render flag). 1 on 1,724 assets and 357 of 478 map
        /// pieces.
        unk3e "Unk3E": u8 = 0,
        /// Disables ray-traced ambient occlusion for this part. Same offset as MSBE (read as its own byte,
        /// 140E347F0).
        disable_rtao "DisableRTAO": u8 = 0,
        /// RandomAppearParam row (0 = none). One slot 0-99 is drawn per session; the part is placed only if the row
        /// has that slot. Paired rows split the slots, so exactly one of two parts appears. MSB Research.md §5.4a.
        random_appear_param_id "RandomAppearParamID": i32 = 0,
        /// -1 = always placed. Otherwise placed only when it equals the map block's variation: the expedition target
        /// in boss arenas (m16/m18/m19), the lot's variationId in small-base maps. MSB Research.md §5.4a.
        variation "Variation": i32 = -1,
        unk06 "Unk06" (hidden): i16 = 0,
        unk12 "Unk12" (hidden): i16 = 0,
        unk1a "Unk1A" (hidden): u8 = 0,
        unk1b "Unk1B" (hidden): u8 = 0,
        unk48 "Unk48" (hidden): i32 = 0,
        unk4c "Unk4C" (hidden): i32 = 0,
    }
}

layout! {
    EntityStruct {
        fields(entity_id, is_use_parts_draw_param_id, variation_also_plus10, unk06, parts_draw_param_id,
            override_point_light_shadow_src, is_point_light_shadow_src, override_dir_light_shadow_src,
            is_dir_light_shadow_src, override_shadow_dest, is_shadow_dest, unk12, override_shadow_only,
            is_shadow_only, override_draw_by_reflect_cam, draw_by_reflect_cam, override_draw_only_reflect_cam,
            draw_only_reflect_cam, unk1a, unk1b, entity_group_ids, unk3c, unk3e, disable_rtao,
            random_appear_param_id, variation, unk48, unk4c),
    }
}

structs! {
    /// The part's display and draw groups, with an alternate set of each the loader can swap or merge in. Same
    /// six-array layout as MSBE.Part.DisplayDataStruct (from eldenring.exe's loader). Not checked against the NR exe:
    /// the layout rests on the data (Claude/Tools/DisplayGroupSurvey): the second array is only set when UseAltGroups
    /// is, as in ER, and collisions' fourth array always contains their display groups.
    pub struct DisplayStruct as "SoulsFormats.MSB_NR+Part+DisplayStruct" {
        /// The groups shown while the player stands on this part (collisions), or the groups it belongs to for
        /// display.
        display_groups "DisplayGroups": [u32; 8] = [0; 8],
        /// Display groups that replace or are merged into DisplayGroups when UseAltGroups is set.
        alt_display_groups "AltDisplayGroups": [u32; 8] = [0; 8],
        /// When merging, the DisplayGroups bits set here are kept; the rest come from AltDisplayGroups.
        alt_display_groups_mask "AltDisplayGroupsMask": [u32; 8] = [0; 8],
        /// Draw groups the part belongs to: it is drawn while any of them is shown.
        draw_groups "DrawGroups": [u32; 8] = [0; 8],
        /// Draw groups merged into DrawGroups when UseAltGroups is set.
        alt_draw_groups "AltDrawGroups": [u32; 8] = [0; 8],
        /// When merging, the DrawGroups bits set here are kept; the rest come from AltDrawGroups.
        alt_draw_groups_mask "AltDrawGroupsMask": [u32; 8] = [0; 8],
        /// If set, the alternate groups are never merged in, only swapped in whole.
        no_alt_group_merge "NoAltGroupMerge": u8 = 0,
        /// Enables the alternate groups.
        use_alt_groups "UseAltGroups": u8 = 0,
        unk_c2 "UnkC2" (hidden): i16 = 0,
        unk_c4 "UnkC4" (hidden): i16 = -1,
        unk_c6 "UnkC6" (hidden): i16 = 0,
    }
}

layout! {
    DisplayStruct {
        fields(display_groups, alt_display_groups, alt_display_groups_mask, draw_groups, alt_draw_groups,
            alt_draw_groups_mask, no_alt_group_merge, use_alt_groups, unk_c2, unk_c4, unk_c6),
        pattern(0xC0, 0x00),
    }
}

structs! {
    pub struct GparamStruct as "SoulsFormats.MSB_NR+Part+GparamStruct" {
        light_id "LightID": i32 = -1,
        fog_id "FogID": i32 = -1,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    GparamStruct {
        fields(light_id, fog_id, unk08, unk0c, unk10, unk14, unk18, unk1c),
    }
}

structs! {
    pub struct GrassStruct as "SoulsFormats.MSB_NR+Part+GrassStruct" {
        grass_param_ids "GrassParamIds": [i32; 6] = [0; 6],
        unk18 "Unk18" (hidden): i32 = -1,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    GrassStruct {
        fields(grass_param_ids, unk18, unk1c),
    }
}

structs! {
    pub struct Unk88Struct as "SoulsFormats.MSB_NR+Part+Unk88Struct" {
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    Unk88Struct {
        fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c),
    }
}

structs! {
    pub struct Unk90Struct as "SoulsFormats.MSB_NR+Part+Unk90Struct" {
        /// Unknown. Read for assets and map pieces (140E37C50, 140E39820; one byte in 140BB1780). ER UnkStruct9 +0: 1
        /// or 2 set render flags. 0 in retail except one asset (2).
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    Unk90Struct {
        fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c),
    }
}

structs! {
    pub struct TileStruct as "SoulsFormats.MSB_NR+Part+TileStruct" {
        /// The map the part was copied from. -1 bytes when it is the map's own part.
        map_id "MapID": [i8; 4] = [0; 4],
        /// Characters at the start of the name that the game skips to get the part's own name (140E34B10): 13 for
        /// "mAA_BB_CC_DD-" names, else 0. Same as MSBE. Was the int Unk04 (bytes +5..+7 are 0 in retail).
        name_prefix_length "NamePrefixLength": u8 = 0,
        /// Unknown. Read for assets (140E37870); ER: an index into the collisions of the map in MapID, -1 for none. 0
        /// to 8 or -1 on retail assets, -1 on every other part.
        unk0c "Unk0C": i32 = -1,
        /// The instance ID the game uses for the part when 0 or more; -1 uses the part's own InstanceID (140E34AE0).
        /// Copies on LOD tiles carry the original part's instance ID here. Was Unk14.
        source_instance_id "SourceInstanceID": i32 = -1,
        unk05 "Unk05" (hidden): u8 = 0,
        unk06 "Unk06" (hidden): i16 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    TileStruct {
        fields(map_id, name_prefix_length, unk05, unk06, unk08, unk0c, unk10, source_instance_id, unk18, unk1c),
    }
}

structs! {
    pub struct UnkA0Struct as "SoulsFormats.MSB_NR+Part+UnkA0Struct" {
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    UnkA0Struct {
        fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c),
    }
}

structs! {
    pub struct Enemy as "SoulsFormats.MSB_NR+Part+Enemy" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        npc_think_param_id "NpcThinkParamId": i32 = 0,
        npc_param_id "NpcParamId": i32 = 0,
        talk_id "TalkID": i32 = 0,
        /// Unknown. Read with BackupEventAnimID when the character is set up (getter 140E35DA0, caller 14042A650). 1
        /// on 230 retail enemies and 22 dummy enemies. ER UnkT15.
        unk15 "Unk15": u8 = 0,
        platoon_id "PlatoonId": i16 = 0,
        chara_init_param_id "CharaInitParamId": i32 = -1,
        /// A ScenarioPlacementParam row ID (retail 101-309). Read by getter 140E35D30, which has no direct callers;
        /// the scenario key in UnkA8Data is what selects the row in the traced code.
        scenario_placement_param_id "ScenarioPlacementParamID": i16 = -1,
        /// A second set of SpEffectSetParam IDs: CS::MapStudioSpEffectEquipCtrl gives slots 16-31 from these only
        /// when the character's alternate flag (+1F9h bit 2) is set. MSB Research.md §5.4.
        condemned_sp_effect_set_param_ids "CondemnedSpEffectSetParamIds": [i32; 4] = [0; 4],
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        /// Unknown. Read by the loading screen (CS::LoadingScreen#2, 1409DCF8F). 1 on 298 retail enemies, 2 on 10.
        unk3c "Unk3C": i8 = -1,
        /// Unknown. Read by the ChrIns constructor (1403C687A) and 1404D3FAE. -1, or 0 to 575 (often multiples of
        /// 10).
        unk3e "Unk3E": i16 = -1,
        sp_effect_set_param_ids "SpEffectSetParamIds": [i32; 4] = [0; 4],
        /// CS::CSMsbPartsEne::CheckGetOverridePrivateItemLotId (140E356F5): the first pair whose event flag is on
        /// gives OverrideItemLotParamID instead of the normal drop. Same as Event.TeamFight. Retail: 20 boss enemies
        /// in m47-m49, e.g. 47800300 -> 6850000, 47800301 -> 6851000. Was Unk50.
        override_item_lot_event_flag_id0 "OverrideItemLotEventFlagID0": i32 = 0,
        /// The item lot of OverrideItemLotEventFlagID0. -1 or 0 for none. Was Unk54.
        override_item_lot_param_id0 "OverrideItemLotParamID0": i32 = -1,
        /// Second pair of the item lot override (see OverrideItemLotEventFlagID0). Was Unk58.
        override_item_lot_event_flag_id1 "OverrideItemLotEventFlagID1": i32 = 0,
        /// The item lot of OverrideItemLotEventFlagID1. Was Unk5C.
        override_item_lot_param_id1 "OverrideItemLotParamID1": i32 = -1,
        /// NpcParam row used in place of NpcParamId when non-zero and a character creation flag is set (callers
        /// 1403E6138, 1403E6567, 140F7AA4D; the flag's meaning wasn't traced). 0 for none. Retail: 78 enemies, all in
        /// the m47-m49 boss maps, equal to NpcParamId or a variant of it (78100010 -> 78100020). Was Unk60.
        alt_npc_param_id "AltNpcParamId": i32 = 0,
        hit_part_name "HitPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part+Collision")]:
            Option<String> = None,
        patrol_route_name "PatrolRouteName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Event+PatrolRoute")]:
            Option<String> = None,
        unk00 "Unk00" (hidden): i32 = -1,
        unk04 "Unk04" (hidden): i32 = -1,
        unk14 "Unk14" (hidden): u8 = 0,
        unk24 "Unk24" (hidden): i32 = -1,
        unk3d "Unk3D" (hidden): u8 = 0,
        unk64 "Unk64" (hidden): i32 = 0,
        unk68 "Unk68" (hidden): i32 = 0,
        unk6c "Unk6C" (hidden): i32 = 0,
        offset70 "Offset70" (hidden): i64 = 0,
        unk78_data "Unk78Data" (hidden): EnemyUnk78Struct = EnemyUnk78Struct::default(),
    }
}

layout! {
    Enemy in Section {
        display_data {
            nested(display_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(unk00, unk04, npc_think_param_id, npc_param_id, talk_id, unk14, unk15, platoon_id,
                chara_init_param_id),
            refs(i32, Parts, hit_part_name), refs(i16, Events.PatrolRoute, patrol_route_name),
            fields(scenario_placement_param_id, unk24, condemned_sp_effect_set_param_ids, backup_event_anim_id,
                unk3c, unk3d, unk3e, sp_effect_set_param_ids, override_item_lot_event_flag_id0,
                override_item_lot_param_id0, override_item_lot_event_flag_id1, override_item_lot_param_id1,
                alt_npc_param_id, unk64, unk68, unk6c, offset70),
            offset(offset78: any), hook(enemy_type_data),
            at(offset78) {
                nested(unk78_data),
            },
        }
        gparam_data {
            nested(gparam_data),
        }
        unk88_data {
            nested(unk88_data),
        }
        tile_data {
            nested(tile_data),
        }
        unk_a8_data {
            nested(unk_a8_data),
        }
    }
}

structs! {
    pub struct UnkA8Struct as "SoulsFormats.MSB_NR+Part+UnkA8Struct" {
        /// Matches ScenarioPlacementParam u16 at +4 (retail 4-52). -1 = none.
        scenario_placement_key0 "ScenarioPlacementKey0": i16 = -1,
        /// Matches ScenarioPlacementParam u16 at +6 (retail 0-10, 51, 52). -1 = none.
        scenario_placement_key1 "ScenarioPlacementKey1": i16 = -1,
        /// Matches ScenarioPlacementParam byte at +8 (retail 1-5). -1 = none.
        scenario_placement_step "ScenarioPlacementStep": i16 = -1,
        unk06 "Unk06" (hidden): i16 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
    }
}

layout! {
    UnkA8Struct {
        fields(scenario_placement_key0, scenario_placement_key1, scenario_placement_step, unk06, unk08, unk0c),
    }
}

structs! {
    pub struct EnemyInnerStruct as "SoulsFormats.MSB_NR+Part+EnemyBase+EnemyUnk78Struct+EnemyInnerStruct" {
        unk00 "Unk00": i32 = -1,
        unk04 "Unk04": i16 = -1,
        unk06 "Unk06": i16 = 10,
    }
}

layout! {
    EnemyInnerStruct {
        fields(unk00, unk04, unk06),
    }
}

structs! {
    pub struct EnemyUnk78Struct as "SoulsFormats.MSB_NR+Part+EnemyBase+EnemyUnk78Struct" {
        inner_struct1 "InnerStruct1": EnemyInnerStruct = EnemyInnerStruct::default(),
        inner_struct2 "InnerStruct2": EnemyInnerStruct = EnemyInnerStruct::default(),
        inner_struct3 "InnerStruct3": EnemyInnerStruct = EnemyInnerStruct::default(),
        inner_struct4 "InnerStruct4": EnemyInnerStruct = EnemyInnerStruct::default(),
        inner_struct5 "InnerStruct5": EnemyInnerStruct = EnemyInnerStruct::default(),
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": f32 = 1.0,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
    }
}

layout! {
    EnemyUnk78Struct {
        fields(unk00, unk04), nested(inner_struct1), nested(inner_struct2), nested(inner_struct3),
        nested(inner_struct4), nested(inner_struct5), fields(unk30, unk34, unk38, unk3c),
    }
}

structs! {
    /// A spawn point for the player, or something.
    pub struct Player as "SoulsFormats.MSB_NR+Part+Player" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
    }
}

layout! {
    Player in Section {
        display_data {
            nested(display_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(unk00, unk04, unk08, unk0c),
        }
        unk88_data {
            nested(unk88_data),
        }
        tile_data {
            nested(tile_data),
        }
    }
}

structs! {
    /// Invisible but physical geometry.
    pub struct Collision as "SoulsFormats.MSB_NR+Part+Collision" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        display_group_data "DisplayGroupData": DisplayGroupStruct = DisplayGroupStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        hit_filter_id "HitFilterID": u8 = 8,
        /// Sound state while standing here: 0 Outdoor, 1 IndoorHalf, 2 IndoorAll, -1 default. Same as MSBE.
        outdoor_indoor_type "OutdoorIndoorType": i8 = -1,
        /// Wwise EasyOcclusionID state while standing here. Same as MSBE.
        easy_occlusion_id "EasyOcclusionID": u8 = 0,
        /// Unknown float. Read through an asset's fallback getter (140E38190, the asset's
        /// GparamSettings.GparamSettings_Unk04). 0 on 647 retail collisions, else 64.81, 92.33, 100.98 or 2.4.
        unk04 "Unk04": f32 = 0.0,
        /// Overrides MapDefaultInfoParam PlayerLigntScale while standing here (>= 0 wins). Same as MSBE.
        player_light_scale "PlayerLightScale": f32 = -1.0,
        location_text_id "LocationTextID": i32 = -1,
        /// Unknown. Read for collisions (140E39450); an asset's CollisionSettings.CollisionSettings_Unk28 falls back
        /// to it. ER UnkT1C (a second place-name text ID). -1 in retail except one collision (0).
        unk1c "Unk1C": i32 = -1,
        play_region_id "PlayRegionID": i32 = -1,
        /// Unknown. Read through an asset's fallback getter (140E36C50, the asset's
        /// CollisionSettings.CollisionSettings_Unk04). 1 on 39 retail collisions.
        unk26 "Unk26": u8 = 0,
        /// Unknown. Read for collisions (140E39280); an asset's GparamSettings.GparamSettings_Unk0A falls back to it.
        /// 0 or 2 in retail.
        unk34 "Unk34": u8 = 0,
        /// The gparam sub-ID override (ER: mXX_XX_AABB, replaces BB). An asset's GparamSettings.GparamOverride falls
        /// back to it (140E389C0). -1 for none; 0 on 9 retail collisions. Was Unk35.
        gparam_override "GparamOverride": i8 = -1,
        /// Unknown. With the hidden short after it, a pair the asset fallback getter reads by index (140E37070, the
        /// asset's CollisionSettings.CollisionSettings_Unk14). -1 in retail except two collisions (10000).
        unk3c "Unk3C": i16 = -1,
        /// Unknown. Read for collisions (140E39200); an asset's GparamSettings.GparamSettings_Unk0E falls back to it.
        /// ER UnkT4C. 0 in retail.
        unk_t4c "UnkT4C": u8 = 0,
        /// 1 on, 2 off, else the param decides (time-zone player light scale). Same as MSBE.
        timezone_player_light_scale_override "TimezonePlayerLightScaleOverride": u8 = 0,
        /// Overrides the open-character activate threshold while standing here (>= 0 wins). Same as MSBE.
        open_chr_activate_threshold "OpenChrActivateThreshold": i16 = -1,
        unk01 "Unk01" (hidden): i8 = -1,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk24 "Unk24" (hidden): i16 = -1,
        unk27 "Unk27" (hidden): u8 = 0,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = -1,
        unk30 "Unk30" (hidden): i32 = -1,
        unk36 "Unk36" (hidden): i16 = 0,
        unk38 "Unk38" (hidden): i32 = -1,
        unk3e "Unk3E" (hidden): i16 = -1,
        unk40 "Unk40" (hidden): i32 = 0,
        hit_unk44 "HitUnk44" (hidden): i32 = 0,
        unk48 "Unk48" (hidden): i32 = 0,
    }
}

layout! {
    Collision in Section {
        display_data {
            nested(display_data),
        }
        display_group_data {
            nested(display_group_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(hit_filter_id, unk01, outdoor_indoor_type, easy_occlusion_id, unk04, unk08, unk0c, unk10,
                player_light_scale, location_text_id, unk1c, play_region_id, unk24, unk26, unk27, unk28, unk2c,
                unk30, unk34, gparam_override, unk36, unk38, unk3c, unk3e, unk40, hit_unk44, unk48, unk_t4c,
                timezone_player_light_scale_override, open_chr_activate_threshold),
        }
        gparam_data {
            nested(gparam_data),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        unk88_data {
            nested(unk88_data),
        }
        tile_data {
            nested(tile_data),
        }
        unk_a0_data {
            nested(unk_a0_data),
        }
    }
}

structs! {
    pub struct DisplayGroupStruct as "SoulsFormats.MSB_NR+Part+DisplayGroupStruct" {
        /// A display group number added to DispGroups (ER: the connect collision ORs bit Condition into the draw mask
        /// together with DispGroups). -1 = none. Read by nightreign.exe as an int (140E39400) and as bytes 0-2.
        condition "Condition": i32 = -1,
        disp_groups "DispGroups": [u32; 8] = [0; 8],
        unk24 "Unk24" (hidden): i16 = 0,
        unk26 "Unk26" (hidden): i16 = -1,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
        unk40 "Unk40" (hidden): i32 = 0,
        unk44 "Unk44" (hidden): i32 = 0,
    }
}

layout! {
    DisplayGroupStruct {
        fields(condition, disp_groups, unk24, unk26, unk28, unk2c, unk30, unk34, unk38, unk3c, unk40, unk44),
    }
}

structs! {
    pub struct SceneGparamStruct as "SoulsFormats.MSB_NR+Part+SceneGparamStruct" {
        transition_time "TransitionTime": f32 = -1.0,
        /// ER GparamSubID_Base. Not seen read by nightreign.exe (only set to -1 with +19..+1B when a part is created
        /// at run time, 140E35123); kept because Smithbox's lighting preview uses it as the scene gparam sub-ID. -1
        /// on 608 of 675 retail collisions, else 0 to 4.
        unk18 "Unk18": i8 = -1,
        /// Unknown. Read for collisions (140E391C0); an asset's GparamSettings.GparamSettings_Unk0B falls back to it.
        /// -1 or 0 in retail.
        unk1d "Unk1D": i8 = -1,
        /// A gparam sub-ID read for collisions (140E392A0, parts param version 0x31 and later; older versions read
        /// Unk1C); an asset's GparamSettings.GparamSettings_Unk0C falls back to it. ER: overrides
        /// MapGdRegionInfoParam mapRegionId when 0 or more (not confirmed). -1 in retail except 9 collisions (0, 30).
        unk20 "Unk20": i16 = -1,
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = 0,
        unk19 "Unk19" (hidden): i8 = -1,
        unk1a "Unk1A" (hidden): i16 = -1,
        unk1c "Unk1C" (hidden): i8 = -1,
        unk1e "Unk1E" (hidden): i16 = 0,
        unk22 "Unk22" (hidden): i16 = 0,
        unk24 "Unk24" (hidden): i32 = 0,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
        unk40 "Unk40" (hidden): i32 = 0,
        unk44 "Unk44" (hidden): i32 = 0,
        unk48 "Unk48" (hidden): i32 = 0,
        unk4c "Unk4C" (hidden): i32 = 0,
    }
}

layout! {
    SceneGparamStruct {
        fields(unk00, unk04, unk08, unk0c, transition_time, unk14, unk18, unk19, unk1a, unk1c, unk1d, unk1e, unk20,
            unk22, unk24, unk28, unk2c, unk30, unk34, unk38, unk3c, unk40, unk44, unk48, unk4c),
    }
}

structs! {
    /// This is in the same type of a legacy DummyObject, but struct is pretty gutted
    pub struct DummyAsset as "SoulsFormats.MSB_NR+Part+DummyAsset" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = -1,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = -1,
        unk14 "Unk14" (hidden): i32 = -1,
        unk18 "Unk18" (hidden): i32 = -1,
        unk1c "Unk1C" (hidden): i32 = -1,
    }
}

layout! {
    DummyAsset in Section {
        display_data {
            nested(display_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c),
        }
        gparam_data {
            nested(gparam_data),
        }
        unk88_data {
            nested(unk88_data),
        }
        tile_data {
            nested(tile_data),
        }
    }
}

structs! {
    /// An enemy that either isn't used, or is used for a cutscene.
    pub struct DummyEnemy as "SoulsFormats.MSB_NR+Part+DummyEnemy" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a8_data "UnkA8Data": Option<UnkA8Struct> = Some(UnkA8Struct::default()),
        npc_think_param_id "NpcThinkParamId": i32 = 0,
        npc_param_id "NpcParamId": i32 = 0,
        talk_id "TalkID": i32 = 0,
        /// Unknown. Read with BackupEventAnimID when the character is set up (getter 140E35DA0, caller 14042A650). 1
        /// on 230 retail enemies and 22 dummy enemies. ER UnkT15.
        unk15 "Unk15": u8 = 0,
        platoon_id "PlatoonId": i16 = 0,
        chara_init_param_id "CharaInitParamId": i32 = -1,
        /// A ScenarioPlacementParam row ID (retail 101-309). Read by getter 140E35D30, which has no direct callers;
        /// the scenario key in UnkA8Data is what selects the row in the traced code.
        scenario_placement_param_id "ScenarioPlacementParamID": i16 = -1,
        /// A second set of SpEffectSetParam IDs: CS::MapStudioSpEffectEquipCtrl gives slots 16-31 from these only
        /// when the character's alternate flag (+1F9h bit 2) is set. MSB Research.md §5.4.
        condemned_sp_effect_set_param_ids "CondemnedSpEffectSetParamIds": [i32; 4] = [0; 4],
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        /// Unknown. Read by the loading screen (CS::LoadingScreen#2, 1409DCF8F). 1 on 298 retail enemies, 2 on 10.
        unk3c "Unk3C": i8 = -1,
        /// Unknown. Read by the ChrIns constructor (1403C687A) and 1404D3FAE. -1, or 0 to 575 (often multiples of
        /// 10).
        unk3e "Unk3E": i16 = -1,
        sp_effect_set_param_ids "SpEffectSetParamIds": [i32; 4] = [0; 4],
        /// CS::CSMsbPartsEne::CheckGetOverridePrivateItemLotId (140E356F5): the first pair whose event flag is on
        /// gives OverrideItemLotParamID instead of the normal drop. Same as Event.TeamFight. Retail: 20 boss enemies
        /// in m47-m49, e.g. 47800300 -> 6850000, 47800301 -> 6851000. Was Unk50.
        override_item_lot_event_flag_id0 "OverrideItemLotEventFlagID0": i32 = 0,
        /// The item lot of OverrideItemLotEventFlagID0. -1 or 0 for none. Was Unk54.
        override_item_lot_param_id0 "OverrideItemLotParamID0": i32 = -1,
        /// Second pair of the item lot override (see OverrideItemLotEventFlagID0). Was Unk58.
        override_item_lot_event_flag_id1 "OverrideItemLotEventFlagID1": i32 = 0,
        /// The item lot of OverrideItemLotEventFlagID1. Was Unk5C.
        override_item_lot_param_id1 "OverrideItemLotParamID1": i32 = -1,
        /// NpcParam row used in place of NpcParamId when non-zero and a character creation flag is set (callers
        /// 1403E6138, 1403E6567, 140F7AA4D; the flag's meaning wasn't traced). 0 for none. Retail: 78 enemies, all in
        /// the m47-m49 boss maps, equal to NpcParamId or a variant of it (78100010 -> 78100020). Was Unk60.
        alt_npc_param_id "AltNpcParamId": i32 = 0,
        hit_part_name "HitPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part+Collision")]:
            Option<String> = None,
        patrol_route_name "PatrolRouteName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Event+PatrolRoute")]:
            Option<String> = None,
        unk00 "Unk00" (hidden): i32 = -1,
        unk04 "Unk04" (hidden): i32 = -1,
        unk14 "Unk14" (hidden): u8 = 0,
        unk24 "Unk24" (hidden): i32 = -1,
        unk3d "Unk3D" (hidden): u8 = 0,
        unk64 "Unk64" (hidden): i32 = 0,
        unk68 "Unk68" (hidden): i32 = 0,
        unk6c "Unk6C" (hidden): i32 = 0,
        offset70 "Offset70" (hidden): i64 = 0,
        unk78_data "Unk78Data" (hidden): EnemyUnk78Struct = EnemyUnk78Struct::default(),
    }
}

layout! {
    DummyEnemy in Section {
        display_data {
            unread(unk_a8_data = None), nested(display_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(unk00, unk04, npc_think_param_id, npc_param_id, talk_id, unk14, unk15, platoon_id,
                chara_init_param_id),
            refs(i32, Parts, hit_part_name), refs(i16, Events.PatrolRoute, patrol_route_name),
            fields(scenario_placement_param_id, unk24, condemned_sp_effect_set_param_ids, backup_event_anim_id,
                unk3c, unk3d, unk3e, sp_effect_set_param_ids, override_item_lot_event_flag_id0,
                override_item_lot_param_id0, override_item_lot_event_flag_id1, override_item_lot_param_id1,
                alt_npc_param_id, unk64, unk68, unk6c, offset70),
            offset(offset78: any), hook(dummy_enemy_type_data),
            at(offset78) {
                nested(unk78_data),
            },
        }
        gparam_data {
            nested(gparam_data),
        }
        unk88_data {
            nested(unk88_data),
        }
        tile_data {
            nested(tile_data),
        }
    }
}

structs! {
    /// References an actual collision and causes another map to be loaded while on it.
    pub struct ConnectCollision as "SoulsFormats.MSB_NR+Part+ConnectCollision" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        display_group_data "DisplayGroupData": DisplayGroupStruct = DisplayGroupStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        /// The map loaded while standing on the parent collision (bytes AA BB CC DD; -1 counts as 0).
        map_id "MapID": [i8; 4] = [0; 4],
        parent_hit_name "ParentHitName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        unk08 "Unk08" (hidden): i16 = 0,
        unk0a "Unk0A" (hidden): i8 = -1,
        unk0b "Unk0B" (hidden): i8 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
    }
}

layout! {
    ConnectCollision in Section {
        display_data {
            nested(display_data),
        }
        display_group_data {
            nested(display_group_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            refs(i32, Parts.Collision, parent_hit_name), fields(map_id, unk08, unk0a, unk0b, unk0c),
        }
        unk88_data {
            nested(unk88_data),
        }
        tile_data {
            nested(tile_data),
        }
        unk_a0_data {
            nested(unk_a0_data),
        }
    }
}

structs! {
    /// An asset placement in Elden Ring
    pub struct Asset as "SoulsFormats.MSB_NR+Part+Asset" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        display_group_data "DisplayGroupData": DisplayGroupStruct = DisplayGroupStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        unk90_data "Unk90Data": Unk90Struct = Unk90Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        /// The asset's own collision settings (MSBE AssetCollisionSettings).
        collision_settings "CollisionSettings": AssetCollisionSettings = AssetCollisionSettings::default(),
        /// Unknown struct (MSBE AssetUnkStruct2).
        inner_struct70 "InnerStruct70": AssetUnkStruct70 = AssetUnkStruct70::default(),
        /// The asset's own collision gparam / light settings (MSBE AssetGparamSettings).
        gparam_settings "GparamSettings": AssetGparamSettings = AssetGparamSettings::default(),
        /// The asset's own collision sound settings (MSBE AssetSoundSettings).
        sound_settings "SoundSettings": AssetSoundSettings = AssetSoundSettings::default(),
        /// Unknown. Read as a byte (getter 140E37030). ER UnkT00. 1 on 215 retail assets.
        unk00 "Unk00": u8 = 0,
        /// 11-16 replace the geometry param collisionType; other values keep it. Same as MSBE.
        collision_type_override "CollisionTypeOverride": u8 = 0,
        /// Unknown. Read for assets (140E378C0, 140426D90). Retail: -1, or BreakItemLotParamID + 500 on most of the
        /// 366 assets that set it, so probably a second item lot.
        unk04 "Unk04": i32 = -1,
        /// Unknown. Read for assets (140E36A60). ER UnkT10: a condition on a flag of the owning object (0 always, 1
        /// when set, 2 when not set, 3 never). 1 on 66 retail assets, 3 on 2.
        unk10 "Unk10": u8 = 0,
        /// Unknown. Read for assets (140E38FE0). ER uses this offset for breaking adjacent assets with this one. 1 on
        /// 68 retail assets.
        unk11 "Unk11": u8 = 0,
        /// Unknown. Read with the next int (140E38990). 0 in retail except 15 assets (1, 6, 8, 23, 25).
        unk14 "Unk14": i32 = 0,
        asset_sfx_param_relative_id "AssetSfxParamRelativeID": i16 = -1,
        /// Item lot given when the asset is picked up. Same offset as MSBE.
        pick_up_item_lot_param_id "PickUpItemLotParamID": i32 = -1,
        /// Item lot given when the asset breaks. Same offset as MSBE. Was ItemLotParamMapID.
        break_item_lot_param_id "BreakItemLotParamID": i32 = -1,
        part_index1 "PartIndex1": i32 = -1,
        part_index2 "PartIndex2": i32 = -1,
        part_index3 "PartIndex3": i32 = -1,
        part_index4 "PartIndex4": i32 = -1,
        part_index5 "PartIndex5": i32 = -1,
        part_index6 "PartIndex6": i32 = -1,
        /// Unknown; the first of an int array the game reads by index (140E38930). Smithbox's Map Animation tool
        /// reads it as the asset's pose. -1 on most retail assets, else 0 to 42.
        unk58 "Unk58": i32 = -1,
        part_name1 "PartName1" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]: Option<String> = None,
        part_name2 "PartName2" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]: Option<String> = None,
        part_name3 "PartName3" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]: Option<String> = None,
        part_name4 "PartName4" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]: Option<String> = None,
        part_name5 "PartName5" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]: Option<String> = None,
        part_name6 "PartName6" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]: Option<String> = None,
        unk02 "Unk02" (hidden): i16 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk12 "Unk12" (hidden): i8 = -1,
        unk13 "Unk13" (hidden): u8 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1e "Unk1E" (hidden): i16 = -1,
        unk20 "Unk20" (hidden): i32 = -1,
        unk24 "Unk24" (hidden): i32 = -1,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = -1,
        unk50 "Unk50" (hidden): i32 = -1,
        unk5c "Unk5C" (hidden): i32 = -1,
        unk60 "Unk60" (hidden): i32 = -1,
        unk64 "Unk64" (hidden): i32 = -1,
        offset70 "Offset70" (hidden): i64 = 0,
    }
}

layout! {
    Asset in Section {
        display_data {
            nested(display_data),
        }
        display_group_data {
            nested(display_group_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(unk00, collision_type_override, unk02, unk04, unk08, unk0c, unk10, unk11, unk12, unk13, unk14,
                unk18, asset_sfx_param_relative_id, unk1e, unk20, unk24, unk28, unk2c, pick_up_item_lot_param_id,
                break_item_lot_param_id),
            shown_refs(i32, Parts, part_name1, part_index1), fields(unk3c),
            shown_refs(i32, Parts, part_name2, part_index2), shown_refs(i32, Parts, part_name3, part_index3),
            shown_refs(i32, Parts, part_name4, part_index4), shown_refs(i32, Parts, part_name5, part_index5),
            fields(unk50), shown_refs(i32, Parts, part_name6, part_index6), fields(unk58, unk5c, unk60, unk64),
            offset(offset68: any), offset(offset70: any), offset(offset78: any), offset(offset80: any),
            hook(asset_type_data),
            at(offset68) {
                nested(collision_settings),
            },
            at(offset70) {
                nested(inner_struct70),
            },
            at(offset78) {
                nested(gparam_settings),
            },
            at(offset80) {
                nested(sound_settings),
            },
        }
        gparam_data {
            nested(gparam_data),
        }
        grass_data {
            nested(grass_data),
        }
        unk88_data {
            nested(unk88_data),
        }
        unk90_data {
            nested(unk90_data),
        }
        tile_data {
            nested(tile_data),
        }
        unk_a0_data {
            nested(unk_a0_data),
        }
        unk_a8_data {
            nested(unk_a8_data),
        }
    }
}

structs! {
    pub struct AssetCollisionSettings as "SoulsFormats.MSB_NR+Part+Asset+AssetCollisionSettings" {
        /// If set, the fields of this struct are used instead of those of the asset's collision. Was the short Unk00.
        /// 1 on 1,773 retail assets.
        override_collision_settings "OverrideCollisionSettings": u8 = 0,
        /// The asset's own Collision Unk26 (140E36C50). Was the low byte of the short Unk04.
        collision_settings_unk04 "CollisionSettings_Unk04": u8 = 0,
        /// The asset's own Collision Unk3C (index 0 of the pair read by 140E37070). Was the low half of the int
        /// Unk14. -1 in retail.
        collision_settings_unk14 "CollisionSettings_Unk14": i16 = -1,
        /// The asset's own Collision LocationTextID (140E37310). Was Unk24. -1 in retail.
        location_text_id "LocationTextID": i32 = -1,
        /// The asset's own Collision Unk1C (140E38290). -1 in retail.
        collision_settings_unk28 "CollisionSettings_Unk28": i32 = -1,
        /// The asset's own Collision PlayRegionID (140E37590). Was Unk2C. -1 in retail.
        play_region_id "PlayRegionID": i32 = -1,
        unk01 "Unk01" (hidden): u8 = 0,
        unk02 "Unk02" (hidden): i16 = -1,
        unk05 "Unk05" (hidden): u8 = 0,
        unk06 "Unk06" (hidden): i16 = -1,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = -1,
        unk16 "Unk16" (hidden): i16 = -1,
        unk18 "Unk18" (hidden): i32 = -1,
        unk1c "Unk1C" (hidden): i32 = -1,
        unk20 "Unk20" (hidden): i32 = 0,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
    }
}

layout! {
    AssetCollisionSettings {
        fields(override_collision_settings, unk01, unk02, collision_settings_unk04, unk05, unk06, unk08, unk0c,
            unk10, collision_settings_unk14, unk16, unk18, unk1c, unk20, location_text_id, collision_settings_unk28,
            play_region_id, unk30, unk34, unk38, unk3c),
    }
}

structs! {
    pub struct AssetUnkStruct70 as "SoulsFormats.MSB_NR+Part+Asset+AssetUnkStruct70" {
        /// Unknown. Read for assets (140E38040). -1, or 100 on 5,438 retail assets.
        unk_struct70_unk04 "UnkStruct70_Unk04": i32 = -1,
        /// Unknown float. Read by 140CDEF46. -1 in retail.
        unk_struct70_unk14 "UnkStruct70_Unk14": f32 = 0.0,
        /// Unknown. Read for assets (140E38410). -1, or 4 on 2,775 retail assets.
        unk_struct70_unk1c "UnkStruct70_Unk1C": i8 = -1,
        unk00 "Unk00" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = -1,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1d "Unk1D" (hidden): i8 = -1,
        unk1e "Unk1E" (hidden): i16 = -1,
        unk20 "Unk20" (hidden): i32 = 0,
        unk24 "Unk24" (hidden): i32 = 0,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
    }
}

layout! {
    AssetUnkStruct70 {
        fields(unk00, unk_struct70_unk04, unk08, unk0c, unk10, unk_struct70_unk14, unk18, unk_struct70_unk1c, unk1d,
            unk1e, unk20, unk24, unk28, unk2c, unk30, unk34, unk38, unk3c),
    }
}

structs! {
    pub struct AssetGparamSettings as "SoulsFormats.MSB_NR+Part+Asset+AssetGparamSettings" {
        /// If set, the fields of this struct are used instead of those of the asset's collision. Was the int Unk00. 1
        /// on 107 retail assets.
        override_collision_gparam_settings "OverrideCollisionGparamSettings": u8 = 0,
        /// The asset's own Collision Unk04 (140E38190). Retail values match the collisions' (64.81, 92.33, 100.98,
        /// 2.4).
        gparam_settings_unk04 "GparamSettings_Unk04": f32 = 0.0,
        /// The asset's own Collision GparamOverride (140E389C0). Was the high byte of the short Unk08. -1 for none.
        gparam_override "GparamOverride": i8 = -1,
        /// The asset's own Collision Unk34 (140E36F30). 0 or 2 in retail.
        gparam_settings_unk0a "GparamSettings_Unk0A": u8 = 0,
        /// The asset's own scene gparam Unk1D of the collision (140E36D50, parts param version 0x41 and later).
        gparam_settings_unk0b "GparamSettings_Unk0B": i8 = -1,
        /// The asset's own scene gparam Unk20 of the collision (140E37190). -1, 30 or 0 in retail.
        gparam_settings_unk0c "GparamSettings_Unk0C": i16 = -1,
        /// The asset's own Collision UnkT4C (140E36E50). Was the low byte of the short Unk0E. 0 in retail.
        gparam_settings_unk0e "GparamSettings_Unk0E": u8 = 0,
        /// The asset's own Collision TimezonePlayerLightScaleOverride (140E37B40): 1 on, 2 off, 0 keeps the map's
        /// value. Was the high byte of the short Unk0E. 0 in retail.
        timezone_player_light_scale_override "TimezonePlayerLightScaleOverride": u8 = 0,
        unk01 "Unk01" (hidden): u8 = 0,
        unk02 "Unk02" (hidden): i16 = 0,
        unk08 "Unk08" (hidden): i8 = -1,
        unk10 "Unk10" (hidden): f32 = 0.0,
        unk14 "Unk14" (hidden): i32 = -1,
        unk18 "Unk18" (hidden): i32 = -1,
        unk1c "Unk1C" (hidden): i32 = -1,
        unk20 "Unk20" (hidden): i32 = -1,
        unk24 "Unk24" (hidden): i8 = -1,
        unk25 "Unk25" (hidden): u8 = 0,
        unk26 "Unk26" (hidden): i16 = 0,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
    }
}

layout! {
    AssetGparamSettings {
        fields(override_collision_gparam_settings, unk01, unk02, gparam_settings_unk04, unk08, gparam_override,
            gparam_settings_unk0a, gparam_settings_unk0b, gparam_settings_unk0c, gparam_settings_unk0e,
            timezone_player_light_scale_override, unk10, unk14, unk18, unk1c, unk20, unk24, unk25, unk26, unk28,
            unk2c, unk30, unk34, unk38, unk3c),
    }
}

structs! {
    /// The asset's own collision sound settings (MSBE AssetSoundSettings).
    pub struct AssetSoundSettings as "SoulsFormats.MSB_NR+Part+Asset+AssetSoundSettings" {
        /// If set, the fields of this struct are used instead of those of the asset's collision. Was Unk00. 1 on 414
        /// retail assets.
        override_collision_sound_settings "OverrideCollisionSoundSettings": u8 = 0,
        /// The asset's own Collision OutdoorIndoorType (140E38630, parts param version 0x32 and later). Was Unk02.
        outdoor_indoor_type "OutdoorIndoorType": i8 = -1,
        /// The asset's own Collision EasyOcclusionID (140E38730, parts param version 0x36 and later). Was the hidden
        /// Unk03. 0 in retail.
        easy_occlusion_id "EasyOcclusionID": u8 = 0,
        unk01 "Unk01" (hidden): i8 = -1,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
        unk20 "Unk20" (hidden): i32 = 0,
        unk24 "Unk24" (hidden): i32 = 0,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
    }
}

layout! {
    AssetSoundSettings {
        fields(override_collision_sound_settings, unk01, outdoor_indoor_type, easy_occlusion_id, unk04, unk08,
            unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34, unk38, unk3c),
    }
}
