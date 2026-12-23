//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs, NoData, Shape};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Regions "POINT_PARAM_ST" version 66, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {} {}", v.kind().name, v.shape.name(), v.name);

    pub struct Region as "SoulsFormats.MSB_DB_NT+Region" {
        name "Name": String = String::from("Region: EntryPoint"),
        shape "Shape": Shape = Shape::Point {},
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        region_id "RegionID": i32 = 0,
        unk40_region "Unk40_Region": i32 = 0,
        map_studio_layer "MapStudioLayer": u32 = 4294967295,
        unk_a_region "UnkA_Region": Vec<i16> = Vec::new(),
        unk_b_region "UnkB_Region": Vec<i16> = Vec::new(),
        unk80 "Unk80": i32 = 0,
        unk84 "Unk84": i32 = 0,
        common_entity_id "Common_EntityID": u32 = 0,
        unk08_common "Unk08_Common": i8 = -1,
        unk09_common "Unk09_Common": u8 = 0,
        unk0a_common "Unk0A_Common": i16 = 0,
        unk0c_common "Unk0C_Common": i32 = 0,
        common_variation_id "Common_VariationID": i32 = -1,
        unk14_common "Unk14_Common": i32 = 0,
        unk18_common "Unk18_Common": i32 = 0,
        unk1c_common "Unk1C_Common": i32 = 0,
        stuct98_map_id "Stuct98_MapID": [i8; 4] = [0; 4],
        unk04_struct98 "Unk04_Struct98": i32 = 0,
        unk08_struct98 "Unk08_Struct98": i32 = 0,
        unk0c_struct98 "Unk0C_Struct98": i32 = -1,
        unk10_struct98 "Unk10_Struct98": i32 = -1,
        unk14_struct98 "Unk14_Struct98": i32 = 0,
        unk18_struct98 "Unk18_Struct98": i32 = 0,
        unk1c_struct98 "Unk1C_Struct98": i32 = 0,
        common_part_name "Common_PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Part")]:
            Option<String> = None,
    }

    pub enum RegionData {
        EntryPoint(EntryPoint) = 1, "EntryPoints", "Region: EntryPoint";
        EnvMapPoint(EnvMapPoint) = 2, "EnvMapPoints", "Region: EnvMapPoint";
        RespawnPoint(RespawnPoint) = 3, "RespawnPoints", "Region: RespawnPoint";
        Sound(Sound) = 4, "Sounds", "Region: Sound";
        SFX(SFX) = 5, "SFX", "Region: SFX";
        WindSFX(WindSFX) = 6, "WindSFX", "Region: WindSFX";
        ReturnPoint(ReturnPoint) = 8, "ReturnPoints", "Region: ReturnPoint";
        Message(Message) = 9, "Messages", "Region: Message";
        Unknown11(Unknown11) = 11, "Unknown11s", "Region: Unknown11";
        Unknown13(Unknown13) = 13, "Unknown13s", "Region: Unknown13";
        Unknown14(Unknown14) = 14, "Unknown14s", "Region: Unknown14";
        Unknown15(Unknown15) = 15, "Unknown15s", "Region: Unknown15";
        Unknown16(Unknown16) = 16, "Unknown16s", "Region: Unknown16";
        EnvMapEffectBox(EnvMapEffectBox) = 17, "EnvMapEffectBoxs", "Region: EnvMapEffectBox";
        WindPlacement(WindPlacement) = 18, "WindPlacements", "Region: WindPlacement";
        Unknown20(Unknown20) = 20, "Unknown20s", "Region: Unknown20";
        MapConnection(MapConnection) = 21, "MapConnections", "Region: MapConnection";
        SourceWaypoint(SourceWaypoint) = 22, "SourceWaypoints", "Region: SourceWaypoint";
        StaticWaypoint(StaticWaypoint) = 23, "StaticWaypoints", "Region: StaticWaypoint";
        MapGridLayerConnection(MapGridLayerConnection) = 24, "MapGridLayerConnections",
            "Region: MapGridLayerConnection";
        BuddySummonPoint(BuddySummonPoint) = 26, "BuddySummonPoints", "Region: BuddySummonPoint";
        RollingObjectOverride(RollingObjectOverride) = 27, "RollingObjectOverrides", "Region: RollingObjectOverride";
        MufflingBox(MufflingBox) = 28, "MufflingBoxs", "Region: MufflingBox";
        MufflingPortal(MufflingPortal) = 29, "MufflingPortals", "Region: MufflingPortal";
        SoundOverride(SoundOverride) = 30, "SoundOverrides", "Region: SoundOverride";
        MufflingPlane(MufflingPlane) = 31, "MufflingPlanes", "Region: MufflingPlane";
        PatrolPoint(PatrolPoint) = 32, "PatrolPoints", "Region: PatrolPoint";
        MapPoint(MapPoint) = 33, "MapPoints", "Region: MapPoint";
        MapInfoOverride(MapInfoOverride) = 35, "MapInfoOverrides", "Region: MapInfoOverride";
        AutoDrawGroupSample(AutoDrawGroupSample) = 36, "AutoDrawGroupSamples", "Region: AutoDrawGroupSample";
        MassPlacement(MassPlacement) = 37, "MassPlacements", "Region: MassPlacement";
        MapPointDiscoveryOverride(MapPointDiscoveryOverride) = 38, "MapPointDiscoveryOverrides",
            "Region: MapPointDiscoveryOverride";
        MapPointParticipationOverride(MapPointParticipationOverride) = 39, "MapPointParticipationOverrides",
            "Region: MapPointParticipationOverride";
        HitSetting(HitSetting) = 40, "HitSettings", "Region: HitSetting";
        FastTravelOverride(FastTravelOverride) = 41, "FastTravelOverrides", "Region: FastTravelOverride";
        WeatherAssetGeneration(WeatherAssetGeneration) = 42, "WeatherAssetGenerations",
            "Region: WeatherAssetGeneration";
        PlayArea(PlayArea) = 43, "PlayAreas", "Region: PlayArea";
        MidRangeEnvMapOutput(MidRangeEnvMapOutput) = 44, "MidRangeEnvMapOutputs", "Region: MidRangeEnvMapOutput";
        MapVisibilityOverride(MapVisibilityOverride) = 45, "MapVisibilityOverrides", "Region: MapVisibilityOverride";
        BigJump(BigJump) = 46, "BigJumps", "Region: BigJump";
        SoundDummy(SoundDummy) = 48, "SoundDummys", "Region: SoundDummy";
        FallPreventionOverride(FallPreventionOverride) = 49, "FallPreventionOverrides",
            "Region: FallPreventionOverride";
        NavmeshCutting(NavmeshCutting) = 50, "NavmeshCuttings", "Region: NavmeshCutting";
        MapNameOverride(MapNameOverride) = 51, "MapNameOverrides", "Region: MapNameOverride";
        BigJumpExit(BigJumpExit) = 52, "BigJumpExits", "Region: BigJumpExit";
        MountOverride(MountOverride) = 53, "MountOverrides", "Region: MountOverride";
        SmallBaseAttach(SmallBaseAttach) = 54, "SmallBaseAttachs", "Region: SmallBaseAttach";
        BirdRoute(BirdRoute) = 55, "BirdRoutes", "Region: BirdRoute";
        ClearInfo(ClearInfo) = 56, "ClearInfos", "Region: ClearInfo";
        RespawnOverride(RespawnOverride) = 57, "RespawnOverrides", "Region: RespawnOverride";
        UserEdgeRemovalInner(UserEdgeRemovalInner) = 58, "UserEdgeRemovalInners", "Region: UserEdgeRemovalInner";
        UserEdgeRemovalOuter(UserEdgeRemovalOuter) = 59, "UserEdgeRemovalOuters", "Region: UserEdgeRemovalOuter";
        Unknown60(Unknown60) = 60, "Unknown60s", "Region: Unknown60";
        Unknown61(Unknown61) = 61, "Unknown61s", "Region: Unknown61";
        Unknown62(Unknown62) = 62, "Unknown62s", "Region: Unknown62";
        Unknown64(Unknown64) = 64, "Unknown64s", "Region: Unknown64";
        Unknown65(Unknown65) = 65, "Unknown65s", "Region: Unknown65";
        Unknown66(Unknown66) = 66, "Unknown66s", "Region: Unknown66";
        Unknown67(Unknown67) = 67, "Unknown67s", "Region: Unknown67";
        Unknown68(Unknown68) = 68, "Unknown68s", "Region: Unknown68";
        Unknown69(Unknown69) = 69, "Unknown69s", "Region: Unknown69";
        Unknown71(Unknown71) = 71, "Unknown71s", "Region: Unknown71";
        Other(NoData) = 4294967295, "Others", "Region: Other";
        EnemySpawnPoint(EnemySpawnPoint) = 25, "EnemySpawnPoints", "Region: EnemySpawnPoint";
        SoundState(SoundState) = 34, "SoundStates", "Region: SoundState";
        OpenCharacterActivateLimit(OpenCharacterActivateLimit) = 47, "OpenCharacterActivateLimits",
            "Region: OpenCharacterActivateLimit";
    }
}

