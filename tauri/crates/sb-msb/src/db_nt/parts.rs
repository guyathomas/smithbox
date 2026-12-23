//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs};
use sb_io::Vector3;

sections! { display_data, display_group_data, entity_data, type_data, gparam_data, scene_gparam_data, grass_data, unk88_data, unk90_data, tile_data, unk_a0_data, unk_a8_data }

entries! {
    Parts "PARTS_PARAM_ST" version 78, names Utf16 unique,
    kind |r| u32 at 12;
    label |v| format!("{} {}", v.kind().name, v.name);

    pub struct Part as "SoulsFormats.MSB_DB_NT+Part" {
        name "Name": String = String::from("mXXXXXX_XXXX"),
        instance_id "InstanceID": i32 = -1,
        model_name "ModelName": Option<String> = None,
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        unk44 "Unk44": i32 = 0,
        map_studio_layer "MapStudioLayer": i32 = -1,
        sib_path "SibPath": String = String::new(),
        type_index "TypeIndex" (hidden): i32 = 0,
        unk4c "Unk4C" (hidden): i32 = 0,
        unk50 "Unk50" (hidden): i32 = 0,
        unk54 "Unk54" (hidden): i32 = 0,
        unk_b0 "UnkB0" (hidden): i64 = 0,
        unk_b8 "UnkB8" (hidden): i64 = 0,
        /// Which blocks the file lacked, as `Entry::missing_blocks` says.
        missing_blocks "MissingBlocks" (hidden): i64 = 0,
    }

    pub enum PartData {
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXXXX_XXXX";
        Enemy(Enemy) = 2, "Enemies", "cXXXX_XXXX";
        Player(Player) = 4, "Players", "c0000_XXXX";
        Collision(Collision) = 5, "Collisions", "hXXXXXX";
        DummyAsset(DummyAsset) = 9, "DummyAssets", "AEGxxx_xxx_xxxx";
        DummyEnemy(DummyEnemy) = 10, "DummyEnemies", "cXXXX_XXXX";
        ConnectCollision(ConnectCollision) = 11, "ConnectCollisions", "hXXXXXX_XXXX";
        Asset(Asset) = 13, "Assets", "AEGxxx_xxx_xxxx";
        PrefabAsset(PrefabAsset) = 14, "PrefabAssets", "AEPXXX_XXX_XX_XXXX";
    }
}

layout! {
    Part {
        offset(name), fields(instance_id), kind(u32), shown_id(i32, type_index), refs(i32, Models, model_name),
        offset(file), fields(position, rotation, scale, unk44, map_studio_layer, unk4c, unk50, unk54),
        offset(display: display_data or missing), offset(display_group: display_group_data or missing),
        offset(entity: entity_data or missing), offset(type: type_data or missing),
        offset(gparam: gparam_data or missing), offset(scene_gparam: scene_gparam_data or missing),
        offset(grass: grass_data or missing), offset(unk88: unk88_data or missing),
        offset(unk90: unk90_data or missing), offset(tile: tile_data or missing),
        offset(unk_a0: unk_a0_data or missing), offset(unk_a8: unk_a8_data or missing), fields(unk_b0, unk_b8),
        at(name) {
            name(utf16),
        },
        at(file) {
            text(utf16, sib_path), align(8),
        },
        at(display: display_data or missing) {
            section(display_data),
        },
        at(display_group: display_group_data or missing) {
            section(display_group_data),
        },
        at(entity: entity_data or missing) {
            section(entity_data),
        },
        at(type: type_data or missing) {
            section(type_data),
        },
        at(gparam: gparam_data or missing) {
            section(gparam_data),
        },
        at(scene_gparam: scene_gparam_data or missing) {
            section(scene_gparam_data),
        },
        at(grass: grass_data or missing) {
            section(grass_data),
        },
        at(unk88: unk88_data or missing) {
            section(unk88_data),
        },
        at(unk90: unk90_data or missing) {
            section(unk90_data),
        },
        at(tile: tile_data or missing) {
            section(tile_data),
        },
        at(unk_a0: unk_a0_data or missing) {
            section(unk_a0_data),
        },
        at(unk_a8: unk_a8_data or missing) {
            section(unk_a8_data),
        },
    }
}

