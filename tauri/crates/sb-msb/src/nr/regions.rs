//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs, NoData, Shape};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Regions "POINT_PARAM_ST" version 78, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {} {}", v.kind().name, v.shape.name(), v.name);

    pub struct Region as "SoulsFormats.MSB_NR+Region" {
        /// The name of this entry.
        name "Name": String = String::from("Region: EntryPoint"),
        shape "Shape": Shape = Shape::Point {},
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        region_id "RegionID": i32 = 0,
        map_studio_layer "MapStudioLayer": u32 = 4294967295,
        unk_a_region "UnkA_Region": Vec<i16> = Vec::new(),
        unk_b_region "UnkB_Region": Vec<i16> = Vec::new(),
        common_entity_id "Common_EntityID": u32 = 0,
        common_variation_id "Common_VariationID": i32 = -1,
        source_region_index "SourceRegionIndex": i32 = -1,
        common_part_name "Common_PartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            Option<String> = None,
        unk40_region "Unk40_Region" (hidden): i32 = 0,
        unk08_common "Unk08_Common" (hidden): i8 = -1,
        unk09_common "Unk09_Common" (hidden): u8 = 0,
        unk0a_common "Unk0A_Common" (hidden): i16 = 0,
        unk0c_common "Unk0C_Common" (hidden): i32 = 0,
        unk14_common "Unk14_Common" (hidden): i32 = 0,
        unk18_common "Unk18_Common" (hidden): i32 = 0,
        unk1c_common "Unk1C_Common" (hidden): i32 = 0,
        stuct98_map_id "Stuct98_MapID" (hidden): [i8; 4] = [0; 4],
        unk04_struct98 "Unk04_Struct98" (hidden): i32 = 0,
        unk0c_struct98 "Unk0C_Struct98" (hidden): i32 = -1,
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
        /// An environment map effect box (vanilla: Env_BoxNNN): applies the env map of the Env_PointNNN point with
        /// its env map number, and links to irradiance volume GIIV NNN. Same layout as ER's EnvironmentMapEffectBox;
        /// NR's env-map setup (140C72520) reads types 2 and 17 together like ER's.
        EnvMapEffectBox(EnvMapEffectBox) = 17, "EnvMapEffectBoxs", "Region: EnvMapEffectBox";
        WindPlacement(WindPlacement) = 18, "WindPlacements", "Region: WindPlacement";
        MapConnection(MapConnection) = 21, "MapConnections", "Region: MapConnection";
        SourceWaypoint(SourceWaypoint) = 22, "SourceWaypoints", "Region: SourceWaypoint";
        BuddySummonPoint(BuddySummonPoint) = 26, "BuddySummonPoints", "Region: BuddySummonPoint";
        /// The exe's CSRollingObjOverrideRegionMan region: inside it, rolling objects spawn from RollingObjLotParamID
        /// instead of the map tile's own lot. No retail NR map uses it; nightreign.exe reads +0 as an int (-1 when
        /// there is no type data, 1406DCB10) like ER, so the ER layout is used. Files without type data for this type
        /// (written by older versions) are still read.
        RollingObjectOverride(RollingObjectOverride) = 27, "RollingObjectOverrides", "Region: RollingObjectOverride";
        /// The exe's CSMsbPointOcclusionBox (formerly MufflingBox): a room of the sound occlusion graph. Its
        /// OcclusionPortals are the openings, and routes (MufflingPortalLink / MufflingBoxLink) join the portals.
        OcclusionBox(OcclusionBox) = 28, "OcclusionBoxes", "Region: OcclusionBox";
        /// The exe's CSMsbPointOcclusionPortal (formerly MufflingPortal): an opening of an OcclusionBox. Routes
        /// reference portals by their RegionID.
        OcclusionPortal(OcclusionPortal) = 29, "OcclusionPortals", "Region: OcclusionPortal";
        /// The exe's CSMsbPointSoundRegion (formerly SoundOverride): overrides map sound settings while the listener
        /// is inside it. Same layout as ER's SoundRegion; in ER a field only counts when it is not -1 and the shape
        /// is a Box.
        SoundRegion(SoundRegion) = 30, "SoundRegions", "Region: SoundRegion";
        MufflingPlane(MufflingPlane) = 31, "MufflingPlanes", "Region: MufflingPlane";
        /// A point along an NPC patrol path.
        PatrolPoint(PatrolPoint) = 32, "PatrolPoints", "Region: PatrolPoint";
        /// The exe's CSMsbPointWorldMapPoint (formerly MapPoint): a point shown on the world map, with a discovery
        /// area and a re-entry area. nightreign.exe loads types 38, 39 and 33 together (140BAC6E0), like ER.
        WorldMapPoint(WorldMapPoint) = 33, "WorldMapPoints", "Region: WorldMapPoint";
        /// The exe's CSWeatherLotRegionMan region (formerly MapInfoOverride). While the player is inside, the
        /// region's WeatherLotParamID overrides the map's (nightreign.exe 140654C40). NR reads only +0 and +4; ER's
        /// MimicryEstablishmentTexParam overrides at +8..+A are not read by NR.
        WeatherLotRegion(WeatherLotRegion) = 35, "WeatherLotRegions", "Region: WeatherLotRegion";
        AutoDrawGroupSample(AutoDrawGroupSample) = 36, "AutoDrawGroupSamples", "Region: AutoDrawGroupSample";
        /// A group placement point (the game's CSMsbPointGroupPlacementPoint; formerly MassPlacement): a group of
        /// enemies, placed from a RandomAppearParam row and tied to platoons. The first 0x54 bytes follow ER's
        /// GroupPlacementPoint; NR has one more int before the tail (UnkT54), so ER's EstusFlaskRecoveryID (+54h) is
        /// probably UnkT58 here. Not traced in nightreign.exe.
        GroupPlacementPoint(GroupPlacementPoint) = 37, "GroupPlacementPoints", "Region: GroupPlacementPoint";
        WorldMapDiscoveryPoint(WorldMapDiscoveryPoint) = 38, "WorldMapDiscoveryPoints",
            "Region: WorldMapDiscoveryPoint";
        WorldMapReentryPoint(WorldMapReentryPoint) = 39, "WorldMapReentryPoints", "Region: WorldMapReentryPoint";
        HitSetting(HitSetting) = 40, "HitSettings", "Region: HitSetting";
        /// The exe's CSFastTravelOverrideRegionIns: while the player is inside it, its flag replaces the
        /// EnableFastTravelEventFlagID of the collision and of MapDefaultInfoParam. No retail NR map uses it;
        /// nightreign.exe reads +0 as an int (140B94070) like ER, so the ER layout is used. Files without type data
        /// for this type (written by older versions) are still read.
        FastTravelOverride(FastTravelOverride) = 41, "FastTravelOverrides", "Region: FastTravelOverride";
        WeatherAssetGeneration(WeatherAssetGeneration) = 42, "WeatherAssetGenerations",
            "Region: WeatherAssetGeneration";
        PlayRegion(PlayRegion) = 43, "PlayRegions", "Region: PlayRegion";
        MidRangeEnvMapOutput(MidRangeEnvMapOutput) = 44, "MidRangeEnvMapOutputs", "Region: MidRangeEnvMapOutput";
        /// The exe's ride jump region in CSRideJumpRegionManImpl (formerly BigJump): a spiritspring that launches the
        /// player upwards, marked by an SFX.
        RideJump(RideJump) = 46, "RideJumps", "Region: RideJump";
        /// A sound dummy point. The sound system registers its world position and feeds the listener's distance to it
        /// into the Wwise RTPC DistanceFromDummyPoint_0N, where N is DummyPointIndex (nightreign.exe 140BFB7F0 reads
        /// +0 as a byte clamped to 5, like ER).
        SoundDummy(SoundDummy) = 48, "SoundDummys", "Region: SoundDummy";
        FallPreventionOverride(FallPreventionOverride) = 49, "FallPreventionOverrides",
            "Region: FallPreventionOverride";
        NavmeshCutting(NavmeshCutting) = 50, "NavmeshCuttings", "Region: NavmeshCutting";
        /// The exe's CSMapPlaceNameOverrideRegionMan region (formerly MapNameOverride): while the player is inside
        /// it, its LocationTextID replaces the one from the collision the player stands on. No retail NR map uses it;
        /// nightreign.exe reads +0 as an int (140B99AE0) like ER, so the ER layout is used. Files without type data
        /// for this type (written by older versions) are still read.
        MapPlaceNameOverride(MapPlaceNameOverride) = 51, "MapPlaceNameOverrides", "Region: MapPlaceNameOverride";
        BigJumpExit(BigJumpExit) = 52, "BigJumpExits", "Region: BigJumpExit";
        MountOverride(MountOverride) = 53, "MountOverrides", "Region: MountOverride";
        SmallBaseAttach(SmallBaseAttach) = 54, "SmallBaseAttachs", "Region: SmallBaseAttach";
        BirdRoute(BirdRoute) = 55, "BirdRoutes", "Region: BirdRoute";
        ClearInfo(ClearInfo) = 56, "ClearInfos", "Region: ClearInfo";
        RespawnOverride(RespawnOverride) = 57, "RespawnOverrides", "Region: RespawnOverride";
        UserEdgeRemovalInner(UserEdgeRemovalInner) = 58, "UserEdgeRemovalInners", "Region: UserEdgeRemovalInner";
        UserEdgeRemovalOuter(UserEdgeRemovalOuter) = 59, "UserEdgeRemovalOuters", "Region: UserEdgeRemovalOuter";
        /// The exe's CSDlcRideJumpRegionIns (formerly BigJumpSealable): a sealable spiritspring. It only launches the
        /// player while its event flag is ON, and shows one SFX while active and another while sealed. Loaded by the
        /// same ride jump loader as RideJump (nightreign.exe 140BA7080). Fields +0..+C match ER's DlcRideJump.
        DlcRideJump(DlcRideJump) = 60, "DlcRideJumps", "Region: DlcRideJump";
        Other(NoData) = 4294967295, "Others", "Region: Other";
        StaticWaypoint(StaticWaypoint) = 23, "StaticWaypoints", "Region: StaticWaypoint";
        MapGridLayerConnection(MapGridLayerConnection) = 24, "MapGridLayerConnections",
            "Region: MapGridLayerConnection";
        EnemySpawnPoint(EnemySpawnPoint) = 25, "EnemySpawnPoints", "Region: EnemySpawnPoint";
        SoundState(SoundState) = 34, "SoundStates", "Region: SoundState";
        MapVisibilityOverride(MapVisibilityOverride) = 45, "MapVisibilityOverrides", "Region: MapVisibilityOverride";
        OpenCharacterActivateLimit(OpenCharacterActivateLimit) = 47, "OpenCharacterActivateLimits",
            "Region: OpenCharacterActivateLimit";
    }
}