layout! {
    Region {
        offset(name), kind(u32), id(i32), shape_kind(u32, shape), fields(position, rotation, region_id),
        offset(base_data1), offset(base_data2), fields(unk40_region, map_studio_layer, unk80, unk84),
        offset(shape_data: shape), offset(entity_data), offset(type_data: type_data), hook(region),
        at(name) {
            name(utf16), align(4),
        },
        at(base_data1) {
            list(i16, unk_a_region), align(4),
        },
        at(base_data2) {
            list(i16, unk_b_region), align(8),
        },
        at(shape_data: shape) {
            shape_data(shape),
        },
        at(entity_data) {
            refs(i32, Parts, common_part_name),
            fields(common_entity_id, unk08_common, unk09_common, unk0a_common, unk0c_common, common_variation_id,
                unk14_common, unk18_common, unk1c_common),
            unless_kind(EntryPoint, EnvMapPoint, RespawnPoint, Sound, SFX, WindSFX, ReturnPoint, Message, Unknown11,
                Unknown13, Unknown14, Unknown15, Unknown16, EnvMapEffectBox, WindPlacement, Unknown20, MapConnection,
                SourceWaypoint, StaticWaypoint, MapGridLayerConnection, BuddySummonPoint, Other, EnemySpawnPoint) {
                align(8),
            },
        },
        at(type_data: type_data) {
            section(type_data),
        },
        when_kind(EntryPoint, EnvMapPoint, RespawnPoint, Sound, SFX, WindSFX, ReturnPoint, Message, Unknown11,
            Unknown13, Unknown14, Unknown15, Unknown16, EnvMapEffectBox, WindPlacement, Unknown20, MapConnection,
            SourceWaypoint, StaticWaypoint, MapGridLayerConnection, BuddySummonPoint, Other, EnemySpawnPoint) {
            align(8),
        },
    }
}