structs! {
    pub struct MapPiece as "SoulsFormats.MSB_DB_NT+Part+MapPiece" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        gparam_data "GparamData": Option<GparamStruct> = None,
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        unk88_data "Unk88Data": Option<Unk88Struct> = None,
        unk90_data "Unk90Data": Unk90Struct = Unk90Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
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
        gparam_data if gparam_data {
            some(gparam_data),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        grass_data {
            nested(grass_data),
        }
        unk88_data if unk88_data {
            some(unk88_data),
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
    pub struct EntityStruct as "SoulsFormats.MSB_DB_NT+Part+EntityStruct" {
        entity_id "EntityID": u32 = 0,
        unk04 "Unk04": u8 = 0,
        unk05 "Unk05": u8 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": u8 = 0,
        unk0d "Unk0D": u8 = 0,
        unk0e "Unk0E": u8 = 0,
        unk0f "Unk0F": u8 = 1,
        unk10 "Unk10": u8 = 0,
        unk11 "Unk11": u8 = 1,
        unk14 "Unk14": u8 = 0,
        unk15 "Unk15": u8 = 0,
        unk16 "Unk16": u8 = 0,
        unk17 "Unk17": u8 = 0,
        unk1a "Unk1A": u8 = 0,
        unk1b "Unk1B": u8 = 0,
        entity_group_ids "EntityGroupIDs": [u32; 8] = [0; 8],
        unk3c "Unk3C": i16 = -1,
        unk3e "Unk3E": i16 = 0,
        random_appear_param_id "RandomAppearParamID": i32 = 0,
        unk44 "Unk44": i32 = -1,
        unk4c "Unk4C": i32 = 0,
        unk06 "Unk06" (hidden): i16 = 0,
        unk12 "Unk12" (hidden): i16 = 0,
        unk18 "Unk18" (hidden): i16 = 0,
        unk48 "Unk48" (hidden): i32 = 0,
    }
}

layout! {
    EntityStruct {
        fields(entity_id, unk04, unk05, unk06, unk08, unk0c, unk0d, unk0e, unk0f, unk10, unk11, unk12, unk14, unk15,
            unk16, unk17, unk18, unk1a, unk1b, entity_group_ids, unk3c, unk3e, random_appear_param_id, unk44, unk48,
            unk4c),
    }
}

structs! {
    /// The part's display and draw groups, with an alternate set of each the loader can swap or merge in. Same
    /// six-array layout as MSBE.Part.DisplayDataStruct. Not checked against the exe: the layout rests on the data
    /// (Claude/Tools/DisplayGroupSurvey), where collisions' fourth array always contains their display groups.
    pub struct DisplayStruct as "SoulsFormats.MSB_DB_NT+Part+DisplayStruct" {
        display_groups "DisplayGroups": [u32; 8] = [0; 8],
        alt_display_groups "AltDisplayGroups": [u32; 8] = [0; 8],
        alt_display_groups_mask "AltDisplayGroupsMask": [u32; 8] = [0; 8],
        draw_groups "DrawGroups": [u32; 8] = [0; 8],
        alt_draw_groups "AltDrawGroups": [u32; 8] = [0; 8],
        alt_draw_groups_mask "AltDrawGroupsMask": [u32; 8] = [0; 8],
        no_alt_group_merge "NoAltGroupMerge": u8 = 0,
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
        pattern(192, 0x00),
    }
}

structs! {
    pub struct GparamStruct as "SoulsFormats.MSB_DB_NT+Part+GparamStruct" {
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
    pub struct SceneGparamStruct as "SoulsFormats.MSB_DB_NT+Part+SceneGparamStruct" {
        transition_time "TransitionTime": f32 = -1.0,
        unk18 "Unk18": i8 = -1,
        unk1d "Unk1D": i8 = -1,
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
        unk30 "Unk30" (hidden): i32 = 0,
        unk34 "Unk34" (hidden): i32 = 0,
        unk38 "Unk38" (hidden): i32 = 0,
        unk3c "Unk3C" (hidden): i32 = 0,
        unk40 "Unk40" (hidden): i32 = 0,
        unk44 "Unk44" (hidden): i32 = 0,
        unk48 "Unk48" (hidden): i32 = 0,
        unk4c "Unk4C" (hidden): i32 = 0,
        unk50 "Unk50" (hidden): i32 = 0,
        unk54 "Unk54" (hidden): i32 = 0,
        unk58 "Unk58" (hidden): i32 = 0,
        unk5c "Unk5C" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
    }
}

layout! {
    SceneGparamStruct {
        fields(unk00, unk04, unk08, unk0c, transition_time, unk14, unk18, unk19, unk1a, unk1c, unk1d, unk1e, unk20,
            unk22, unk24, unk28, unk2c, unk30, unk34, unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58,
            unk5c),
    }
}

structs! {
    pub struct GrassStruct as "SoulsFormats.MSB_DB_NT+Part+GrassStruct" {
        grass_param_ids "GrassParamIds": [i32; 6] = [0; 6],
        unk18 "Unk18": i32 = -1,
        unk1c "Unk1C": i32 = 0,
    }
}

layout! {
    GrassStruct {
        fields(grass_param_ids, unk18, unk1c),
    }
}

structs! {
    pub struct Unk88Struct as "SoulsFormats.MSB_DB_NT+Part+Unk88Struct" {
        unk00 "Unk00" (hidden): i32 = 0,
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
        unk40 "Unk40" (hidden): i32 = 0,
        unk44 "Unk44" (hidden): i32 = 0,
        unk48 "Unk48" (hidden): i32 = 0,
        unk4c "Unk4C" (hidden): i32 = 0,
    }
}

layout! {
    Unk88Struct {
        fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
            unk38, unk3c, unk40, unk44, unk48, unk4c),
    }
}

structs! {
    pub struct Unk90Struct as "SoulsFormats.MSB_DB_NT+Part+Unk90Struct" {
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
    pub struct TileStruct as "SoulsFormats.MSB_DB_NT+Part+TileStruct" {
        map_id "MapID": [i8; 4] = [0; 4],
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = -1,
        unk14 "Unk14": i32 = -1,
        unk18 "Unk18": i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    TileStruct {
        fields(map_id, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c),
    }
}

structs! {
    pub struct UnkA0Struct as "SoulsFormats.MSB_DB_NT+Part+UnkA0Struct" {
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
    pub struct UnkA8Struct as "SoulsFormats.MSB_DB_NT+Part+UnkA8Struct" {
        unk00 "Unk00": i16 = -1,
        unk02 "Unk02": i16 = -1,
        unk04 "Unk04": i16 = -1,
        unk06 "Unk06" (hidden): i16 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
        unk14 "Unk14" (hidden): i32 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
    }
}

layout! {
    UnkA8Struct {
        fields(unk00, unk02, unk04, unk06, unk08, unk0c, unk10, unk14, unk18, unk1c),
    }
}

structs! {
    pub struct Enemy as "SoulsFormats.MSB_DB_NT+Part+Enemy" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        npc_think_param_id "NpcThinkParamId": i32 = 0,
        npc_param_id "NpcParamId": i32 = 0,
        talk_id "TalkID": i32 = 0,
        unk15 "Unk15": u8 = 0,
        platoon_id "PlatoonId": i16 = 0,
        chara_init_param_id "CharaInitParamId": i32 = -1,
        scenario_placement_param_id "ScenarioPlacementParamID": i16 = -1,
        condemned_sp_effect_set_param_ids "CondemnedSpEffectSetParamIds": [i32; 4] = [0; 4],
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        unk3c "Unk3C": i8 = -1,
        unk3e "Unk3E": i16 = -1,
        sp_effect_set_param_ids "SpEffectSetParamIds": [i32; 4] = [0; 4],
        hit_part_name "HitPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part+Collision")]:
            Option<String> = None,
        patrol_route_name "PatrolRouteName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Event+PatrolRoute")]: Option<String> = None,
        unk00 "Unk00" (hidden): i32 = -1,
        unk04 "Unk04" (hidden): i32 = -1,
        unk14 "Unk14" (hidden): u8 = 0,
        hit_part_index "HitPartIndex" (hidden): i32 = -1,
        patrol_route_index "PatrolRouteIndex" (hidden): i16 = 0,
        unk24 "Unk24" (hidden): i32 = -1,
        unk3d "Unk3D" (hidden): u8 = 0,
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
        unk80 "Unk80" (hidden): i32 = 0,
        unk84 "Unk84" (hidden): i32 = 0,
        unk88 "Unk88" (hidden): i32 = 0,
        unk8c "Unk8C" (hidden): i32 = 0,
        unk90 "Unk90" (hidden): i32 = 0,
        unk94 "Unk94" (hidden): i32 = 0,
        unk98 "Unk98" (hidden): i32 = 0,
        unk9c "Unk9C" (hidden): i32 = 0,
        unk100 "Unk100" (hidden): i32 = 0,
        unk104 "Unk104" (hidden): i32 = 0,
        unk108 "Unk108" (hidden): i32 = 0,
        unk10c "Unk10C" (hidden): i32 = 0,
        unk110 "Unk110" (hidden): i32 = 0,
        unk114 "Unk114" (hidden): i32 = 0,
        unk118 "Unk118" (hidden): i32 = 0,
        unk11c "Unk11C" (hidden): i32 = 0,
        unk120 "Unk120" (hidden): i32 = 0,
        unk124 "Unk124" (hidden): i32 = 0,
        unk128 "Unk128" (hidden): i32 = 0,
        unk12c "Unk12C" (hidden): i32 = 0,
        unk130 "Unk130" (hidden): i32 = 0,
        unk134 "Unk134" (hidden): i32 = 0,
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
                chara_init_param_id, hit_part_index, patrol_route_index, scenario_placement_param_id, unk24,
                condemned_sp_effect_set_param_ids, backup_event_anim_id, unk3c, unk3d, unk3e,
                sp_effect_set_param_ids, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c, unk70, unk74, unk78,
                unk7c, unk80, unk84, unk88, unk8c, unk90, unk94, unk98, unk9c, unk100, unk104, unk108, unk10c,
                unk110, unk114, unk118, unk11c, unk120, unk124, unk128, unk12c, unk130, unk134),
        }
        gparam_data {
            nested(gparam_data),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        grass_data {
            nested(grass_data),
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
    pub struct Player as "SoulsFormats.MSB_DB_NT+Part+Player" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        unk00 "Unk00": i32 = 0,
    }
}

