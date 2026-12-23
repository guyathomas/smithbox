//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use crate::{entries, layout, sections, structs, NoData, Shape};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Regions "POINT_PARAM_ST" version 73, names Utf16 unique,
    kind |r| u32 at 8;
    label |v| format!("{} {} {}", v.kind().name, v.shape.name(), v.name);

    /// A point or volume that triggers some sort of interaction.
    pub struct Region as "SoulsFormats.MSBE+Region" {
        /// The name of this entry.
        name "Name": String = String::from("Region: InvasionPoint"),
        /// The shape of the region.
        shape "Shape": Shape = Shape::Point {},
        /// The location of the region.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// The rotiation of the region, in degrees.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Presumed ID for regions. Unique per map / incremented per region.
        region_id "RegionID": i32 = 0,
        unk40 "Unk40": i32 = 0,
        /// Controls whether the region is active in different ceremonies.
        map_studio_layer "MapStudioLayer": u32 = 4294967295,
        unk_a "UnkA": Vec<i16> = Vec::new(),
        unk_b "UnkB": Vec<i16> = Vec::new(),
        unk_e08 "UnkE08": u8 = 0,
        map_id "MapID": i32 = 0,
        /// Unknown. The game reads it as a byte.
        unk_s04 "UnkS04": u8 = 0,
        /// Unknown; not read by the game.
        unk_s05 "UnkS05": u8 = 0,
        /// Unknown; not read by the game.
        unk_s06 "UnkS06": u8 = 0,
        /// Unknown; not read by the game.
        unk_s07 "UnkS07": u8 = 0,
        unk_s0c "UnkS0C": i32 = 0,
        /// If specified, the region is only active when the part is loaded.
        activation_part_name "ActivationPartName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            Option<String> = None,
        /// Identifies the region in event scripts.
        entity_id "EntityID": u32 = 0,
    }

    pub enum RegionData {
        /// A point where an invader can appear. Vanilla names are 侵入ポイント_ID_PRIORITY.
        InvasionPoint(InvasionPoint) = 1, "InvasionPoints", "Region: InvasionPoint";
        /// An environment map capture point (vanilla: Env_PointNNN). EnvironmentMapEffectBoxes use the point whose
        /// name ends in their env map number.
        EnvironmentMapPoint(EnvironmentMapPoint) = 2, "EnvironmentMapPoints", "Region: EnvironmentMapPoint";
        /// An area where a sound plays.
        Sound(Sound) = 4, "Sounds", "Region: Sound";
        /// A point where a particle effect can play.
        SFX(SFX) = 5, "SFX", "Region: SFX";
        /// A wind effect: an SFX placed with a WindArea region.
        WindSFX(WindSFX) = 6, "WindSFX", "Region: WindSFX";
        /// A warp destination or retry point (vanilla: ワープ先, リトライポイント), used by event scripts through its entity ID.
        /// NR calls the type ReturnPoint.
        SpawnPoint(SpawnPoint) = 8, "SpawnPoints", "Region: SpawnPoint";
        /// A developer message.
        Message(Message) = 9, "Messages", "Region: Message";
        /// An environment map effect box (vanilla: Env_BoxNNN): applies the env map of the Env_PointNNN point with
        /// its env map number, and links to irradiance volume GIIV NNN.
        EnvironmentMapEffectBox(EnvironmentMapEffectBox) = 17, "EnvironmentMapEffectBoxes",
            "Region: EnvironmentMapEffectBox";
        /// An area for wind effects (WindSFX reference it); no type data. NR calls the type WindPlacement.
        WindArea(NoData) = 18, "WindAreas", "Region: WindArea";
        /// Used to align different maps.
        Connection(Connection) = 21, "Connections", "Region: Connection";
        /// An automatically generated walk route point (vanilla: walk_route_MAP-CHR_N). NR calls the type
        /// SourceWaypoint.
        PatrolRoute22(PatrolRoute22) = 22, "PatrolRoute22s", "Region: PatrolRoute22";
        /// A spirit ash summon point (vanilla: バディ召喚ポイント), carrying an entity ID. No lookup of the type by number was
        /// found in the exe; its type data is four zero ints.
        BuddySummonPoint(BuddySummonPoint) = 26, "BuddySummonPoints", "Region: BuddySummonPoint";
        /// Inside this region, rolling objects (tumbleweeds and similar) spawn from RollingObjLotParamID instead of
        /// the map tile's own lot. Formerly named DisableTumbleweed.
        RollingObjectOverride(RollingObjectOverride) = 27, "RollingObjectOverrides", "Region: RollingObjectOverride";
        /// The exe's CSMsbPointOcclusionBox (formerly MufflingBox): a room of the sound occlusion graph. Its
        /// OcclusionPortals are the openings, and routes (MufflingPortalLink / MufflingBoxLink) join the portals.
        OcclusionBox(OcclusionBox) = 28, "OcclusionBoxes", "Region: OcclusionBox";
        /// The exe's CSMsbPointOcclusionPortal (formerly MufflingPortal): an opening of an OcclusionBox. Routes
        /// reference portals by their RegionID.
        OcclusionPortal(OcclusionPortal) = 29, "OcclusionPortals", "Region: OcclusionPortal";
        /// The exe's CSMsbPointSoundRegion: overrides map sound settings while the listener is inside it. The
        /// sound-region manager picks the active region separately for each field; a field only counts when it is not
        /// -1 and the region's shape is a Box.
        SoundRegion(SoundRegion) = 30, "SoundRegions", "Region: SoundRegion";
        /// Sound muffling plane. No retail ER map uses it and the game never references the type.
        MufflingPlane(NoData) = 31, "MufflingPlanes", "Region: MufflingPlane";
        /// A point along an NPC patrol path.
        PatrolRoute(PatrolRoute) = 32, "PatrolRoutes", "Region: PatrolRoute";
        /// The exe's CSMsbPointWorldMapPoint (formerly MapPoint): a point shown on the world map, with a discovery
        /// area and a re-entry area.
        WorldMapPoint(WorldMapPoint) = 33, "WorldMapPoints", "Region: WorldMapPoint";
        /// The exe's CSWeatherLotRegionMan region (formerly WeatherOverride). While the player is inside, each field
        /// that is not -1 overrides the map's value; with overlapping regions, the first match per field wins.
        WeatherLotRegion(WeatherLotRegion) = 35, "WeatherLotRegions", "Region: WeatherLotRegion";
        /// A sample point for the offline automatic draw-group generation (NR names the type AutoDrawGroupSample).
        /// Retail points are all named AutoDrawGroupPoint_NNN, in legacy dungeons only. Never read by the game.
        AutoDrawGroupPoint(AutoDrawGroupPoint) = 36, "AutoDrawGroupPoints", "Region: AutoDrawGroupPoint";
        /// A group placement point (the game's CSMsbPointGroupPlacementPoint): a group of enemies, placed from a
        /// RandomAppearParam row and tied to platoons, that gives a reward when all of them are defeated.
        GroupPlacementPoint(GroupPlacementPoint) = 37, "GroupPlacementPoints", "Region: GroupPlacementPoint";
        /// The exe's CSWorldMapDiscoveryPointIns (formerly MapPointDiscoveryOverride): the area in which the player
        /// discovers a map point. A WorldMapPoint uses it when its DiscoveryRegionName names this region; otherwise
        /// the game expands the WorldMapPoint's own shape.
        WorldMapDiscoveryPoint(NoData) = 38, "WorldMapDiscoveryPoints", "Region: WorldMapDiscoveryPoint";
        /// The exe's CSWorldMapReentryPointIns (formerly MapPointParticipationOverride; vanilla: 出場領域). The re-entry
        /// area of a map point. A WorldMapPoint uses it when its ReentryRegionName names this region; otherwise the
        /// game expands the WorldMapPoint's own shape.
        WorldMapReentryPoint(NoData) = 39, "WorldMapReentryPoints", "Region: WorldMapReentryPoint";
        /// A build-time marker named after a collision model (hitset_hAABBCCNN), usually one tile-sized box per
        /// open-world tile. Never read by the game.
        Hitset(Hitset) = 40, "Hitsets", "Region: Hitset";
        /// The exe's CSFastTravelOverrideRegionIns (formerly FastTravelRestriction): while the player is inside it,
        /// its flag replaces the EnableFastTravelEventFlagID of the collision and of MapDefaultInfoParam.
        FastTravelOverride(FastTravelOverride) = 41, "FastTravelOverrides", "Region: FastTravelOverride";
        /// A spawn point for weather assets. WeatherAssetCreateParam CreatePoint0-3 pick it by the 3-digit suffix of
        /// its name, which must be exactly "WeatherCreateAssetPoint_NNN"; the asset is created at its position and
        /// rotation. The type data is never read.
        WeatherCreateAssetPoint(WeatherCreateAssetPoint) = 42, "WeatherCreateAssetPoints",
            "Region: WeatherCreateAssetPoint";
        /// The exe's CSMsbPointPlayRegion (formerly PlayArea): inside it, its PlayRegionID competes with the
        /// PlayRegionID of the collision the player stands on. The one with the higher priority wins (collisions have
        /// a fixed priority of 10); a tie goes to the larger ID.
        PlayRegion(PlayRegion) = 43, "PlayRegions", "Region: PlayRegion";
        /// Mid-range environment map output marker (vanilla: 中景環境マップ出力目印ポイント). A build-time marker in the _10 LOD
        /// maps; never read by the game.
        EnvironmentMapOutput(NoData) = 44, "EnvironmentMapOutputs", "Region: EnvironmentMapOutput";
        /// The exe's ride jump region in CSRideJumpRegionManImpl (formerly MountJump): a spiritspring that launches
        /// Torrent upwards, marked by an SFX.
        RideJump(RideJump) = 46, "RideJumps", "Region: RideJump";
        /// A sound dummy point (formerly Dummy; NR calls it SoundDummy). The sound system registers its world
        /// position and feeds the listener's distance to it into the Wwise RTPC DistanceFromDummyPoint_0N, where N is
        /// DummyPointIndex.
        SoundDummy(SoundDummy) = 48, "SoundDummies", "Region: SoundDummy";
        /// Build-time marker: the generated fall-prevention walls are left out inside it (vanilla: 落下防止壁削除). Never
        /// read by the game.
        FallPreventionRemoval(FallPreventionRemoval) = 49, "FallPreventionRemovals", "Region: FallPreventionRemoval";
        /// Build-time marker for the offline navmesh build (vanilla: navmesh adjacent-cutting merge areas). Never
        /// read by the game.
        NavmeshCutting(NavmeshCutting) = 50, "NavmeshCuttings", "Region: NavmeshCutting";
        /// The exe's CSMapPlaceNameOverrideRegionMan region (formerly MapNameOverride): while the player is inside
        /// it, its LocationTextID replaces the one from the collision the player stands on.
        MapPlaceNameOverride(MapPlaceNameOverride) = 51, "MapPlaceNameOverrides", "Region: MapPlaceNameOverride";
        /// The exe's ride jump-off region in CSRideJumpRegionManImpl (formerly MountJumpFall): the descent area of a
        /// spiritspring. Riding into it gives the rider and Torrent the jump-off SpEffects (GameSystemCommonParam
        /// rideJumpoff_SpEffectIdPc / rideJumpoff_SpEffectId), and an SFX can mark it.
        RideJumpoff(RideJumpoff) = 52, "RideJumpoffs", "Region: RideJumpoff";
        /// The exe's CSDisableHorseOverrideRegionMan region (formerly HorseRideOverride): overrides whether Torrent
        /// can be summoned and ridden inside it, ahead of the collision's own setting.
        DisableHorseOverride(DisableHorseOverride) = 53, "DisableHorseOverrides", "Region: DisableHorseOverride";
        /// The exe's CSDlcRideJumpRegionIns (formerly LockedMountJump): a sealable DLC spiritspring. It only launches
        /// Torrent while its event flag is ON; it shows one SFX while active and another while sealed.
        DlcRideJump(DlcRideJump) = 54, "DlcRideJumps", "Region: DlcRideJump";
        /// The exe's CSDlcRideJumpoffRegionIns (formerly LockedMountJumpFall): the landing/descent area of a sealable
        /// DLC spiritspring. While it is active, riding into it gives the rider and Torrent the jump-off SpEffects
        /// (GameSystemCommonParam rideJumpoff_SpEffectIdPc / rideJumpoff_SpEffectId), and an SFX can mark it.
        DlcRideJumpoff(DlcRideJumpoff) = 55, "DlcRideJumpoffs", "Region: DlcRideJumpoff";
        /// Most likely an unused region.
        Other(NoData) = 4294967295, "Others", "Region: Other";
    }
}