structs! {
    pub struct EntryPoint as "SoulsFormats.MSB_DB_NT+Region+EntryPoint" {
        priority "Priority": i32 = 0,
    }
}

layout! {
    EntryPoint in Section {
        type_data {
            fields(priority),
        }
    }
}

structs! {
    pub struct EnvMapPoint as "SoulsFormats.MSB_DB_NT+Region+EnvMapPoint" {
        unk00 "Unk00": f32 = 1.0,
        unk04 "Unk04": i32 = 4,
        unk08 "Unk08": i32 = -1,
        unk0c "Unk0C": u8 = 0,
        unk0d "Unk0D": u8 = 0,
        unk0e "Unk0E": u8 = 0,
        unk0f "Unk0F": u8 = 0,
        unk10 "Unk10": f32 = 1.0,
        unk14 "Unk14": f32 = 1.0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": u8 = 0,
        unk2d "Unk2D": u8 = 0,
        unk2e "Unk2E": i16 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
    }
}

layout! {
    EnvMapPoint in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk0d, unk0e, unk0f, unk10, unk14, unk18, unk1c, unk20, unk24, unk28,
                unk2c, unk2d, unk2e, unk30, unk34, unk38, unk3c),
        }
    }
}

structs! {
    pub struct RespawnPoint as "SoulsFormats.MSB_DB_NT+Region+RespawnPoint" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    RespawnPoint in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct Sound as "SoulsFormats.MSB_DB_NT+Region+Sound" {
        sound_type "SoundType": i32 = 0,
        sound_id "SoundID": i32 = 0,
        unk48 "Unk48": u8 = 0,
        unk49 "Unk49": u8 = 0,
        unk4a "Unk4A": i16 = 0,
        unk50 "Unk50": i32 = 0,
        child_region_names "ChildRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Region")]:
            [Option<String>; 16] = [const { None }; 16],
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(sound_type, sound_id), refs(i32, Regions, child_region_names), fields(unk48, unk49, unk4a, unk50),
        }
    }
}