layout! {
    Region {
        offset(name), kind(u32), id(i32), shape_kind(u32, shape), fields(position, rotation, region_id),
        offset(base_data1), offset(base_data2), fields(unk40_region, map_studio_layer), offset(shape_data: shape),
        offset(entity_data), offset(type_data: any), offset(struct98), hook(region),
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
            unless_kind(EntryPoint, EnvMapPoint, RespawnPoint, Sound, SFX, WindSFX, ReturnPoint, Message,
                EnvMapEffectBox, WindPlacement, MapConnection, SourceWaypoint, BuddySummonPoint,
                RollingObjectOverride, Other, StaticWaypoint, MapGridLayerConnection, EnemySpawnPoint) {
                align(8),
            },
        },
        at(type_data: type_data?) {
            section(type_data),
        },
        when_kind(EntryPoint, EnvMapPoint, RespawnPoint, Sound, SFX, WindSFX, ReturnPoint, Message, EnvMapEffectBox,
            WindPlacement, MapConnection, SourceWaypoint, BuddySummonPoint, RollingObjectOverride, Other,
            StaticWaypoint, MapGridLayerConnection, EnemySpawnPoint) {
            align(8),
        },
        at(struct98) {
            map_id(stuct98_map_id), fields(unk04_struct98), hook(region_2),
            fields(unk0c_struct98, source_region_index), hook(region_3),
        },
    }
}