layout! {
    Region {
        offset(name), kind(u32), id(i32), shape_kind(u32, shape), fields(position, rotation, region_id),
        offset(base_data1), offset(base_data2), fields(unk40, map_studio_layer), offset(shape_data: shape),
        offset(entity_data), offset(type_data: type_data), offset(unk4),
        at(name) {
            name(utf16), align(4),
        },
        at(base_data1) {
            list(i16, unk_a), align(4),
        },
        at(base_data2) {
            list(i16, unk_b), align(8),
        },
        at(shape_data: shape) {
            shape_data(shape),
        },
        at(entity_data) {
            refs(i32, Parts, activation_part_name), fields(entity_id, unk_e08), consts(u8: 0, 0, 0), consts(i32: 0),
            unless_kind(InvasionPoint, EnvironmentMapPoint, Sound, SFX, WindSFX, SpawnPoint, Message,
                EnvironmentMapEffectBox, WindArea, Connection, PatrolRoute22, BuddySummonPoint,
                RollingObjectOverride, Other) {
                align(8),
            },
        },
        at(type_data: type_data) {
            section(type_data),
        },
        when_kind(InvasionPoint, EnvironmentMapPoint, Sound, SFX, WindSFX, SpawnPoint, Message,
            EnvironmentMapEffectBox, WindArea, Connection, PatrolRoute22, BuddySummonPoint, RollingObjectOverride,
            Other) {
            align(8),
        },
        at(unk4) {
            fields(map_id, unk_s04, unk_s05, unk_s06, unk_s07), consts(i32: 0), fields(unk_s0c),
            consts(i32: 0, 0, 0, 0), align(8),
        },
    }
}