structs! {
    pub struct SFX as "SoulsFormats.MSB_DB_NT+Region+SFX" {
        effect_id "EffectID": i32 = 0,
        start_disabled "StartDisabled": u8 = 0,
        unk05 "Unk05": u8 = 0,
        unk06 "Unk06": i16 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id, start_disabled, unk05, unk06, unk10, unk14, unk18, unk1c),
        }
    }
}

structs! {
    pub struct WindSFX as "SoulsFormats.MSB_DB_NT+Region+WindSFX" {
        effect_id "EffectID": i32 = 808006,
        unk08 "Unk08": f32 = -1.0,
        wind_area_name "WindAreaName" [MSBReference(ReferenceType = "SoulsFormats.MSB_DB_NT+Region")]:
            Option<String> = None,
    }
}

layout! {
    WindSFX in Section {
        type_data {
            fields(effect_id), refs(i32, Regions, wind_area_name), fields(unk08),
        }
    }
}

structs! {
    pub struct ReturnPoint as "SoulsFormats.MSB_DB_NT+Region+ReturnPoint" {
        unk00 "Unk00": i32 = -1,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }
}

layout! {
    ReturnPoint in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c),
        }
    }
}

structs! {
    pub struct Message as "SoulsFormats.MSB_DB_NT+Region+Message" {
        message_id "MessageID": i16 = -1,
        unk_t02 "UnkT02": i16 = 0,
        hidden "Hidden": bool = false,
        item_lot_param_id "ItemLotParamID": i32 = 0,
        message_sfx_id "MessageSfxID": i32 = 0,
        enable_event_flag_id "EnableEventFlagID": u32 = 0,
        character_model_name "CharacterModelName": i32 = 0,
        npc_param_id "NPCParamID": i32 = 0,
        animation_id "AnimationID": i32 = 0,
        chara_init_param_id "CharaInitParamID" [MSBParamReference(ParamName = "CharaInitParam")]: i32 = 0,
    }
}

layout! {
    Message in Section {
        type_data {
            fields(message_id, unk_t02), flag(i32, hidden),
            fields(item_lot_param_id, message_sfx_id, enable_event_flag_id, character_model_name, npc_param_id,
                animation_id, chara_init_param_id),
        }
    }
}

structs! {
    pub struct Unknown11 as "SoulsFormats.MSB_DB_NT+Region+Unknown11" {
    }
}

layout! {
    Unknown11 in Section {
    }
}

structs! {
    pub struct Unknown13 as "SoulsFormats.MSB_DB_NT+Region+Unknown13" {
    }
}