layout! {
    Player in Section {
        entity_data {
            nested(entity_data),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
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
    pub struct Collision as "SoulsFormats.MSB_DB_NT+Part+Collision" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        display_group_data "DisplayGroupData": DisplayGroupStruct = DisplayGroupStruct::default(),
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": Option<UnkA0Struct> = None,
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        hit_filter_id "HitFilterID": u8 = 8,
        unk02 "Unk02": i8 = -1,
        unk04 "Unk04": f32 = 0.0,
        location_text_id "LocationTextID": i32 = -1,
        unk1c "Unk1C": i32 = -1,
        play_region_id "PlayRegionID": i32 = -1,
        unk24 "Unk24": i16 = -1,
        unk26 "Unk26": u8 = 0,
        unk27 "Unk27": u8 = 0,
        unk34 "Unk34": u8 = 0,
        unk35 "Unk35": i8 = -1,
        unk3c "Unk3C": i16 = -1,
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
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        grass_data {
            nested(grass_data),
        }
        unk88_data {
            nested(unk88_data),
        }
        tile_data {
            nested(tile_data),
        }
        unk_a0_data if unk_a0_data {
            some(unk_a0_data),
        }
        unk_a8_data {
            nested(unk_a8_data),
        }
    }
}

structs! {
    pub struct DisplayGroupStruct as "SoulsFormats.MSB_DB_NT+Part+DisplayGroupStruct" {
        unk00 "Unk00": i32 = -1,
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
        fields(unk00, disp_groups, unk24, unk26, unk28, unk2c, unk30, unk34, unk38, unk3c, unk40, unk44),
    }
}

structs! {
    pub struct DummyAsset as "SoulsFormats.MSB_DB_NT+Part+DummyAsset" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": Option<DisplayStruct> = None,
        gparam_data "GparamData": Option<GparamStruct> = None,
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        unk88_data "Unk88Data": Option<Unk88Struct> = None,
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
    }
}