structs! {
    /// A point where an invader can appear. Vanilla names are 侵入ポイント_ID_PRIORITY.
    pub struct InvasionPoint as "SoulsFormats.MSBE+Region+InvasionPoint" {
        /// Ranks candidate invasion points together with their distance to the target player; vanilla points carry it
        /// in their name suffix (2182 of 2184).
        priority "Priority": i32 = 0,
    }
}

layout! {
    InvasionPoint in Section {
        type_data {
            fields(priority),
        }
    }
}

structs! {
    /// An environment map capture point (vanilla: Env_PointNNN). EnvironmentMapEffectBoxes use the point whose name
    /// ends in their env map number.
    pub struct EnvironmentMapPoint as "SoulsFormats.MSBE+Region+EnvironmentMapPoint" {
        unk_t00 "UnkT00": f32 = 0.0,
        unk_t04 "UnkT04": i32 = 0,
        unk_t0d "UnkT0D": bool = false,
        unk_t0e "UnkT0E": bool = false,
        unk_t0f "UnkT0F": bool = false,
        unk_t10 "UnkT10": f32 = 0.0,
        unk_t14 "UnkT14": f32 = 0.0,
        /// Map the point belongs to: bytes 0-2 are compared with a map ID's AA/BB/CC (byte 0 = 0: none). Byte 3 is
        /// not read.
        unk_map_id "UnkMapID": [u8; 4] = [0; 4],
        unk_t20 "UnkT20": i32 = 0,
        unk_t24 "UnkT24": i32 = 0,
        unk_t28 "UnkT28": i32 = 0,
        unk_t2c "UnkT2C": u8 = 0,
        unk_t2d "UnkT2D": u8 = 0,
    }
}

layout! {
    EnvironmentMapPoint in Section {
        type_data {
            fields(unk_t00, unk_t04), consts(i32: -1), consts(u8: 0),
            fields(unk_t0d, unk_t0e, unk_t0f, unk_t10, unk_t14, unk_map_id), consts(i32: 0),
            fields(unk_t20, unk_t24, unk_t28, unk_t2c, unk_t2d), consts(i16: 0),
        }
    }
}

structs! {
    /// An area where a sound plays.
    pub struct Sound as "SoulsFormats.MSBE+Region+Sound" {
        /// The category of the sound.
        sound_type "SoundType": i32 = 0,
        /// The ID of the sound.
        sound_id "SoundID": i32 = 0,
        /// References to other regions used to build a composite shape.
        child_region_names "ChildRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
            [Option<String>; 16] = [const { None }; 16],
        /// Unknown. Not seen read by the game.
        unk_t49 "UnkT49": bool = false,
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(sound_type, sound_id), refs(i32, Regions, child_region_names), consts(u8: 0), fields(unk_t49),
            consts(u8: 0, 0),
        }
    }
}

structs! {
    /// A point where a particle effect can play.
    pub struct SFX as "SoulsFormats.MSBE+Region+SFX" {
        /// The ID of the particle effect FFX.
        effect_id "EffectID": i32 = 0,
        /// If non-zero, the effect is off by default until enabled by event scripts. The game reads it as a byte.
        start_disabled "StartDisabled": u8 = 0,
        /// Unknown flag, read as a byte and passed to the SFX creation (non-zero = true). 0 in retail.
        unk_t05 "UnkT05": u8 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id, start_disabled, unk_t05), consts(i16: 0),
        }
    }
}