layout! {
    Unknown13 in Section {
    }
}

structs! {
    pub struct Unknown14 as "SoulsFormats.MSB_DB_NT+Region+Unknown14" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }
}

layout! {
    Unknown14 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c),
        }
    }
}

structs! {
    pub struct Unknown15 as "SoulsFormats.MSB_DB_NT+Region+Unknown15" {
    }
}

layout! {
    Unknown15 in Section {
    }
}

structs! {
    pub struct Unknown16 as "SoulsFormats.MSB_DB_NT+Region+Unknown16" {
    }
}

layout! {
    Unknown16 in Section {
    }
}

structs! {
    pub struct EnvMapEffectBox as "SoulsFormats.MSB_DB_NT+Region+EnvMapEffectBox" {
        display_distance "DisplayDistance": f32 = 0.0,
        fade_distance "FadeDistance": f32 = 0.0,
        apply_parallax_correction "ApplyParallaxCorrection": u8 = 0,
        priority "Priority": u8 = 10,
        unk0a "Unk0A": i16 = -1,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        ambient_diffuse_intensity "AmbientDiffuseIntensity": f32 = 1.0,
        ambient_specular_intensity "AmbientSpecularIntensity": f32 = 1.0,
        unk2c "Unk2C": i16 = 0,
        unk2e "Unk2E": u8 = 1,
        unk2f "Unk2F": u8 = 1,
        unk30 "Unk30": i16 = -1,
        unk32 "Unk32": u8 = 0,
        unk33 "Unk33": u8 = 1,
        unk34 "Unk34": i16 = 0,
        unk36 "Unk36": i16 = 1,
        unk38 "Unk38": i32 = 0,
    }
}

layout! {
    EnvMapEffectBox in Section {
        type_data {
            fields(display_distance, fade_distance, apply_parallax_correction, priority, unk0a, unk0c, unk10, unk14,
                unk18, unk1c, unk20, ambient_diffuse_intensity, ambient_specular_intensity, unk2c, unk2e, unk2f,
                unk30, unk32, unk33, unk34, unk36, unk38),
        }
    }
}

structs! {
    pub struct WindPlacement as "SoulsFormats.MSB_DB_NT+Region+WindPlacement" {
    }
}

layout! {
    WindPlacement in Section {
    }
}

structs! {
    pub struct Unknown20 as "SoulsFormats.MSB_DB_NT+Region+Unknown20" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
    }
}

layout! {
    Unknown20 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c),
        }
    }
}

structs! {
    pub struct MapConnection as "SoulsFormats.MSB_DB_NT+Region+MapConnection" {
        connection_map_id "ConnectionMapID": [i8; 4] = [0; 4],
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }
}

layout! {
    MapConnection in Section {
        type_data {
            fields(connection_map_id, unk04, unk08, unk0c),
        }
    }
}

structs! {
    pub struct SourceWaypoint as "SoulsFormats.MSB_DB_NT+Region+SourceWaypoint" {
    }
}

layout! {
    SourceWaypoint in Section {
    }
}

structs! {
    pub struct StaticWaypoint as "SoulsFormats.MSB_DB_NT+Region+StaticWaypoint" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    StaticWaypoint in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct MapGridLayerConnection as "SoulsFormats.MSB_DB_NT+Region+MapGridLayerConnection" {
    }
}

layout! {
    MapGridLayerConnection in Section {
    }
}

structs! {
    pub struct BuddySummonPoint as "SoulsFormats.MSB_DB_NT+Region+BuddySummonPoint" {
    }
}

layout! {
    BuddySummonPoint in Section {
    }
}

structs! {
    pub struct RollingObjectOverride as "SoulsFormats.MSB_DB_NT+Region+RollingObjectOverride" {
    }
}

layout! {
    RollingObjectOverride in Section {
    }
}