layout! {
    DummyAsset in Section {
        display_data if display_data {
            some(display_data),
        }
        entity_data {
            nested(entity_data),
        }
        gparam_data if gparam_data {
            some(gparam_data),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        grass_data {
            nested(grass_data),
        }
        unk88_data if unk88_data {
            some(unk88_data),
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
    pub struct DummyEnemy as "SoulsFormats.MSB_DB_NT+Part+DummyEnemy" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": Option<DisplayStruct> = None,
        gparam_data "GparamData": Option<GparamStruct> = None,
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        npc_think_param_id "NpcThinkParamId": i32 = 0,
        npc_param_id "NpcParamId": i32 = 0,
        talk_id "TalkID": i32 = 0,
        unk15 "Unk15": u8 = 0,
        platoon_id "PlatoonId": i16 = 0,
        chara_init_param_id "CharaInitParamId": i32 = -1,
        scenario_placement_param_id "ScenarioPlacementParamID": i16 = -1,
        condemned_sp_effect_set_param_ids "CondemnedSpEffectSetParamIds": [i32; 4] = [0; 4],
        backup_event_anim_id "BackupEventAnimID": i32 = -1,
        unk3c "Unk3C": i8 = -1,
        unk3e "Unk3E": i16 = -1,
        sp_effect_set_param_ids "SpEffectSetParamIds": [i32; 4] = [0; 4],
        hit_part_name "HitPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part+Collision")]:
            Option<String> = None,
        patrol_route_name "PatrolRouteName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Event+PatrolRoute")]: Option<String> = None,
        unk00 "Unk00" (hidden): i32 = -1,
        unk04 "Unk04" (hidden): i32 = -1,
        unk14 "Unk14" (hidden): u8 = 0,
        hit_part_index "HitPartIndex" (hidden): i32 = -1,
        patrol_route_index "PatrolRouteIndex" (hidden): i16 = 0,
        unk24 "Unk24" (hidden): i32 = -1,
        unk3d "Unk3D" (hidden): u8 = 0,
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
        unk80 "Unk80" (hidden): i32 = 0,
        unk84 "Unk84" (hidden): i32 = 0,
        unk88 "Unk88" (hidden): i32 = 0,
        unk8c "Unk8C" (hidden): i32 = 0,
        unk90 "Unk90" (hidden): i32 = 0,
        unk94 "Unk94" (hidden): i32 = 0,
        unk98 "Unk98" (hidden): i32 = 0,
        unk9c "Unk9C" (hidden): i32 = 0,
        unk100 "Unk100" (hidden): i32 = 0,
        unk104 "Unk104" (hidden): i32 = 0,
        unk108 "Unk108" (hidden): i32 = 0,
        unk10c "Unk10C" (hidden): i32 = 0,
        unk110 "Unk110" (hidden): i32 = 0,
        unk114 "Unk114" (hidden): i32 = 0,
        unk118 "Unk118" (hidden): i32 = 0,
        unk11c "Unk11C" (hidden): i32 = 0,
        unk120 "Unk120" (hidden): i32 = 0,
        unk124 "Unk124" (hidden): i32 = 0,
        unk128 "Unk128" (hidden): i32 = 0,
        unk12c "Unk12C" (hidden): i32 = 0,
        unk130 "Unk130" (hidden): i32 = 0,
        unk134 "Unk134" (hidden): i32 = 0,
    }
}