structs! {
    /// A wind effect: an SFX placed with a WindArea region.
    pub struct WindSFX as "SoulsFormats.MSBE+Region+WindSFX" {
        /// ID of the effect FFX.
        effect_id "EffectID": i32 = 0,
        /// Reference to a WindArea region.
        wind_area_name "WindAreaName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
            Option<String> = None,
        /// When 0 or more, sets a value on the created wind effect; -1 (every retail region) leaves the effect's own
        /// value.
        unk_t08 "UnkT08": f32 = 0.0,
    }
}

layout! {
    WindSFX in Section {
        type_data {
            fields(effect_id), refs(i32, Regions, wind_area_name), fields(unk_t08),
        }
    }
}

structs! {
    /// A warp destination or retry point (vanilla: ワープ先, リトライポイント), used by event scripts through its entity ID. NR
    /// calls the type ReturnPoint.
    pub struct SpawnPoint as "SoulsFormats.MSBE+Region+SpawnPoint" {
    }
}

layout! {
    SpawnPoint in Section {
        type_data {
            consts(i32: -1, 0, 0, 0),
        }
    }
}

structs! {
    /// A developer message.
    pub struct Message as "SoulsFormats.MSBE+Region+Message" {
        /// ID of the message's text in the FMGs.
        message_id "MessageID": i16 = -1,
        /// Unknown. Always 0 or 2 (2 on seven hint messages). Copied into the blood message instance right after
        /// MessageID (CS::BloodMessageIns +30h, MessageID at +2Ch), and the two are read together as one value.
        unk_t02 "UnkT02": i16 = 0,
        /// Whether the message requires Seek Guidance to appear.
        hidden "Hidden": bool = false,
        item_lot_param_id "ItemLotParamID": i32 = 0,
        message_sfx_id "MessageSfxID": i32 = 0,
        /// Event Flag required to be ON for the message to appear.
        enable_event_flag_id "EnableEventFlagID": u32 = 0,
        /// ID of character to render along with the message.
        character_model_name "CharacterModelName": i32 = 0,
        /// NpcParam ID to use when rendering a character with the message.
        npc_param_id "NPCParamID": i32 = 0,
        /// Animation ID to use when rendering a character with the message.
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
    /// env map number, and links to irradiance volume GIIV NNN.
    pub struct EnvironmentMapEffectBox as "SoulsFormats.MSBE+Region+EnvironmentMapEffectBox" {
        /// Distance from camera required before enabling envmap. 0 = always enabled.
        display_distance "DisplayDistance": f32 = 0.0,
        /// Distance it takes for an envmap to fully transition into view.
        fade_distance "FadeDistance": f32 = 0.0,
        /// Applies parallax correction to the env map (non-zero = on).
        parallax_correction "ParallaxCorrection": u8 = 0,
        /// The box priority for MSB versions before 0x38. Later versions (every retail map with boxes) use Priority
        /// instead; 10 in retail.
        legacy_priority "LegacyPriority": u8 = 10,
        /// The env map number this box uses (Env_Point and GIIV volume). -1: the three digits at the end of the box
        /// name (Env_Box015 = 15).
        env_map_number "EnvMapNumber": i16 = -1,
        /// Extends the influence bounds of the box beyond its shape on the negative X/Y/Z sides (local, metres). The
        /// game uses min = -size/2 - this. 0 in retail.
        bounds_expand_negative "BoundsExpandNegative": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Extends the influence bounds of the box beyond its shape on the positive X/Y/Z sides (local, metres). The
        /// game uses max = size/2 + this. 0 in retail.
        bounds_expand_positive "BoundsExpandPositive": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Strength of ambient specular light (+24): the EnvMapRegion "Specular Color Scale". Was read as the diffuse
        /// intensity; the loader (140B39A99) copies it to the same param slot AC6 labels specular.
        ambient_specular_intensity "AmbientSpecularIntensity": f32 = 1.0,
        /// Strength of ambient diffuse light (+28): the EnvMapRegion "Diffuse Color Scale" (140B39A8B).
        ambient_diffuse_intensity "AmbientDiffuseIntensity": f32 = 1.0,
        /// Selects two irradiance volume flags, stored in the volume record next to the ambient intensities: 0 = both
        /// on, 1 = only the second, 2 = only the first, other = default (both on). 0 in retail except two boxes (1).
        unk_t2c "UnkT2C": u8 = 0,
        /// Unknown. Copied with the UnkT2C flags but never read, so it has no effect in ER. 0 in retail.
        unk_t2d "UnkT2D": u8 = 0,
        /// Affects lighting with other fields when true. Possibly normalizes light when false.
        is_modify_light "IsModifyLight": bool = true,
        /// Unknown. Passed to the irradiance volume setup (140B37F90), which never reads it: no effect in ER.
        unk_t2f "UnkT2F": bool = true,
        /// A second env map / irradiance volume number for this box; when 0 or more, the volume setup runs a second
        /// time with it. -1: none.
        additional_env_map_number "AdditionalEnvMapNumber": i16 = -1,
        /// Unknown. Passed to the irradiance volume setup (140B37F90), which never reads it: no effect in ER.
        unk_t32 "UnkT32": bool = false,
        /// Unknown. Passed to the irradiance volume setup (140B37F90), which never reads it: no effect in ER.
        unk_t33 "UnkT33": bool = true,
        /// The box priority (MSB version 0x38 and later). Retail: 10, 20, 30, 21, 31, 22 and others.
        priority "Priority": i16 = 10,
        /// Unknown. Passed (MSB version 0x3F and later; older versions pass 1) to the irradiance volume setup
        /// (140B37F90), which never reads it: no effect in ER.
        unk_t36 "UnkT36": bool = true,
    }
}

layout! {
    EnvironmentMapEffectBox in Section {
        type_data {
            fields(display_distance, fade_distance, parallax_correction, legacy_priority, env_map_number,
                bounds_expand_negative, bounds_expand_positive, ambient_specular_intensity,
                ambient_diffuse_intensity, unk_t2c, unk_t2d, is_modify_light, unk_t2f, additional_env_map_number,
                unk_t32, unk_t33, priority, unk_t36),
            consts(u8: 0), consts(i32: 0),
        }
    }
}

structs! {
    /// Used to align different maps.
    pub struct Connection as "SoulsFormats.MSBE+Region+Connection" {
        /// Map ID this connection targets.
        target_map_id "TargetMapID": [i8; 4] = [0; 4],
    }
}

layout! {
    Connection in Section {
        type_data {
            fields(target_map_id), consts(i32: 0, 0, 0),
        }
    }
}

structs! {
    /// An automatically generated walk route point (vanilla: walk_route_MAP-CHR_N). NR calls the type SourceWaypoint.
    pub struct PatrolRoute22 as "SoulsFormats.MSBE+Region+PatrolRoute22" {
    }
}

layout! {
    PatrolRoute22 in Section {
        type_data {
            consts(i32: -1, 0),
        }
    }
}

structs! {
    /// A spirit ash summon point (vanilla: バディ召喚ポイント), carrying an entity ID. No lookup of the type by number was
    /// found in the exe; its type data is four zero ints.
    pub struct BuddySummonPoint as "SoulsFormats.MSBE+Region+BuddySummonPoint" {
    }
}

layout! {
    BuddySummonPoint in Section {
        type_data {
            consts(i32: 0, 0, 0, 0),
        }
    }
}

structs! {
    /// Inside this region, rolling objects (tumbleweeds and similar) spawn from RollingObjLotParamID instead of the
    /// map tile's own lot. Formerly named DisableTumbleweed.
    pub struct RollingObjectOverride as "SoulsFormats.MSBE+Region+RollingObjectOverride" {
        /// The RollingObjLotParam row used for spawns inside the region. -1 means nothing spawns.
        rolling_obj_lot_param_id "RollingObjLotParamID" [MSBParamReference(ParamName = "RollingObjLotParam")]:
            i32 = -1,
    }
}

layout! {
    RollingObjectOverride in Section {
        type_data {
            fields(rolling_obj_lot_param_id), consts(i32: 0, 0),
        }
    }
}

structs! {
    /// The exe's CSMsbPointOcclusionBox (formerly MufflingBox): a room of the sound occlusion graph. Its
    /// OcclusionPortals are the openings, and routes (MufflingPortalLink / MufflingBoxLink) join the portals.
    pub struct OcclusionBox as "SoulsFormats.MSBE+Region+OcclusionBox" {
        /// The room number. Several boxes can share a number and form one room; each OcclusionPortal names the room
        /// it belongs to with the same number.
        box_number "BoxNumber": i32 = 0,
        /// Unknown. 100 in every retail box; not seen read.
        unk_t24 "UnkT24": f32 = 0.0,
        /// Unknown. 100 in every retail box; not seen read.
        unk_t34 "UnkT34": f32 = 0.0,
        /// Unknown. -1 in every retail box; not seen read.
        unk_t3c "UnkT3C": f32 = 0.0,
        /// Unknown. -1 in every retail box; not seen read.
        unk_t40 "UnkT40": f32 = 0.0,
        /// Unknown. -1 in every retail box; not seen read.
        unk_t44 "UnkT44": f32 = 0.0,
    }
}

layout! {
    OcclusionBox in Section {
        type_data {
            fields(box_number), consts(i32: 0, 0, 0, 0, 0, 32, 0, 0), fields(unk_t24), consts(i32: 0, 0, 0),
            fields(unk_t34), consts(i32: 0), fields(unk_t3c, unk_t40, unk_t44),
        }
    }
}

structs! {
    /// The exe's CSMsbPointOcclusionPortal (formerly MufflingPortal): an opening of an OcclusionBox. Routes reference
    /// portals by their RegionID.
    pub struct OcclusionPortal as "SoulsFormats.MSBE+Region+OcclusionPortal" {
        /// The BoxNumber of the OcclusionBox this portal belongs to (414 of 414 retail portals match a box in their
        /// map).
        box_number "BoxNumber": i32 = 0,
    }
}

layout! {
    OcclusionPortal in Section {
        type_data {
            fields(box_number), consts(i32: 0, 0, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0, -1),
        }
    }
}

structs! {
    /// The exe's CSMsbPointSoundRegion: overrides map sound settings while the listener is inside it. The
    /// sound-region manager picks the active region separately for each field; a field only counts when it is not -1
    /// and the region's shape is a Box.
    pub struct SoundRegion as "SoulsFormats.MSBE+Region+SoundRegion" {
        /// Reverb type used inside the region, replacing MapDefaultInfoParam ReverbDefaultType and the automatic
        /// reverb selection. -1: no override.
        reverb_type "ReverbType": i8 = -1,
        /// Water body type for the region's water sound: 0 none, 1 sea (海), 2 lake (湖), 3 river (川). Regions with the
        /// same WaterType and WaterID form one water sound, named "type_ID:n" by the game.
        water_type "WaterType": u8 = 0,
        /// ID of the water sound group within its WaterType. Only used when WaterType is above 0.
        water_id "WaterID": u8 = 0,
        /// Outdoor/indoor override, like Collision OutdoorIndoorType: 0 outdoor, 1 half indoor, 2 indoor (Wwise
        /// OutdoorIndoor states). -1 = no override.
        outdoor_indoor_type "OutdoorIndoorType": i8 = -1,
        /// Wwise environment place type used inside the region. -1 = no override.
        wwise_env_place_type_id "WwiseEnvPlaceTypeID"
            [MSBParamReference(ParamName = "WwiseValueToStrParam_EnvPlaceType")]: i32 = -1,
        /// Replaces MapDefaultInfoParam EnvPlaceInfo inside the region; the game looks it up in
        /// WwiseValueToStrParam_EnvPlaceType and sets the Wwise state from its string. -1 = no override.
        env_place_info "EnvPlaceInfo" [MSBParamReference(ParamName = "WwiseValueToStrParam_EnvPlaceType")]: i16 = -1,
        /// Common place type used inside the region (-1 = none); the sound update switches to it after a 2-second
        /// delay.
        common_place_type "CommonPlaceType": i16 = -1,
        /// Replaces MapDefaultInfoParam isDisableAutoCliffWind inside the region: 1 disables the automatic cliff wind
        /// sound, 0 enables it, -1 = no override. Only read in DLC (m61) maps.
        disable_auto_cliff_wind "DisableAutoCliffWind": i8 = -1,
    }
}

layout! {
    SoundRegion in Section {
        type_data {
            fields(reverb_type, water_type, water_id, outdoor_indoor_type, wwise_env_place_type_id, env_place_info,
                common_place_type, disable_auto_cliff_wind),
            pattern(19, 0x00),
        }
    }
}

structs! {
    /// A point along an NPC patrol path.
    pub struct PatrolRoute as "SoulsFormats.MSBE+Region+PatrolRoute" {
        /// Action ID that AI scripts read for this point through the Lua function GetMovePointActionId. -1: none.
        /// Retail mostly 900001-900006.
        action_id "ActionID": i32 = -1,
    }
}

layout! {
    PatrolRoute in Section {
        type_data {
            fields(action_id),
        }
    }
}

structs! {
    /// The exe's CSMsbPointWorldMapPoint (formerly MapPoint): a point shown on the world map, with a discovery area
    /// and a re-entry area.
    pub struct WorldMapPoint as "SoulsFormats.MSBE+Region+WorldMapPoint" {
        /// Determines which WorldMapPointParam to use.
        world_map_point_param_id "WorldMapPointParamID": i32 = 0,
        /// A WorldMapDiscoveryPoint region that replaces this point's discovery area. Empty: the discovery area is
        /// this region's shape, expanded by DiscoveryExpandRangeXZ / DiscoveryExpandRangeY.
        discovery_region_name "DiscoveryRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
            Option<String> = None,
        /// Horizontal expansion of the shape for the discovery area. Negative: GameSystemCommonParam
        /// worldMapPointDiscoveryExpandRange.
        discovery_expand_range_xz "DiscoveryExpandRangeXZ": f32 = -1.0,
        /// Vertical expansion of the shape for the discovery area. Negative: GameSystemCommonParam
        /// worldMapPointDiscoveryExpandRange.
        discovery_expand_range_y "DiscoveryExpandRangeY": f32 = -1.0,
        /// A WorldMapReentryPoint region that replaces this point's re-entry area. Empty: the re-entry area is this
        /// region's shape, expanded by ReentryExpandRangeXZ / ReentryExpandRangeY.
        reentry_region_name "ReentryRegionName" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Region")]:
            Option<String> = None,
        /// Horizontal expansion of the shape for the re-entry area. Negative: GameSystemCommonParam
        /// worldMapPointReentryExpandRange.
        reentry_expand_range_xz "ReentryExpandRangeXZ": f32 = -1.0,
        /// Vertical expansion of the shape for the re-entry area. Negative: GameSystemCommonParam
        /// worldMapPointReentryExpandRange.
        reentry_expand_range_y "ReentryExpandRangeY": f32 = -1.0,
    }
}

layout! {
    WorldMapPoint in Section {
        type_data {
            fields(world_map_point_param_id), refs(i32, Regions, discovery_region_name),
            fields(discovery_expand_range_xz, discovery_expand_range_y), refs(i32, Regions, reentry_region_name),
            fields(reentry_expand_range_xz, reentry_expand_range_y), consts(i32: 0),
        }
    }
}

structs! {
    /// The exe's CSWeatherLotRegionMan region (formerly WeatherOverride). While the player is inside, each field that
    /// is not -1 overrides the map's value; with overlapping regions, the first match per field wins.
    pub struct WeatherLotRegion as "SoulsFormats.MSBE+Region+WeatherLotRegion" {
        /// Determines which WeatherLotParam ID to use. -1: no override.
        weather_lot_param_id "WeatherLotParamID": i32 = -1,
        /// Unknown, -1 = none (always -1 in retail; the loader sets it to -1 for MSB versions before 0x42). The
        /// manager merges it like the other fields and stores it, but nothing in the exe reads the stored value, so
        /// it has no effect in ER.
        unk_t04 "UnkT04": i32 = -1,
        /// Overrides MimicryEstablishmentTexParam isApplyMimicryLotLimitSpEffect0: -1 none, 0 off, 1 on. The loader
        /// sets the three overrides to -1 for MSB versions before 0x4A.
        apply_mimicry_lot_limit_sp_effect0 "ApplyMimicryLotLimitSpEffect0": i8 = -1,
        /// Overrides MimicryEstablishmentTexParam isApplyMimicryLotLimitSpEffect1: -1 none, 0 off, 1 on.
        apply_mimicry_lot_limit_sp_effect1 "ApplyMimicryLotLimitSpEffect1": i8 = -1,
        /// Overrides MimicryEstablishmentTexParam isApplyMimicryLotLimitSpEffect2: -1 none, 0 off, 1 on.
        apply_mimicry_lot_limit_sp_effect2 "ApplyMimicryLotLimitSpEffect2": i8 = -1,
        /// Unknown; 0 in retail and never read.
        unk_t0b "UnkT0B": i8 = 0,
    }
}

layout! {
    WeatherLotRegion in Section {
        type_data {
            fields(weather_lot_param_id, unk_t04, apply_mimicry_lot_limit_sp_effect0,
                apply_mimicry_lot_limit_sp_effect1, apply_mimicry_lot_limit_sp_effect2, unk_t0b),
            consts(i32: 0, 0, 0, 0, 0),
        }
    }
}

structs! {
    /// A sample point for the offline automatic draw-group generation (NR names the type AutoDrawGroupSample). Retail
    /// points are all named AutoDrawGroupPoint_NNN, in legacy dungeons only. Never read by the game.
    pub struct AutoDrawGroupPoint as "SoulsFormats.MSBE+Region+AutoDrawGroupPoint" {
        /// Unknown. -1, or a value always below the map's collision count (362 of 362 retail points), so probably an
        /// index into the map's collisions. Never read by the game.
        unk_t00 "UnkT00": i32 = 0,
    }
}

layout! {
    AutoDrawGroupPoint in Section {
        type_data {
            fields(unk_t00), consts(i32: 0, 0, 0, 0, 0, 0, 0),
        }
    }
}

structs! {
    /// A group placement point (the game's CSMsbPointGroupPlacementPoint): a group of enemies, placed from a
    /// RandomAppearParam row and tied to platoons, that gives a reward when all of them are defeated.
    pub struct GroupPlacementPoint as "SoulsFormats.MSBE+Region+GroupPlacementPoint" {
        /// RandomAppearParam row the group's enemies are placed from; 0 for none. 7 of the 12 distinct retail values
        /// are rows; the other 5 are on test points.
        random_appear_param_id "RandomAppearParamID": i32 = 0,
        /// PlatoonInfo events of the group (up to 4); the game checks a defeated character's platoon against them.
        platoon_event_names "PlatoonEventNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Event")]:
            [Option<String>; 4] = [const { None }; 4],
        /// References to enemies to defeat to receive the reward.
        part_names "PartNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            [Option<String>; 8] = [const { None }; 8],
        /// Assets tied to the group (up to 8). The group registers itself on each asset, and the asset only activates
        /// while the group does. Retail: three regions, all with a RandomAppearParamID.
        linked_asset_names "LinkedAssetNames" [MSBReference(ReferenceType = "SoulsFormats.MSBE+Part")]:
            [Option<String>; 8] = [const { None }; 8],
        /// HP/MPEstusFlaskRecoveryParam row applied when the whole group is defeated.
        estus_flask_recovery_id "EstusFlaskRecoveryID": i32 = 0,
    }
}