structs! {
    pub struct MufflingBox as "SoulsFormats.MSB_DB_NT+Region+MufflingBox" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": f32 = 100.0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": f32 = 100.0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": f32 = -1.0,
        unk40 "Unk40": f32 = -1.0,
        unk44 "Unk44": f32 = -1.0,
        offset18 "Offset18" (hidden): i64 = 32,
    }
}

layout! {
    MufflingBox in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, offset18, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44),
        }
    }
}

structs! {
    pub struct MufflingPortal as "SoulsFormats.MSB_DB_NT+Region+MufflingPortal" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = -1,
        offset18 "Offset18" (hidden): i64 = 32,
    }
}

layout! {
    MufflingPortal in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, offset18, unk20, unk24, unk28, unk2c, unk30, unk34),
        }
    }
}

structs! {
    pub struct SoundOverride as "SoulsFormats.MSB_DB_NT+Region+SoundOverride" {
        unk00 "Unk00": i8 = -1,
        unk01 "Unk01": u8 = 0,
        unk02 "Unk02": u8 = 0,
        unk03 "Unk03": i8 = -1,
        unk04 "Unk04": i32 = -1,
        unk08 "Unk08": i16 = -1,
        unk0a "Unk0A": i16 = -1,
        unk0c "Unk0C": i8 = -1,
        unk0d "Unk0D": u8 = 0,
        unk0e "Unk0E": i16 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
    }
}

layout! {
    SoundOverride in Section {
        type_data {
            fields(unk00, unk01, unk02, unk03, unk04, unk08, unk0a, unk0c, unk0d, unk0e, unk10, unk14, unk18, unk1c),
        }
    }
}

structs! {
    pub struct MufflingPlane as "SoulsFormats.MSB_DB_NT+Region+MufflingPlane" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
    }
}

layout! {
    MufflingPlane in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24),
        }
    }
}

structs! {
    pub struct PatrolPoint as "SoulsFormats.MSB_DB_NT+Region+PatrolPoint" {
        unk00 "Unk00": i32 = -1,
    }
}

layout! {
    PatrolPoint in Section {
        type_data {
            fields(unk00),
        }
    }
}

structs! {
    pub struct MapPoint as "SoulsFormats.MSB_DB_NT+Region+MapPoint" {
    }
}

layout! {
    MapPoint in Section {
    }
}

structs! {
    pub struct MapInfoOverride as "SoulsFormats.MSB_DB_NT+Region+MapInfoOverride" {
        unk00 "Unk00": i32 = 4000,
        unk04 "Unk04": i32 = -1,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
    }
}

layout! {
    MapInfoOverride in Section {
    }
}

structs! {
    pub struct AutoDrawGroupSample as "SoulsFormats.MSB_DB_NT+Region+AutoDrawGroupSample" {
    }
}

layout! {
    AutoDrawGroupSample in Section {
    }
}

structs! {
    pub struct MassPlacement as "SoulsFormats.MSB_DB_NT+Region+MassPlacement" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = -1,
        unk08 "Unk08": i32 = -1,
        unk0c "Unk0C": i32 = -1,
        unk10 "Unk10": i32 = -1,
        unk14 "Unk14": i32 = -1,
        unk18 "Unk18": i32 = -1,
        unk1c "Unk1C": i32 = -1,
        unk20 "Unk20": i32 = -1,
        unk24 "Unk24": i32 = -1,
        unk28 "Unk28": i32 = -1,
        unk2c "Unk2C": i32 = -1,
        unk30 "Unk30": i32 = -1,
        unk34 "Unk34": i32 = -1,
        unk38 "Unk38": i32 = -1,
        unk3c "Unk3C": i32 = -1,
        unk40 "Unk40": i32 = -1,
        unk44 "Unk44": i32 = -1,
        unk48 "Unk48": i32 = -1,
        unk4c "Unk4C": i32 = -1,
        unk50 "Unk50": i32 = -1,
        unk54 "Unk54": i32 = -1,
        unk58 "Unk58": i32 = -1,
        unk5c "Unk5C": i32 = 0,
        unk60 "Unk60": i32 = 0,
        unk64 "Unk64": i32 = 0,
        unk68 "Unk68": i32 = 0,
        unk6c "Unk6C": i32 = 0,
    }
}