structs! {
    pub struct EntryPoint as "SoulsFormats.MSB_NR+Region+EntryPoint" {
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
    pub struct EnvMapPoint as "SoulsFormats.MSB_NR+Region+EnvMapPoint" {
        unk00 "Unk00": f32 = 1.0,
        unk04 "Unk04": i32 = 4,
        unk08 "Unk08": i32 = -1,
        unk0d "Unk0D": u8 = 0,
        unk0e "Unk0E": u8 = 0,
        unk0f "Unk0F": u8 = 0,
        unk10 "Unk10": f32 = 1.0,
        unk14 "Unk14": f32 = 1.0,
        /// Map the point belongs to (ER: bytes 0-2 are compared with a map ID's AA/BB/CC; byte 0 = 0: none; byte 3 is
        /// not read and is 2 almost everywhere). Retail NR: [0,0,0,2], or open-field tiles such as [60,8,8,2].
        /// Formerly Unk18 (an int).
        unk_map_id "UnkMapID": [u8; 4] = [0, 0, 0, 2],
        unk20 "Unk20": i32 = 0,
        unk24 "Unk24": i32 = 0,
        unk28 "Unk28": i32 = 0,
        unk2c "Unk2C": u8 = 0,
        unk2d "Unk2D": u8 = 0,
        unk0c "Unk0C" (hidden): u8 = 0,
        unk1c "Unk1C" (hidden): i32 = 0,
        unk2e "Unk2E" (hidden): i16 = 0,
    }
}

layout! {
    EnvMapPoint in Section {
        type_data {
            fields(unk00, unk04, unk08, unk0c, unk0d, unk0e, unk0f, unk10, unk14, unk_map_id, unk1c, unk20, unk24,
                unk28, unk2c, unk2d, unk2e),
        }
    }
}

structs! {
    pub struct RespawnPoint as "SoulsFormats.MSB_NR+Region+RespawnPoint" {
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
    pub struct Sound as "SoulsFormats.MSB_NR+Region+Sound" {
        sound_type "SoundType": i32 = 0,
        sound_id "SoundID": i32 = 0,
        unk48 "Unk48": u8 = 0,
        unk49 "Unk49": u8 = 0,
        unk4a "Unk4A": i16 = 0,
        child_region_names "ChildRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]:
            [Option<String>; 16] = [const { None }; 16],
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(sound_type, sound_id), refs(i32, Regions, child_region_names), fields(unk48, unk49, unk4a),
        }
    }
}

structs! {
    pub struct SFX as "SoulsFormats.MSB_NR+Region+SFX" {
        effect_id "EffectID": i32 = 0,
        start_disabled "StartDisabled": u8 = 0,
        unk05 "Unk05": u8 = 0,
        unk06 "Unk06" (hidden): i16 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id, start_disabled, unk05, unk06),
        }
    }
}