layout! {
    DummyEnemy in Section {
        display_data if display_data {
            some(display_data),
        }
        entity_data {
            nested(entity_data),
        }
        gparam_data if gparam_data {
            some(gparam_data),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        grass_data {
            nested(grass_data),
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
    pub struct ConnectCollision as "SoulsFormats.MSB_DB_NT+Part+ConnectCollision" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        display_group_data "DisplayGroupData": DisplayGroupStruct = DisplayGroupStruct::default(),
        unk88_data "Unk88Data": Unk88Struct = Unk88Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        map_id "MapID": [i8; 4] = [0; 4],
        unk0a "Unk0A": i8 = -1,
        unk0b "Unk0B": i8 = 0,
        parent_hit_name "ParentHitName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        unk08 "Unk08" (hidden): i16 = 0,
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
    pub struct Asset as "SoulsFormats.MSB_DB_NT+Part+Asset" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        display_group_data "DisplayGroupData": DisplayGroupStruct = DisplayGroupStruct::default(),
        gparam_data "GparamData": GparamStruct = GparamStruct::default(),
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        unk88_data "Unk88Data": Option<Unk88Struct> = None,
        unk90_data "Unk90Data": Unk90Struct = Unk90Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        inner_struct68 "InnerStruct68": Option<AssetInnnerStruct68> = Some(AssetInnnerStruct68::default()),
        inner_struct70 "InnerStruct70": Option<AssetInnnerStruct70> = Some(AssetInnnerStruct70::default()),
        inner_struct78 "InnerStruct78": Option<AssetInnnerStruct78> = Some(AssetInnnerStruct78::default()),
        inner_struct80 "InnerStruct80": Option<AssetInnnerStruct80> = Some(AssetInnnerStruct80::default()),
        unk00 "Unk00": u8 = 0,
        unk01 "Unk01": u8 = 0,
        unk04 "Unk04": i32 = -1,
        unk10 "Unk10": u8 = 0,
        unk11 "Unk11": u8 = 0,
        unk12 "Unk12": i8 = -1,
        unk14 "Unk14": i32 = 0,
        asset_sfx_param_relative_id "AssetSfxParamRelativeID": i16 = -1,
        item_lot_param_map_id "ItemLotParamMapID": i32 = -1,
        part_index1 "PartIndex1": i32 = -1,
        unk3c "Unk3C": i32 = -1,
        part_index2 "PartIndex2": i32 = -1,
        part_index3 "PartIndex3": i32 = -1,
        part_index4 "PartIndex4": i32 = -1,
        part_index5 "PartIndex5": i32 = -1,
        part_index6 "PartIndex6": i32 = -1,
        unk58 "Unk58": i32 = -1,
        part_name1 "PartName1" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]: Option<String> = None,
        part_name2 "PartName2" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]: Option<String> = None,
        part_name3 "PartName3" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]: Option<String> = None,
        part_name4 "PartName4" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]: Option<String> = None,
        part_name5 "PartName5" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]: Option<String> = None,
        part_name6 "PartName6" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]: Option<String> = None,
        unk02 "Unk02" (hidden): i16 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk13 "Unk13" (hidden): u8 = 0,
        unk18 "Unk18" (hidden): i32 = 0,
        unk1e "Unk1E" (hidden): i16 = -1,
        unk20 "Unk20" (hidden): i32 = -1,
        unk24 "Unk24" (hidden): i32 = -1,
        unk28 "Unk28" (hidden): i32 = 0,
        unk2c "Unk2C" (hidden): i32 = 0,
        unk30 "Unk30" (hidden): i32 = -1,
        unk50 "Unk50" (hidden): i32 = -1,
        unk5c "Unk5C" (hidden): i32 = -1,
        unk60 "Unk60" (hidden): i32 = -1,
        unk64 "Unk64" (hidden): i32 = -1,
        unk68 "Unk68" (hidden): i32 = 0,
        unk6c "Unk6C" (hidden): i32 = 0,
        unk70 "Unk70" (hidden): i32 = 0,
        unk74 "Unk74" (hidden): i32 = 0,
        unk78 "Unk78" (hidden): i32 = 0,
        unk7c "Unk7C" (hidden): i32 = 0,
        /// Data that isn't known, as it is in the file.
        rest "Rest" (hidden): Vec<u8> = Vec::new(),
    }
}