layout! {
    MassPlacement in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54, unk58, unk5c, unk60, unk64, unk68, unk6c),
        }
    }
}

structs! {
    pub struct MapPointDiscoveryOverride as "SoulsFormats.MSB_DB_NT+Region+MapPointDiscoveryOverride" {
    }
}

layout! {
    MapPointDiscoveryOverride in Section {
    }
}

structs! {
    pub struct MapPointParticipationOverride as "SoulsFormats.MSB_DB_NT+Region+MapPointParticipationOverride" {
    }
}

layout! {
    MapPointParticipationOverride in Section {
    }
}

structs! {
    pub struct HitSetting as "SoulsFormats.MSB_DB_NT+Region+HitSetting" {
        unk00 "Unk00": i32 = 0,
    }
}

layout! {
    HitSetting in Section {
        type_data {
            fields(unk00),
        }
    }
}

structs! {
    pub struct FastTravelOverride as "SoulsFormats.MSB_DB_NT+Region+FastTravelOverride" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }
}

layout! {
    FastTravelOverride in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c),
        }
    }
}

structs! {
    pub struct WeatherAssetGeneration as "SoulsFormats.MSB_DB_NT+Region+WeatherAssetGeneration" {
        unk00 "Unk00": i32 = 0,
    }
}

layout! {
    WeatherAssetGeneration in Section {
        type_data {
            fields(unk00),
        }
    }
}

structs! {
    pub struct PlayArea as "SoulsFormats.MSB_DB_NT+Region+PlayArea" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    PlayArea in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct MidRangeEnvMapOutput as "SoulsFormats.MSB_DB_NT+Region+MidRangeEnvMapOutput" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    MidRangeEnvMapOutput in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct MapVisibilityOverride as "SoulsFormats.MSB_DB_NT+Region+MapVisibilityOverride" {
    }
}

layout! {
    MapVisibilityOverride in Section {
    }
}

structs! {
    pub struct BigJump as "SoulsFormats.MSB_DB_NT+Region+BigJump" {
    }
}

layout! {
    BigJump in Section {
    }
}

structs! {
    pub struct SoundDummy as "SoulsFormats.MSB_DB_NT+Region+SoundDummy" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    SoundDummy in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct FallPreventionOverride as "SoulsFormats.MSB_DB_NT+Region+FallPreventionOverride" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    FallPreventionOverride in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct NavmeshCutting as "SoulsFormats.MSB_DB_NT+Region+NavmeshCutting" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    NavmeshCutting in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct MapNameOverride as "SoulsFormats.MSB_DB_NT+Region+MapNameOverride" {
    }
}

layout! {
    MapNameOverride in Section {
    }
}

structs! {
    pub struct BigJumpExit as "SoulsFormats.MSB_DB_NT+Region+BigJumpExit" {
    }
}

layout! {
    BigJumpExit in Section {
    }
}

structs! {
    pub struct MountOverride as "SoulsFormats.MSB_DB_NT+Region+MountOverride" {
    }
}

layout! {
    MountOverride in Section {
    }
}

structs! {
    pub struct SmallBaseAttach as "SoulsFormats.MSB_DB_NT+Region+SmallBaseAttach" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    SmallBaseAttach in Section {
    }
}

structs! {
    pub struct BirdRoute as "SoulsFormats.MSB_DB_NT+Region+BirdRoute" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    BirdRoute in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct ClearInfo as "SoulsFormats.MSB_DB_NT+Region+ClearInfo" {
    }
}

layout! {
    ClearInfo in Section {
    }
}