structs! {
    pub struct WindSFX as "SoulsFormats.MSB_NR+Region+WindSFX" {
        effect_id "EffectID": i32 = 808006,
        unk08 "Unk08": f32 = -1.0,
        wind_area_name "WindAreaName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]:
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
    pub struct ReturnPoint as "SoulsFormats.MSB_NR+Region+ReturnPoint" {
        unk00 "Unk00" (hidden): i32 = -1,
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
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
    pub struct Message as "SoulsFormats.MSB_NR+Region+Message" {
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
    /// An environment map effect box (vanilla: Env_BoxNNN): applies the env map of the Env_PointNNN point with its
    /// env map number, and links to irradiance volume GIIV NNN. Same layout as ER's EnvironmentMapEffectBox; NR's
    /// env-map setup (140C72520) reads types 2 and 17 together like ER's.
    pub struct EnvMapEffectBox as "SoulsFormats.MSB_NR+Region+EnvMapEffectBox" {
        /// Distance from camera required before enabling envmap. 0 = always enabled.
        display_distance "DisplayDistance": f32 = 0.0,
        /// Distance it takes for an envmap to fully transition into view.
        fade_distance "FadeDistance": f32 = 0.0,
        /// Applies parallax correction to the env map (non-zero = on).
        apply_parallax_correction "ApplyParallaxCorrection": u8 = 0,
        /// The box priority for MSB versions before 0x38 (ER). Later versions use Priority; 10 in all retail NR
        /// boxes.
        legacy_priority "LegacyPriority": u8 = 10,
        /// The env map number this box uses (Env_Point and GIIV volume). -1: the three digits at the end of the box
        /// name (Env_Box015 = 15).
        env_map_number "EnvMapNumber": i16 = -1,
        /// Extends the influence bounds of the box beyond its shape on the negative X/Y/Z sides (min = -size/2 -
        /// this). 0 in retail.
        bounds_expand_negative "BoundsExpandNegative": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Extends the influence bounds of the box beyond its shape on the positive X/Y/Z sides (max = size/2 +
        /// this). 0 in retail.
        bounds_expand_positive "BoundsExpandPositive": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Strength of ambient specular light (+24): the EnvMapRegion "Specular Color Scale". Was read as the diffuse
        /// intensity; the loader (140C744B0) copies it to the same param slot AC6 labels specular.
        ambient_specular_intensity "AmbientSpecularIntensity": f32 = 1.0,
        /// Strength of ambient diffuse light (+28): the EnvMapRegion "Diffuse Color Scale" (140C744A2).
        ambient_diffuse_intensity "AmbientDiffuseIntensity": f32 = 1.0,
        /// Selects two irradiance volume flags (ER): 0 = both on, 1 = only the second, 2 = only the first. 0 in
        /// retail NR.
        unk_t2c "UnkT2C": u8 = 0,
        /// Unknown; copied with the UnkT2C flags but never read in ER. 0 in retail.
        unk_t2d "UnkT2D": u8 = 0,
        /// Affects lighting with other fields when set (boolean). 1 in all retail NR boxes.
        is_modify_light "IsModifyLight": u8 = 1,
        /// Unknown (boolean); no effect in ER.
        unk_t2f "UnkT2F": u8 = 1,
        /// A second env map / irradiance volume number for this box; when 0 or more, the volume setup runs a second
        /// time with it. -1: none.
        additional_env_map_number "AdditionalEnvMapNumber": i16 = -1,
        /// Unknown (boolean); no effect in ER.
        unk_t32 "UnkT32": u8 = 0,
        /// Unknown (boolean); no effect in ER.
        unk_t33 "UnkT33": u8 = 1,
        /// The box priority (MSB version 0x38 and later). Retail NR: 10, 30, 20, 31, 32, 35 and others.
        priority "Priority": i16 = 10,
        /// Unknown (boolean); no effect in ER.
        unk_t36 "UnkT36": u8 = 1,
        unk_t37 "UnkT37" (hidden): u8 = 0,
        unk_t38 "UnkT38" (hidden): i32 = 0,
    }
}

layout! {
    EnvMapEffectBox in Section {
        type_data {
            fields(display_distance, fade_distance, apply_parallax_correction, legacy_priority, env_map_number,
                bounds_expand_negative, bounds_expand_positive, ambient_specular_intensity,
                ambient_diffuse_intensity, unk_t2c, unk_t2d, is_modify_light, unk_t2f, additional_env_map_number,
                unk_t32, unk_t33, priority, unk_t36, unk_t37, unk_t38),
        }
    }
}

structs! {
    pub struct WindPlacement as "SoulsFormats.MSB_NR+Region+WindPlacement" {
    }
}

layout! {
    WindPlacement in Section {
    }
}

structs! {
    pub struct MapConnection as "SoulsFormats.MSB_NR+Region+MapConnection" {
        connection_map_id "ConnectionMapID": [i8; 4] = [0; 4],
        unk04 "Unk04" (hidden): i32 = 0,
        unk08 "Unk08" (hidden): i32 = 0,
        unk0c "Unk0C" (hidden): i32 = 0,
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
    pub struct SourceWaypoint as "SoulsFormats.MSB_NR+Region+SourceWaypoint" {
    }
}

layout! {
    SourceWaypoint in Section {
    }
}

structs! {
    pub struct BuddySummonPoint as "SoulsFormats.MSB_NR+Region+BuddySummonPoint" {
    }
}

layout! {
    BuddySummonPoint in Section {
    }
}

structs! {
    /// The exe's CSRollingObjOverrideRegionMan region: inside it, rolling objects spawn from RollingObjLotParamID
    /// instead of the map tile's own lot. No retail NR map uses it; nightreign.exe reads +0 as an int (-1 when there
    /// is no type data, 1406DCB10) like ER, so the ER layout is used. Files without type data for this type (written
    /// by older versions) are still read.
    pub struct RollingObjectOverride as "SoulsFormats.MSB_NR+Region+RollingObjectOverride" {
        /// The RollingObjLotParam row used for spawns inside the region. -1 means nothing spawns.
        rolling_obj_lot_param_id "RollingObjLotParamID" [MSBParamReference(ParamName = "RollingObjLotParam")]:
            i32 = -1,
        unk_t04 "UnkT04" (hidden): i32 = 0,
        unk_t08 "UnkT08" (hidden): i32 = 0,
    }
}

layout! {
    RollingObjectOverride in Section {
        type_data {
            fields(rolling_obj_lot_param_id, unk_t04, unk_t08),
        }
    }
}

structs! {
    /// The exe's CSMsbPointOcclusionBox (formerly MufflingBox): a room of the sound occlusion graph. Its
    /// OcclusionPortals are the openings, and routes (MufflingPortalLink / MufflingBoxLink) join the portals.
    pub struct OcclusionBox as "SoulsFormats.MSB_NR+Region+OcclusionBox" {
        /// The room number. Several boxes can share a number and form one room; each OcclusionPortal names the room
        /// it belongs to with the same number.
        box_number "BoxNumber": i32 = 0,
        unk_t04 "UnkT04" (hidden): i32 = 0,
        unk_t08 "UnkT08" (hidden): i32 = 0,
        unk_t0c "UnkT0C" (hidden): i32 = 0,
        unk_t10 "UnkT10" (hidden): i32 = 0,
        unk_t14 "UnkT14" (hidden): i32 = 0,
        offset18 "Offset18" (hidden): i64 = 32,
        unk_t20 "UnkT20" (hidden): i32 = 0,
        unk_t24 "UnkT24" (hidden): f32 = 100.0,
        unk_t28 "UnkT28" (hidden): i32 = 0,
        unk_t2c "UnkT2C" (hidden): i32 = 0,
        unk_t30 "UnkT30" (hidden): i32 = 0,
        unk_t34 "UnkT34" (hidden): f32 = 100.0,
        unk_t38 "UnkT38" (hidden): i32 = 0,
        unk_t3c "UnkT3C" (hidden): f32 = -1.0,
        unk_t40 "UnkT40" (hidden): f32 = -1.0,
        unk_t44 "UnkT44" (hidden): f32 = -1.0,
    }
}

layout! {
    OcclusionBox in Section {
        type_data {
            fields(box_number, unk_t04, unk_t08, unk_t0c, unk_t10, unk_t14, offset18, unk_t20, unk_t24, unk_t28,
                unk_t2c, unk_t30, unk_t34, unk_t38, unk_t3c, unk_t40, unk_t44),
        }
    }
}

structs! {
    /// The exe's CSMsbPointOcclusionPortal (formerly MufflingPortal): an opening of an OcclusionBox. Routes reference
    /// portals by their RegionID.
    pub struct OcclusionPortal as "SoulsFormats.MSB_NR+Region+OcclusionPortal" {
        /// The BoxNumber of the OcclusionBox this portal belongs to (283 of 283 retail NR portals match a box in
        /// their map).
        box_number "BoxNumber": i32 = 0,
        unk_t04 "UnkT04" (hidden): i32 = 0,
        unk_t08 "UnkT08" (hidden): i32 = 0,
        unk_t0c "UnkT0C" (hidden): i32 = 0,
        unk_t10 "UnkT10" (hidden): i32 = 0,
        unk_t14 "UnkT14" (hidden): i32 = 0,
        offset18 "Offset18" (hidden): i64 = 32,
        unk_t20 "UnkT20" (hidden): i32 = 0,
        unk_t24 "UnkT24" (hidden): i32 = 0,
        unk_t28 "UnkT28" (hidden): i32 = 0,
        unk_t2c "UnkT2C" (hidden): i32 = 0,
        unk_t30 "UnkT30" (hidden): i32 = 0,
        unk_t34 "UnkT34" (hidden): i32 = -1,
    }
}

layout! {
    OcclusionPortal in Section {
        type_data {
            fields(box_number, unk_t04, unk_t08, unk_t0c, unk_t10, unk_t14, offset18, unk_t20, unk_t24, unk_t28,
                unk_t2c, unk_t30, unk_t34),
        }
    }
}

structs! {
    /// The exe's CSMsbPointSoundRegion (formerly SoundOverride): overrides map sound settings while the listener is
    /// inside it. Same layout as ER's SoundRegion; in ER a field only counts when it is not -1 and the shape is a
    /// Box.
    pub struct SoundRegion as "SoulsFormats.MSB_NR+Region+SoundRegion" {
        /// Reverb type used inside the region, replacing MapDefaultInfoParam ReverbDefaultType. -1: no override.
        reverb_type "ReverbType": i8 = -1,
        /// Water body type for the region's water sound: 0 none, 1 sea, 2 lake, 3 river. Regions with the same
        /// WaterType and WaterID form one water sound.
        water_type "WaterType": u8 = 0,
        /// ID of the water sound group within its WaterType. Only used when WaterType is above 0.
        water_id "WaterID": u8 = 0,
        /// Outdoor/indoor override, like Collision OutdoorIndoorType: 0 outdoor, 1 half indoor, 2 indoor. -1: no
        /// override.
        outdoor_indoor_type "OutdoorIndoorType": i8 = -1,
        /// Wwise environment place type used inside the region. -1: no override.
        wwise_env_place_type_id "WwiseEnvPlaceTypeID"
            [MSBParamReference(ParamName = "WwiseValueToStrParam_EnvPlaceType")]: i32 = -1,
        /// Replaces MapDefaultInfoParam EnvPlaceInfo inside the region. -1: no override.
        env_place_info "EnvPlaceInfo" [MSBParamReference(ParamName = "WwiseValueToStrParam_EnvPlaceType")]: i16 = -1,
        /// Common place type used inside the region (-1 = none).
        common_place_type "CommonPlaceType": i16 = -1,
        /// Replaces MapDefaultInfoParam isDisableAutoCliffWind inside the region (ER: only read in m61 maps). -1: no
        /// override. -1 in all retail NR regions.
        disable_auto_cliff_wind "DisableAutoCliffWind": i8 = -1,
        unk_t0d "UnkT0D" (hidden): u8 = 0,
        unk_t0e "UnkT0E" (hidden): i16 = 0,
        unk_t10 "UnkT10" (hidden): i32 = 0,
        unk_t14 "UnkT14" (hidden): i32 = 0,
        unk_t18 "UnkT18" (hidden): i32 = 0,
        unk_t1c "UnkT1C" (hidden): i32 = 0,
    }
}

layout! {
    SoundRegion in Section {
        type_data {
            fields(reverb_type, water_type, water_id, outdoor_indoor_type, wwise_env_place_type_id, env_place_info,
                common_place_type, disable_auto_cliff_wind, unk_t0d, unk_t0e, unk_t10, unk_t14, unk_t18, unk_t1c),
        }
    }
}

structs! {
    pub struct MufflingPlane as "SoulsFormats.MSB_NR+Region+MufflingPlane" {
    }
}

layout! {
    MufflingPlane in Section {
    }
}

structs! {
    /// A point along an NPC patrol path.
    pub struct PatrolPoint as "SoulsFormats.MSB_NR+Region+PatrolPoint" {
        /// Action ID that AI scripts read for this point (ER: Lua GetMovePointActionId). -1: none. Retail NR: mostly
        /// 900002-900006.
        action_id "ActionID": i32 = -1,
    }
}

layout! {
    PatrolPoint in Section {
        type_data {
            fields(action_id),
        }
    }
}

structs! {
    /// The exe's CSMsbPointWorldMapPoint (formerly MapPoint): a point shown on the world map, with a discovery area
    /// and a re-entry area. nightreign.exe loads types 38, 39 and 33 together (140BAC6E0), like ER.
    pub struct WorldMapPoint as "SoulsFormats.MSB_NR+Region+WorldMapPoint" {
        /// Determines which WorldMapPointParam to use.
        world_map_point_param_id "WorldMapPointParamID": i32 = -1,
        /// A WorldMapDiscoveryPoint region that replaces this point's discovery area. Empty: the discovery area is
        /// this region's shape, expanded by DiscoveryExpandRangeXZ / DiscoveryExpandRangeY.
        discovery_region_name "DiscoveryRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]:
            Option<String> = None,
        /// Horizontal expansion of the shape for the discovery area. Negative: GameSystemCommonParam default.
        discovery_expand_range_xz "DiscoveryExpandRangeXZ": f32 = -1.0,
        /// Vertical expansion of the shape for the discovery area. Negative: GameSystemCommonParam default.
        discovery_expand_range_y "DiscoveryExpandRangeY": f32 = -1.0,
        /// A WorldMapReentryPoint region that replaces this point's re-entry area. Empty: the re-entry area is this
        /// region's shape, expanded by ReentryExpandRangeXZ / ReentryExpandRangeY.
        reentry_region_name "ReentryRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Region")]:
            Option<String> = None,
        /// Horizontal expansion of the shape for the re-entry area. Negative: GameSystemCommonParam default.
        reentry_expand_range_xz "ReentryExpandRangeXZ": f32 = -1.0,
        /// Vertical expansion of the shape for the re-entry area. Negative: GameSystemCommonParam default.
        reentry_expand_range_y "ReentryExpandRangeY": f32 = -1.0,
        unk_t1c "UnkT1C" (hidden): i32 = 0,
    }
}

layout! {
    WorldMapPoint in Section {
        type_data {
            fields(world_map_point_param_id), refs(i32, Regions, discovery_region_name),
            fields(discovery_expand_range_xz, discovery_expand_range_y), refs(i32, Regions, reentry_region_name),
            fields(reentry_expand_range_xz, reentry_expand_range_y, unk_t1c),
        }
    }
}

structs! {
    /// The exe's CSWeatherLotRegionMan region (formerly MapInfoOverride). While the player is inside, the region's
    /// WeatherLotParamID overrides the map's (nightreign.exe 140654C40). NR reads only +0 and +4; ER's
    /// MimicryEstablishmentTexParam overrides at +8..+A are not read by NR.
    pub struct WeatherLotRegion as "SoulsFormats.MSB_NR+Region+WeatherLotRegion" {
        /// Determines which WeatherLotParam ID to use. -1: no override. Retail NR: 4000 (one region).
        weather_lot_param_id "WeatherLotParamID" [MSBParamReference(ParamName = "WeatherLotParam")]: i32 = -1,
        /// Unknown, -1 = none. Read by 140654BD0 (-1 when there is no type data); -1 in retail.
        unk_t04 "UnkT04": i32 = -1,
        /// Unknown; 0 in retail and not read by NR (ER: three sbyte mimicry overrides and a byte).
        unk_t08 "UnkT08": i32 = 0,
        unk_t0c "UnkT0C" (hidden): i32 = 0,
        unk_t10 "UnkT10" (hidden): i32 = 0,
        unk_t14 "UnkT14" (hidden): i32 = 0,
        unk_t18 "UnkT18" (hidden): i32 = 0,
        unk_t1c "UnkT1C" (hidden): i32 = 0,
    }
}

layout! {
    WeatherLotRegion in Section {
        type_data {
            fields(weather_lot_param_id, unk_t04, unk_t08, unk_t0c, unk_t10, unk_t14, unk_t18, unk_t1c),
        }
    }
}

structs! {
    pub struct AutoDrawGroupSample as "SoulsFormats.MSB_NR+Region+AutoDrawGroupSample" {
    }
}

layout! {
    AutoDrawGroupSample in Section {
    }
}

structs! {
    /// A group placement point (the game's CSMsbPointGroupPlacementPoint; formerly MassPlacement): a group of
    /// enemies, placed from a RandomAppearParam row and tied to platoons. The first 0x54 bytes follow ER's
    /// GroupPlacementPoint; NR has one more int before the tail (UnkT54), so ER's EstusFlaskRecoveryID (+54h) is
    /// probably UnkT58 here. Not traced in nightreign.exe.
    pub struct GroupPlacementPoint as "SoulsFormats.MSB_NR+Region+GroupPlacementPoint" {
        /// RandomAppearParam row the group's enemies are placed from; 0 for none (0 in all retail NR points).
        random_appear_param_id "RandomAppearParamID" [MSBParamReference(ParamName = "RandomAppearParam")]: i32 = 0,
        /// PlatoonInfo events of the group (up to 4).
        platoon_event_names "PlatoonEventNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Event")]:
            [Option<String>; 4] = [const { None }; 4],
        /// Enemies of the group.
        part_names "PartNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            [Option<String>; 8] = [const { None }; 8],
        /// Assets tied to the group (up to 8); in ER they only activate while the group does.
        linked_asset_names "LinkedAssetNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_NR+Part")]:
            [Option<String>; 8] = [const { None }; 8],
        /// Unknown, NR only (not in ER's layout). -1 in all retail NR points.
        unk_t54 "UnkT54": i32 = -1,
        /// Unknown. Retail NR: 0, 1, -1. Probably ER's EstusFlaskRecoveryID (the recovery row applied when the group
        /// is defeated), moved back by one int.
        unk_t58 "UnkT58": i32 = 0,
        unk_t5c "UnkT5C" (hidden): i32 = 0,
    }
}