layout! {
    GroupPlacementPoint in Section {
        type_data {
            fields(random_appear_param_id), refs(i32, Events, platoon_event_names),
            refs(i32, Parts, part_names, linked_asset_names), fields(estus_flask_recovery_id), consts(i32: 0, 0),
        }
    }
}

structs! {
    /// A build-time marker named after a collision model (hitset_hAABBCCNN), usually one tile-sized box per
    /// open-world tile. Never read by the game.
    pub struct Hitset as "SoulsFormats.MSBE+Region+Hitset" {
        /// Unknown set ID (-1 to ~150), shared by the sub-boxes of one collision. Never read by the game.
        unk_t00 "UnkT00": i32 = 0,
    }
}

layout! {
    Hitset in Section {
        type_data {
            fields(unk_t00),
        }
    }
}

structs! {
    /// The exe's CSFastTravelOverrideRegionIns (formerly FastTravelRestriction): while the player is inside it, its
    /// flag replaces the EnableFastTravelEventFlagID of the collision and of MapDefaultInfoParam.
    pub struct FastTravelOverride as "SoulsFormats.MSBE+Region+FastTravelOverride" {
        /// Fast travel is allowed only while this event flag is ON. 0: no override.
        enable_fast_travel_event_flag_id "EnableFastTravelEventFlagID": u32 = 0,
    }
}