structs! {
    pub struct RespawnOverride as "SoulsFormats.MSB_DB_NT+Region+RespawnOverride" {
        target_entity_id "TargetEntityID": i32 = 0,
    }
}

layout! {
    RespawnOverride in Section {
        type_data {
            fields(target_entity_id),
        }
    }
}

structs! {
    pub struct UserEdgeRemovalInner as "SoulsFormats.MSB_DB_NT+Region+UserEdgeRemovalInner" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    UserEdgeRemovalInner in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct UserEdgeRemovalOuter as "SoulsFormats.MSB_DB_NT+Region+UserEdgeRemovalOuter" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    UserEdgeRemovalOuter in Section {
    }
}

structs! {
    pub struct Unknown60 as "SoulsFormats.MSB_DB_NT+Region+Unknown60" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
    }
}

layout! {
    Unknown60 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14),
        }
    }
}

structs! {
    pub struct Unknown61 as "SoulsFormats.MSB_DB_NT+Region+Unknown61" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    Unknown61 in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct Unknown62 as "SoulsFormats.MSB_DB_NT+Region+Unknown62" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    Unknown62 in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct Unknown64 as "SoulsFormats.MSB_DB_NT+Region+Unknown64" {
    }
}

layout! {
    Unknown64 in Section {
    }
}

structs! {
    pub struct Unknown65 as "SoulsFormats.MSB_DB_NT+Region+Unknown65" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    Unknown65 in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct Unknown66 as "SoulsFormats.MSB_DB_NT+Region+Unknown66" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
    }
}

layout! {
    Unknown66 in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct Unknown67 as "SoulsFormats.MSB_DB_NT+Region+Unknown67" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
        unk10 "Unk10": i32 = 0,
        unk14 "Unk14": i32 = 0,
        unk18 "Unk18": i32 = 0,
        unk1c "Unk1C": i32 = 0,
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": i32 = 0,
        unk30 "Unk30": i32 = 0,
        unk34 "Unk34": i32 = 0,
        unk38 "Unk38": i32 = 0,
        unk3c "Unk3C": i32 = 0,
        unk40 "Unk40": i32 = 0,
        unk44 "Unk44": i32 = 0,
        unk48 "Unk48": i32 = 0,
        unk4c "Unk4C": i32 = 0,
        unk50 "Unk50": i32 = 0,
        unk54 "Unk54": i32 = 0,
    }
}

layout! {
    Unknown67 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk10, unk14, unk18, unk1c, unk20, unk24, unk28, unk2c, unk30, unk34,
                unk38, unk3c, unk40, unk44, unk48, unk4c, unk50, unk54),
        }
    }
}

structs! {
    pub struct Unknown68 as "SoulsFormats.MSB_DB_NT+Region+Unknown68" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04": i32 = 0,
        unk08 "Unk08": i32 = 0,
        unk0c "Unk0C": i32 = 0,
    }
}

layout! {
    Unknown68 in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c),
        }
    }
}

structs! {
    pub struct Unknown69 as "SoulsFormats.MSB_DB_NT+Region+Unknown69" {
    }
}

layout! {
    Unknown69 in Section {
    }
}

structs! {
    pub struct Unknown71 as "SoulsFormats.MSB_DB_NT+Region+Unknown71" {
    }
}

layout! {
    Unknown71 in Section {
    }
}

structs! {
    pub struct EnemySpawnPoint as "SoulsFormats.MSB_DB_NT+Region+EnemySpawnPoint" {
    }
}

layout! {
    EnemySpawnPoint in Section {
    }
}

structs! {
    pub struct SoundState as "SoulsFormats.MSB_DB_NT+Region+SoundState" {
    }
}

layout! {
    SoundState in Section {
    }
}

structs! {
    pub struct OpenCharacterActivateLimit as "SoulsFormats.MSB_DB_NT+Region+OpenCharacterActivateLimit" {
    }
}

layout! {
    OpenCharacterActivateLimit in Section {
    }
}