layout! {
    GroupPlacementPoint in Section {
        type_data {
            fields(random_appear_param_id), refs(i32, Events, platoon_event_names),
            refs(i32, Parts, part_names, linked_asset_names), fields(unk_t54, unk_t58, unk_t5c),
        }
    }
}

structs! {
    pub struct WorldMapDiscoveryPoint as "SoulsFormats.MSB_NR+Region+WorldMapDiscoveryPoint" {
    }
}

layout! {
    WorldMapDiscoveryPoint in Section {
    }
}

structs! {
    pub struct WorldMapReentryPoint as "SoulsFormats.MSB_NR+Region+WorldMapReentryPoint" {
    }
}

layout! {
    WorldMapReentryPoint in Section {
    }
}

structs! {
    pub struct HitSetting as "SoulsFormats.MSB_NR+Region+HitSetting" {
        unk00 "Unk00" (hidden): i32 = 0,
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
    /// The exe's CSFastTravelOverrideRegionIns: while the player is inside it, its flag replaces the
    /// EnableFastTravelEventFlagID of the collision and of MapDefaultInfoParam. No retail NR map uses it;
    /// nightreign.exe reads +0 as an int (140B94070) like ER, so the ER layout is used. Files without type data for
    /// this type (written by older versions) are still read.
    pub struct FastTravelOverride as "SoulsFormats.MSB_NR+Region+FastTravelOverride" {
        /// Fast travel is allowed only while this event flag is ON. 0: no override.
        enable_fast_travel_event_flag_id "EnableFastTravelEventFlagID": u32 = 0,
        unk_t04 "UnkT04" (hidden): i32 = 0,
    }
}

layout! {
    FastTravelOverride in Section {
        type_data {
            fields(enable_fast_travel_event_flag_id, unk_t04),
        }
    }
}

structs! {
    pub struct WeatherAssetGeneration as "SoulsFormats.MSB_NR+Region+WeatherAssetGeneration" {
        unk00 "Unk00" (hidden): i32 = 0,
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
    pub struct PlayRegion as "SoulsFormats.MSB_NR+Region+PlayRegion" {
    }
}

layout! {
    PlayRegion in Section {
    }
}

structs! {
    pub struct MidRangeEnvMapOutput as "SoulsFormats.MSB_NR+Region+MidRangeEnvMapOutput" {
    }
}

layout! {
    MidRangeEnvMapOutput in Section {
    }
}

structs! {
    /// The exe's ride jump region in CSRideJumpRegionManImpl (formerly BigJump): a spiritspring that launches the
    /// player upwards, marked by an SFX.
    pub struct RideJump as "SoulsFormats.MSB_NR+Region+RideJump" {
        /// Height the player will move upwards when activating this spiritspring.
        jump_height "JumpHeight": f32 = 10.0,
        /// SFX shown at the spiritspring. Negative uses the GameSystemCommonParam default. Retail NR: 807100, 807101.
        sfx_id "SfxID": i32 = 807100,
        /// Unknown, NR only. Read as an int for MSB version 0x4B and later (140BA6400; -1 otherwise). Retail: 200,
        /// once 201.
        unk_t08 "UnkT08": i32 = 200,
    }
}

layout! {
    RideJump in Section {
        type_data {
            fields(jump_height, sfx_id, unk_t08),
        }
    }
}

structs! {
    /// A sound dummy point. The sound system registers its world position and feeds the listener's distance to it
    /// into the Wwise RTPC DistanceFromDummyPoint_0N, where N is DummyPointIndex (nightreign.exe 140BFB7F0 reads +0
    /// as a byte clamped to 5, like ER).
    pub struct SoundDummy as "SoulsFormats.MSB_NR+Region+SoundDummy" {
        /// Which RTPC the point drives: 0-4 = DistanceFromDummyPoint_00-04. Retail NR: 0, 1, 4.
        dummy_point_index "DummyPointIndex": u8 = 0,
        unk_t01 "UnkT01" (hidden): u8 = 0,
        unk_t02 "UnkT02" (hidden): i16 = 0,
        unk_t04 "UnkT04" (hidden): i32 = 0,
    }
}

layout! {
    SoundDummy in Section {
        type_data {
            fields(dummy_point_index, unk_t01, unk_t02, unk_t04),
        }
    }
}

structs! {
    pub struct FallPreventionOverride as "SoulsFormats.MSB_NR+Region+FallPreventionOverride" {
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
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
    pub struct NavmeshCutting as "SoulsFormats.MSB_NR+Region+NavmeshCutting" {
    }
}

layout! {
    NavmeshCutting in Section {
    }
}

structs! {
    /// The exe's CSMapPlaceNameOverrideRegionMan region (formerly MapNameOverride): while the player is inside it,
    /// its LocationTextID replaces the one from the collision the player stands on. No retail NR map uses it;
    /// nightreign.exe reads +0 as an int (140B99AE0) like ER, so the ER layout is used. Files without type data for
    /// this type (written by older versions) are still read.
    pub struct MapPlaceNameOverride as "SoulsFormats.MSB_NR+Region+MapPlaceNameOverride" {
        /// Place-name text (PlaceName FMG) used instead of the collision's LocationTextID. -1: none.
        location_text_id "LocationTextID": i32 = -1,
        unk_t04 "UnkT04" (hidden): i32 = 0,
    }
}

layout! {
    MapPlaceNameOverride in Section {
        type_data {
            fields(location_text_id, unk_t04),
        }
    }
}

structs! {
    pub struct BigJumpExit as "SoulsFormats.MSB_NR+Region+BigJumpExit" {
    }
}

layout! {
    BigJumpExit in Section {
        type_data {
        }
    }
}

structs! {
    pub struct MountOverride as "SoulsFormats.MSB_NR+Region+MountOverride" {
    }
}

layout! {
    MountOverride in Section {
    }
}

structs! {
    pub struct SmallBaseAttach as "SoulsFormats.MSB_NR+Region+SmallBaseAttach" {
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
    }
}

layout! {
    SmallBaseAttach in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    pub struct BirdRoute as "SoulsFormats.MSB_NR+Region+BirdRoute" {
        unk00 "Unk00": i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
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
    pub struct ClearInfo as "SoulsFormats.MSB_NR+Region+ClearInfo" {
    }
}

layout! {
    ClearInfo in Section {
    }
}

structs! {
    pub struct RespawnOverride as "SoulsFormats.MSB_NR+Region+RespawnOverride" {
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
    pub struct UserEdgeRemovalInner as "SoulsFormats.MSB_NR+Region+UserEdgeRemovalInner" {
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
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
    pub struct UserEdgeRemovalOuter as "SoulsFormats.MSB_NR+Region+UserEdgeRemovalOuter" {
        unk00 "Unk00" (hidden): i32 = 0,
        unk04 "Unk04" (hidden): i32 = 0,
    }
}

layout! {
    UserEdgeRemovalOuter in Section {
        type_data {
            fields(unk00, unk04),
        }
    }
}

structs! {
    /// The exe's CSDlcRideJumpRegionIns (formerly BigJumpSealable): a sealable spiritspring. It only launches the
    /// player while its event flag is ON, and shows one SFX while active and another while sealed. Loaded by the same
    /// ride jump loader as RideJump (nightreign.exe 140BA7080). Fields +0..+C match ER's DlcRideJump.
    pub struct DlcRideJump as "SoulsFormats.MSB_NR+Region+DlcRideJump" {
        /// Height the player will move upwards when activating this spiritspring (read as a float at +0).
        jump_height "JumpHeight": f32 = 0.0,
        /// SFX shown while the spiritspring is active. Negative uses the GameSystemCommonParam default.
        sfx_id "SfxID": i32 = -1,
        /// The spiritspring is active only while this event flag is ON. 0 or -1: always active.
        enable_event_flag_id "EnableEventFlagID": i32 = 0,
        /// SFX shown while the spiritspring is sealed (flag OFF). Negative uses the GameSystemCommonParam default.
        disabled_sfx_id "DisabledSfxID": i32 = -1,
        /// Unknown, NR only. Read as an int by 140B939F0 (-1 when there is no type data).
        unk_t10 "UnkT10": i32 = 0,
        /// Unknown, NR only. Read for MSB version 0x4F and later; when 0 or more it is used for a param lookup and an
        /// object created at the region (140B93C40).
        unk_t14 "UnkT14": i32 = 0,
    }
}

layout! {
    DlcRideJump in Section {
        type_data {
            fields(jump_height, sfx_id, enable_event_flag_id, disabled_sfx_id, unk_t10, unk_t14),
        }
    }
}

structs! {
    pub struct StaticWaypoint as "SoulsFormats.MSB_NR+Region+StaticWaypoint" {
    }
}

layout! {
    StaticWaypoint in Section {
    }
}

structs! {
    pub struct MapGridLayerConnection as "SoulsFormats.MSB_NR+Region+MapGridLayerConnection" {
    }
}

layout! {
    MapGridLayerConnection in Section {
    }
}

structs! {
    pub struct EnemySpawnPoint as "SoulsFormats.MSB_NR+Region+EnemySpawnPoint" {
    }
}

layout! {
    EnemySpawnPoint in Section {
    }
}

structs! {
    pub struct SoundState as "SoulsFormats.MSB_NR+Region+SoundState" {
    }
}

layout! {
    SoundState in Section {
    }
}

structs! {
    pub struct MapVisibilityOverride as "SoulsFormats.MSB_NR+Region+MapVisibilityOverride" {
    }
}

layout! {
    MapVisibilityOverride in Section {
    }
}

structs! {
    pub struct OpenCharacterActivateLimit as "SoulsFormats.MSB_NR+Region+OpenCharacterActivateLimit" {
    }
}

layout! {
    OpenCharacterActivateLimit in Section {
    }
}