layout! {
    FastTravelOverride in Section {
        type_data {
            fields(enable_fast_travel_event_flag_id), consts(i32: 0),
        }
    }
}

structs! {
    /// A spawn point for weather assets. WeatherAssetCreateParam CreatePoint0-3 pick it by the 3-digit suffix of its
    /// name, which must be exactly "WeatherCreateAssetPoint_NNN"; the asset is created at its position and rotation.
    /// The type data is never read.
    pub struct WeatherCreateAssetPoint as "SoulsFormats.MSBE+Region+WeatherCreateAssetPoint" {
    }
}

layout! {
    WeatherCreateAssetPoint in Section {
        type_data {
            consts(i32: 0),
        }
    }
}

structs! {
    /// The exe's CSMsbPointPlayRegion (formerly PlayArea): inside it, its PlayRegionID competes with the PlayRegionID
    /// of the collision the player stands on. The one with the higher priority wins (collisions have a fixed priority
    /// of 10); a tie goes to the larger ID.
    pub struct PlayRegion as "SoulsFormats.MSBE+Region+PlayRegion" {
        /// The PlayRegionParam row used inside this region. -1: the region is ignored.
        play_region_id "PlayRegionID" [MSBParamReference(ParamName = "PlayRegionParam")]: i32 = -1,
        /// Priority against the collision's play region, whose priority is always 10. Negative: the region is
        /// ignored. The game reads it as a signed short.
        priority "Priority": i16 = 0,
    }
}