layout! {
    Asset in Section {
        display_data {
            unread(inner_struct68 = None), unread(inner_struct70 = None), unread(inner_struct78 = None),
            unread(inner_struct80 = None), nested(display_data),
        }
        display_group_data {
            nested(display_group_data),
        }
        entity_data {
            nested(entity_data),
        }
        type_data {
            fields(unk00, unk01, unk02, unk04, unk08, unk0c, unk10, unk11, unk12, unk13, unk14, unk18,
                asset_sfx_param_relative_id, unk1e, unk20, unk24, unk28, unk2c, unk30, item_lot_param_map_id,
                part_index1, unk3c, part_index2, part_index3, part_index4, part_index5, unk50, part_index6, unk58,
                unk5c, unk60, unk64, unk68, unk6c, unk70, unk74, unk78, unk7c),
            offset(offset68: any), offset(offset70: any), offset(offset78: any), offset(offset80: any),
            hook(asset_type_data),
        }
        gparam_data {
            nested(gparam_data),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        grass_data {
            nested(grass_data),
        }
        unk88_data if unk88_data {
            some(unk88_data),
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
    pub struct AssetInnnerStruct68 as "SoulsFormats.MSB_DB_NT+Part+Asset+AssetInnnerStruct68" {
        unk00 "Unk00": i16 = 0,
        unk02 "Unk02": i16 = -1,
        unk04 "Unk04": i16 = 0,
        unk06 "Unk06": i16 = -1,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = -1,
        unk14 "Unk14": i32 = -1,
        unk18 "Unk18": i32 = -1,
        unk1c "Unk1C": i32 = -1,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = -1,
        unk28 "Unk28": i32 = -1,
        unk2c "Unk2C": i32 = -1,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
    }
}

layout! {
    AssetInnnerStruct68 {
        fields(unk00, unk02, unk04, unk06, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c,
            unk30, unk34, unk38, unk3c),
    }
}

structs! {
    pub struct AssetInnnerStruct70 as "SoulsFormats.MSB_DB_NT+Part+Asset+AssetInnnerStruct70" {
        unk04 "Unk04": i32 = -1,
        unk14 "Unk14": f32 = 0.0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i8 = -1,
        unk1d "Unk1D": i8 = -1,
        unk1e "Unk1E": i16 = -1,
        unk00 "Unk00" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = -1,
        unk0c "Unk0C" (hidden): i32 = 0,
        unk10 "Unk10" (hidden): i32 = 0,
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
    AssetInnnerStruct70 {
        fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk1d, unk1e, unk20, unk24, unk28, unk2c,
            unk30, unk34, unk38, unk3c),
    }
}

structs! {
    pub struct AssetInnnerStruct78 as "SoulsFormats.MSB_DB_NT+Part+Asset+AssetInnnerStruct78" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": f32 = 0.0,
        unk0a "Unk0A": u8 = 0,
        unk0b "Unk0B": i8 = -1,
        unk0c "Unk0C": i16 = -1,
        unk08 "Unk08" (hidden): i16 = -1,
        unk0e "Unk0E" (hidden): i16 = 0,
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
    AssetInnnerStruct78 {
        fields(unk00, unk04, unk08, unk0a, unk0b, unk0c, unk0e, unk10, unk14, unk18, unk1c, unk20, unk24, unk25,
            unk26, unk28, unk2c, unk30, unk34, unk38, unk3c),
    }
}

structs! {
    pub struct AssetInnnerStruct80 as "SoulsFormats.MSB_DB_NT+Part+Asset+AssetInnnerStruct80" {
        unk00 "Unk00": u8 = 0,
        unk02 "Unk02": i8 = -1,
        unk01 "Unk01" (hidden): i8 = -1,
        unk03 "Unk03" (hidden): u8 = 0,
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
    AssetInnnerStruct80 {
        fields(unk00, unk01, unk02, unk03, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28,
            unk2c, unk30, unk34, unk38, unk3c),
    }
}

structs! {
    pub struct PrefabAsset as "SoulsFormats.MSB_DB_NT+Part+PrefabAsset" {
        entity_data "EntityData": EntityStruct = EntityStruct::default(),
        display_data "DisplayData": DisplayStruct = DisplayStruct::default(),
        display_group_data "DisplayGroupData": DisplayGroupStruct = DisplayGroupStruct::default(),
        scene_gparam_data "SceneGparamData": SceneGparamStruct = SceneGparamStruct::default(),
        grass_data "GrassData": GrassStruct = GrassStruct::default(),
        unk90_data "Unk90Data": Unk90Struct = Unk90Struct::default(),
        tile_data "TileData": TileStruct = TileStruct::default(),
        unk_a0_data "UnkA0Data": UnkA0Struct = UnkA0Struct::default(),
        unk_a8_data "UnkA8Data": UnkA8Struct = UnkA8Struct::default(),
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
    }
}

layout! {
    PrefabAsset in Section {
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
            fields(unk00, unk04, unk08, unk0c),
        }
        scene_gparam_data {
            nested(scene_gparam_data),
        }
        grass_data {
            nested(grass_data),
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