layout! {
    PlayRegion in Section {
        type_data {
            fields(play_region_id, priority), consts(i16: 0),
        }
    }
}

structs! {
    /// The exe's ride jump region in CSRideJumpRegionManImpl (formerly MountJump): a spiritspring that launches
    /// Torrent upwards, marked by an SFX.
    pub struct RideJump as "SoulsFormats.MSBE+Region+RideJump" {
        /// Height the player will move upwards when activating this spiritspring.
        jump_height "JumpHeight": f32 = 0.0,
        /// SFX shown at the spiritspring. Negative uses GameSystemCommonParam rideJumpRegionDefaultSfxId (806730 in
        /// retail).
        sfx_id "SfxID": i32 = -1,
    }
}

layout! {
    RideJump in Section {
        type_data {
            fields(jump_height, sfx_id),
        }
    }
}

structs! {
    /// A sound dummy point (formerly Dummy; NR calls it SoundDummy). The sound system registers its world position
    /// and feeds the listener's distance to it into the Wwise RTPC DistanceFromDummyPoint_0N, where N is
    /// DummyPointIndex.
    pub struct SoundDummy as "SoulsFormats.MSBE+Region+SoundDummy" {
        /// Which RTPC the point drives: 0-4 = DistanceFromDummyPoint_00-04. The game reads a byte and clamps it to 5.
        dummy_point_index "DummyPointIndex": u8 = 0,
    }
}

layout! {
    SoundDummy in Section {
        type_data {
            fields(dummy_point_index), consts(u8: 0), consts(i16: 0), consts(i32: 0),
        }
    }
}

structs! {
    /// Build-time marker: the generated fall-prevention walls are left out inside it (vanilla: 落下防止壁削除). Never read
    /// by the game.
    pub struct FallPreventionRemoval as "SoulsFormats.MSBE+Region+FallPreventionRemoval" {
    }
}

layout! {
    FallPreventionRemoval in Section {
        type_data {
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// Build-time marker for the offline navmesh build (vanilla: navmesh adjacent-cutting merge areas). Never read by
    /// the game.
    pub struct NavmeshCutting as "SoulsFormats.MSBE+Region+NavmeshCutting" {
    }
}

layout! {
    NavmeshCutting in Section {
        type_data {
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// The exe's CSMapPlaceNameOverrideRegionMan region (formerly MapNameOverride): while the player is inside it,
    /// its LocationTextID replaces the one from the collision the player stands on.
    pub struct MapPlaceNameOverride as "SoulsFormats.MSBE+Region+MapPlaceNameOverride" {
        /// Place-name text (PlaceName FMG) used instead of the collision's LocationTextID, with the same sign
        /// convention: negative values show the title card when entering, positive ones on map load.
        location_text_id "LocationTextID": i32 = 0,
    }
}

layout! {
    MapPlaceNameOverride in Section {
        type_data {
            fields(location_text_id), consts(i32: 0),
        }
    }
}

structs! {
    /// The exe's ride jump-off region in CSRideJumpRegionManImpl (formerly MountJumpFall): the descent area of a
    /// spiritspring. Riding into it gives the rider and Torrent the jump-off SpEffects (GameSystemCommonParam
    /// rideJumpoff_SpEffectIdPc / rideJumpoff_SpEffectId), and an SFX can mark it.
    pub struct RideJumpoff as "SoulsFormats.MSBE+Region+RideJumpoff" {
        /// SFX shown at the region. Negative uses GameSystemCommonParam rideJumpoff_SfxId (-1 in retail: none).
        sfx_id "SfxID": i32 = -1,
        /// Height of the SFX above the region's position. 0 or less uses GameSystemCommonParam
        /// rideJumpoff_SfxHeightOffset.
        sfx_height_offset "SfxHeightOffset": f32 = 0.0,
    }
}

layout! {
    RideJumpoff in Section {
        type_data {
            fields(sfx_id, sfx_height_offset),
        }
    }
}

structs! {
    /// The exe's CSDisableHorseOverrideRegionMan region (formerly HorseRideOverride): overrides whether Torrent can
    /// be summoned and ridden inside it, ahead of the collision's own setting.
    pub struct DisableHorseOverride as "SoulsFormats.MSBE+Region+DisableHorseOverride" {
        /// 1 = riding disabled, 2 = riding allowed (cancels a disable from the map). Other values: no override. The
        /// game reads it as a byte.
        override_type "OverrideType": u8 = 1,
    }
}

layout! {
    DisableHorseOverride in Section {
        type_data {
            fields(override_type), consts(u8: 0), consts(i16: 0), consts(i32: 0),
        }
    }
}

structs! {
    /// The exe's CSDlcRideJumpRegionIns (formerly LockedMountJump): a sealable DLC spiritspring. It only launches
    /// Torrent while its event flag is ON; it shows one SFX while active and another while sealed.
    pub struct DlcRideJump as "SoulsFormats.MSBE+Region+DlcRideJump" {
        /// Height the player will move upwards when activating this spiritspring.
        jump_height "JumpHeight": f32 = 0.0,
        /// SFX shown while the spiritspring is active. Negative uses GameSystemCommonParam
        /// dlcRideJumpRegionDefaultSfxId (841070 in retail).
        sfx_id "SfxID": i32 = -1,
        /// The spiritspring is active only while this event flag is ON. 0 or -1: always active.
        enable_event_flag_id "EnableEventFlagID": i32 = 0,
        /// SFX shown while the spiritspring is sealed (flag OFF). Negative uses GameSystemCommonParam
        /// dlcRideJumpRegionDefaultDisableSfxId (841071 in retail).
        disabled_sfx_id "DisabledSfxID": i32 = -1,
    }
}

layout! {
    DlcRideJump in Section {
        type_data {
            fields(jump_height, sfx_id, enable_event_flag_id, disabled_sfx_id),
        }
    }
}

structs! {
    /// The exe's CSDlcRideJumpoffRegionIns (formerly LockedMountJumpFall): the landing/descent area of a sealable DLC
    /// spiritspring. While it is active, riding into it gives the rider and Torrent the jump-off SpEffects
    /// (GameSystemCommonParam rideJumpoff_SpEffectIdPc / rideJumpoff_SpEffectId), and an SFX can mark it.
    pub struct DlcRideJumpoff as "SoulsFormats.MSBE+Region+DlcRideJumpoff" {
        /// SFX shown at the region. Negative uses GameSystemCommonParam dlcRideJumpoff_SfxId (-1 in retail: none).
        sfx_id "SfxID": i32 = -1,
        /// Height of the SFX above the region's position. 0 or less uses GameSystemCommonParam
        /// dlcRideJumpoff_SfxHeightOffset.
        sfx_height_offset "SfxHeightOffset": f32 = 0.0,
        /// The region is active only while this event flag is ON. 0 or -1: always active.
        enable_event_flag_id "EnableEventFlagID": i32 = 0,
    }
}

layout! {
    DlcRideJumpoff in Section {
        type_data {
            fields(sfx_id, sfx_height_offset, enable_event_flag_id),
        }
    }
}
