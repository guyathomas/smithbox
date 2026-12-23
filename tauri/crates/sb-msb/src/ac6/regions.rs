//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, layout, sections, structs, Shape};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Regions "POINT_PARAM_ST" version 52, names Utf16 unique,
    kind |r| i32 at 8;
    label |v| format!("{} {} {}", v.kind().name, v.shape.name(), v.name);

    /// A point or volume that triggers some sort of interaction.
    pub struct Region as "SoulsFormats.MSB_AC6+Region" {
        /// The name of this entry.
        name "Name": String = String::from("Region: EntryPoint"),
        type_index "TypeIndex": i32 = 0,
        /// The shape of the region.
        shape "Shape": Shape = Shape::Point {},
        /// The location of the region.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// The rotation of the region, in degrees.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// The region's ID: the game keeps the map's regions in a table keyed by it (140278D20) and takes the largest
        /// (141761480). As MSBE.Region.RegionID.
        region_id "RegionID": i32 = -1,
        /// Regions listed by the header +30 list (no read found; the +38 list is read). Empty in every retail MSB
        /// except the GarageCamera lanes, where it holds the reverse of ChildRegionNames (each point names the point
        /// before it).
        parent_region_names "ParentRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            Vec<Option<String>> = Vec::new(),
        /// Regions listed by the header +38 list, which the game reads; empty in every retail MSB except composite
        /// shapes.
        child_region_names "ChildRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            Vec<Option<String>> = Vec::new(),
        activation_part_name "ActivationPartName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Part")]:
            Option<String> = None,
        activation_part_index "ActivationPartIndex": i32 = 0,
        entity_id "EntityID": u32 = 0,
        unk_c08 "UnkC08": i8 = 0,
        /// Allows multiple regions to be identified by the same entity ID; read by index (0-7) for points param
        /// version 0x29 and later (14155E500). Only the first is set in retail (AiTarget 7000, EntryPoint 73xx).
        entity_group_ids "EntityGroupIDs": [i32; 8] = [0; 8],
        unk78 "Unk78" (hidden): i32 = -1,
        unk7c "Unk7C" (hidden): i32 = -1,
        type_offset "TypeOffset" (hidden): i64 = 0,
        other_type_data "OtherTypeData" (hidden): Vec<u8> = Vec::new(),
    }

    pub enum RegionData {
        /// An event trigger area (namelist 侵入判定 "intrusion check"), not an invasion point. armoredcore6.exe has no
        /// type-specific reader: the typed getter 14155E880 has no callers and no point collector is asked for type
        /// 1. Events reach it by entity ID or group through the generic area registry: 3[2] IF In/Outside Area
        /// (140A93DC0, evaluator 140A93F20 → 140AFD0E0), which treats a region disabled by 2003[1008] (wrapper +60h)
        /// as neither inside nor outside.
        EntryPoint(EntryPoint) = 1, "EntryPoints", "Region: EntryPoint";
        /// The capture point of an env map / irradiance volume. EnvMapEffectBox regions find their point by number:
        /// the box's FixedEnvMapNumber when 0 or more, else its EnvMapNumber, against the point's EnvMapNumber (older
        /// MSBs, version below 50, used the last three digits of the name, Env_PointNNN). When the box has
        /// UseIrradianceVolume set, the point's fields fill the irradiance volume capture settings (the GX debug
        /// menu's "IrradianceVolume Capture Param"); otherwise the defaults are used.
        EnvMapPoint(EnvMapPoint) = 2, "EnvMapPoints", "Region: EnvMapPoint";
        /// A placed sound emitter: the map sound manager plays Wwise event Play_ + type letter + 9-digit ID at the
        /// region, with a Sphere radius or Box half-size as the emitter volume (other shapes play as a point).
        Sound(Sound) = 4, "Sounds", "Region: Sound";
        /// A map effect: a looping FXR effect placed at the region's position and rotation (the shape is not used).
        /// Init 14120FCF0 copies the activation part's display groups (part +50h, 141549F10) as the effect's groups
        /// and sets the enabled flag (object +48h bit 27) when StartDisabled is 0; create 14120F080 reads EffectID (→
        /// object +354h), the region transform (14155E700) and the activation part's Gparam LightId ([part+70h]+0,
        /// with the MsbResCap map ID +850h), and requests the effect through 1416246F0 (EffectID −1 skips it). Event
        /// scripts switch it with Spawn / Delete Map SFX (2006[02] / 2006[01]) by EntityID.
        SFX(SFX) = 5, "SFX", "Region: SFX";
        /// A wind effect: a map SFX object (the same 360h-byte object as SFX, type 5, in the map's SFX array) that
        /// plays EffectID at the region's position and rotation (create 14120F35A), with the WindAreaName region as
        /// its area (update 14120E5B0). The effect shows while the activation part's draw groups are displayed (setup
        /// 14120FCF0; no part: always) and the object is enabled; EMEVD Spawn / Delete Map SFX find it by EntityID
        /// (141218360 / 141218330). The region's own shape is not read.
        WindSFX(WindSFX) = 6, "WindSFX", "Region: WindSFX";
        /// An environment map region: a Box that lights what is inside it with the map's baked env maps (the
        /// GILM####_##_rem specular and _iem diffuse cubemaps) and, with UseIrradianceVolume, its GIIV####_##
        /// irradiance volume. Set up per box and per bake by 1412D04D0 (texture reload 1412D2210), which fills an
        /// EnvMapRegion param (debug menu labels at 14240BFA5..14240C803) and registers it (1412CE0E0 → 142403F70).
        /// Non-Box shapes are skipped.
        EnvMapEffectBox(EnvMapEffectBox) = 17, "EnvMapEffectBoxes", "Region: EnvMapEffectBox";
        /// The area of a wind effect: a WindSFX names it by WindAreaIndex (a global region index, looked up without a
        /// type check, 14120E5B0 → 141557A30), and the region's shape (Sphere / Cylinder / Box; others skipped) and
        /// world transform become the effect's area (14268DEF0 / 14268DE20 / 14268DE80). No other read of type 18.
        WindPlacement(WindPlacement) = 18, "WindPlacements", "Region: WindPlacement";
        /// A Wwise spatial audio room (exe CSSoundSpatialRoom): a Box whose walls are sent to Wwise as reflective
        /// geometry ("Geometry_%04d"), with reverb / occlusion / reflection settings. The type data at +18 points to
        /// the room block at +20; getters 14157A270..14157A6D0 read it (version ≥ 0x21, +38..+44 version ≥ 0x26).
        MufflingBox(MufflingBox) = 28, "MufflingBoxes", "Region: MufflingBox";
        /// The exe's CSMsbPointOcclusionPortal: a Wwise spatial audio portal (an opening between two rooms). At map
        /// load the sound manager (141241542 → 141247350) calls AK::SpatialAudio::SetPortal with the region's
        /// transform, an extent from its shape (half-sizes; a Point gives 3 on every axis, 14155E3E0), enabled, and
        /// the front / back rooms below, then SetPortalObstructionAndOcclusion. Same layout as MSBE OcclusionPortal.
        /// Retail: one portal (m50_50_00_00).
        MufflingPortal(MufflingPortal) = 29, "MufflingPortals", "Region: MufflingPortal";
        /// A box that overrides the reverb and the outdoor / indoor sound state while the player is inside. Same
        /// layout as MSBE.Region.SoundRegion. Only Box shapes are used.
        SoundOverride(SoundOverride) = 30, "SoundOverrides", "Region: SoundOverride";
        /// A walk point of a PatrolRoute event. The route setup (1406430E0) copies each point's +0 and +4 into the
        /// route's walk point record (140628C80: +20 action ID, +24 turn type, labelled SetActionId / SetTurnType in
        /// the exe's debug text). A Sphere shape's radius is read for the point's inside test (140643EB0, Lua
        /// IsInsideMovePoint).
        Patrol(Patrol) = 32, "Patrols", "Region: Patrol";
        /// A marker shown on the HUD / mission map at the region's position (getters 14156CC50..14156CDC0). Turned on
        /// and off by EMEVD 2003[1000] Change Target Marker Enable State through the region's EntityID or one of its
        /// EntityGroupIDs (handler 140B00A60, only when UnkT00 is 1).
        FeMapDisplay(FeMapDisplay) = 33, "FeMapDisplays", "Region: FeMapDisplay";
        /// The mission's operational area (combat area): a box the player is tested against. EMEVD 3[29] IF In Combat
        /// Area (140A8E5C0) reads 0 inside the box, 1 inside the box grown by both margin sets, 2 elsewhere. Only Box
        /// shapes count (141579AA0), and an area disabled by 2003[1008] never counts as inside.
        OperationalArea(OperationalArea) = 35, "OperationalAreas", "Region: OperationalArea";
        AiInformationSharing(AiInformationSharing) = 36, "AiInformationSharings", "Region: AiInformationSharing";
        /// An AI destination point (CSMsbPointAiDest): found by the AI Lua bindings SearchAiDestinationPoint / Ex /
        /// Shoot and claimed with ReserveAiDestinationPoint.
        AiTarget(AiTarget) = 37, "AiTargets", "Region: AiTarget";
        /// Wwise ambient sound area (namelist wwise環境音). While the listener is in one, its environment ID drives the
        /// Wwise game parameters Env_Region_1st / Env_Region_2nd (type 0) or Env_Wind_1st / Env_Wind_2nd (type 1):
        /// the sound object's callback 14163A800 (registered on the point repository) collects up to two IDs per
        /// type, and 141643210 writes them through 141658A70 / 141658AA0 to RTPC slots 13-16 (range 0-99, 0 when
        /// absent).
        WwiseEnvironmentSound(WwiseEnvironmentSound) = 39, "WwiseEnvironmentSounds", "Region: WwiseEnvironmentSound";
        /// Generation bounds of the map's flying navigation (nav volume): the volume's grid is the box's world AABB
        /// (exact in 14 of 18 retail maps). Not read by armoredcore6.exe (no typed lookup or collector for type 45).
        /// No type data.
        NaviGeneration(NaviGeneration) = 45, "NaviGenerations", "Region: NaviGeneration";
        /// The area FromSoftware's tools capture as a top-down image of the map (namelist 上面図撮影領域). Not read by the
        /// game.
        TopdownView(TopdownView) = 46, "TopdownViews", "Region: TopdownView";
        /// A region attached to a character's dummy poly (exe 141763310 / 1417631B0); its world transform follows the
        /// character.
        CharacterFollowing(CharacterFollowing) = 47, "CharacterFollowings", "Region: CharacterFollowing";
        /// A volume that marks the navmesh faces inside it as Obstacle, Impassable or High Cost for enemy pathing. At
        /// map load (exe 14143C3E0) each type-49 region with a Sphere, Cylinder or Box shape becomes a Havok
        /// hkaiPointCloudSilhouetteGenerator (a navmesh cutter) keyed by RegionID; Change Area Enable State (EMEVD
        /// 2003[1008]) flips its enabled flag (14155FAD0 → 1414180E0).
        NavmeshCostControl(NavmeshCostControl) = 49, "NavmeshCostControls", "Region: NavmeshCostControl";
        /// An unused arena area (namelist アリーナ制圧領域, "arena control area"). armoredcore6.exe has no typed read of type
        /// 50 (no ptgetters getter; typerange 32 finds no point lookup or collector call with it). One retail region
        /// (m01_40_00_00, Cylinder, Entity ID 0). The type data is one int, asserted 0.
        ArenaControl(ArenaControl) = 50, "ArenaControls", "Region: ArenaControl";
        /// An arena respawn point (namelist アリーナ出現位置, "arena appearance position"). The one reader is the respawn
        /// picker 141112BC0: it collects every type-51 point (141571540 with 33h) whose map matches the respawning
        /// character's and whose EntityID % 10000 is not 401..499, and sorts them into three buckets by distance to
        /// the other characters (NetworkParam row 0 +6C ArenaEneNoRespawnDist, +70 ArenaFriPrioritizeDist, +74
        /// ArenaFriNoRespawnDist). Caller 141111469 warps the character to the chosen point's position and Y rotation
        /// + pi. The type data is one int, asserted 0.
        ArenaAppearance(ArenaAppearance) = 51, "ArenaAppearances", "Region: ArenaAppearance";
        /// A point on a garage camera lane (type 52). Points are chained by ChildRegionNames (the parent list holds
        /// the reverse links); one point per lane has EntityID 101600 + the GarageCameraAnimParam laneCamPointIdx.
        /// Retail: 16 in m00_10_00_00. The exe reader was not found (MSB Research.md §6b).
        GarageCamera(GarageCamera) = 52, "GarageCameras", "Region: GarageCamera";
        /// An area AI characters can't jump into or out of (ジャンプエッジ通行制限領域). The AI jump-edge check (140532860)
        /// refuses a jump whose two ends are split by an enabled region of this type (wrapper +60h == 0), in the maps
        /// of both ends. No type data (TypeOffset 0 in retail).
        JumpEdgeRestriction(JumpEdgeRestriction) = 53, "JumpEdgeRestrictions", "Region: JumpEdgeRestriction";
        /// The origin of an arena cutscene (カットシーン再生ポイント, cutscene playback point): when the game plays an arena or
        /// versus intro / outro cutscene it collects every enabled region of this type, takes the one whose
        /// PlaybackPointID matches the requested ID, and plays the cutscene relative to its position and rotation.
        CutscenePlayback(CutscenePlayback) = 54, "CutscenePlaybacks", "Region: CutscenePlayback";
        /// An area where the map's fall prevention walls (the f collision files) are left out (落下防止壁削除). Not read by
        /// the game (no typed getter, no 37h type test in either .text section); most likely an input to the offline
        /// wall generator, like ER's FallPreventionRemoval. Type data: two ints, asserted 0.
        FallPreventionWallRemoval(FallPreventionWallRemoval) = 55, "FallPreventionWallRemovals",
            "Region: FallPreventionWallRemoval";
        /// A jump pad area. Condition switch 1407D6AC0 case 22 (category 39) asks whether the character is inside any
        /// region of this type; jump state 138 (高度指定ジャンプ（マップ指定）) takes the first one in repo order holding the
        /// character (1407AA210 / visitor 14079F3B0) and passes JumpSpecifyAltParamID to the jump setup 14083C460.
        /// The enable flag (wrapper +60h) is not read.
        BigJump(BigJump) = 56, "BigJumps", "Region: BigJump";
        /// A general-purpose region for event scripts (type -1). The exe has no type-specific code for it: no typed
        /// getter, and no lookup or collector asks for type -1. It is reached through its entity ID / groups (EMEVD
        /// 3[2] areas, 2004[41] warps, 2000[7] event arguments, 2006[3] SFX...) or by name from Generator,
        /// PatrolRoute and MapGimmick events. 26 retail regions carry 8 zero bytes of type data, kept for the round
        /// trip.
        Other(Other) = -1, "Others", "Region: Other";
    }
}

layout! {
    Region {
        offset(name: any), kind(i32), fields(type_index), shape_kind(u32, shape),
        fields(position, rotation, region_id), offset(index_list30: any), offset(index_list38: any),
        fields(unk78, unk7c), offset(form: any), offset(common: any), offset(type: any), offset(struct98: any),
        at(name) {
            name(utf16), align(4),
        },
        at(index_list30) {
            ref_list(i16, i16, Regions, parent_region_names), align(4),
        },
        at(index_list38) {
            ref_list(i16, i16, Regions, child_region_names), align(8),
        },
        at(form: shape?) {
            shape_data(shape),
        },
        at(common) {
            shown_refs(i32, Parts, activation_part_name, activation_part_index), fields(entity_id, unk_c08),
            consts(u8: 0), consts(i16: -1), fields(entity_group_ids), consts(i32: 0), hook(region),
        },
        at(struct98) {
            consts(i32: -1, 0, -1), hook(region_2),
        },
        hook(region_3),
    }
}

structs! {
    /// An event trigger area (namelist 侵入判定 "intrusion check"), not an invasion point. armoredcore6.exe has no
    /// type-specific reader: the typed getter 14155E880 has no callers and no point collector is asked for type 1.
    /// Events reach it by entity ID or group through the generic area registry: 3[2] IF In/Outside Area (140A93DC0,
    /// evaluator 140A93F20 → 140AFD0E0), which treats a region disabled by 2003[1008] (wrapper +60h) as neither
    /// inside nor outside.
    pub struct EntryPoint as "SoulsFormats.MSB_AC6+Region+EntryPoint" {
        priority "Priority" (hidden): i32 = 0,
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
    /// The capture point of an env map / irradiance volume. EnvMapEffectBox regions find their point by number: the
    /// box's FixedEnvMapNumber when 0 or more, else its EnvMapNumber, against the point's EnvMapNumber (older MSBs,
    /// version below 50, used the last three digits of the name, Env_PointNNN). When the box has UseIrradianceVolume
    /// set, the point's fields fill the irradiance volume capture settings (the GX debug menu's "IrradianceVolume
    /// Capture Param"); otherwise the defaults are used.
    pub struct EnvMapPoint as "SoulsFormats.MSB_AC6+Region+EnvMapPoint" {
        /// Size of one irradiance volume voxel (GX: Voxel Size Basis). Clamped to 0.001 - 1000.
        voxel_size_basis "VoxelSizeBasis": f32 = 22.0,
        /// Number of light bounces of the irradiance capture (GX: Bounce Num). Default 2 without a point.
        bounce_num "BounceNum": i32 = 4,
        /// Light ID in the map's light bank used as both the directional and the sky light of the capture (GX: Dir
        /// Light Id, Sky Light Id). Negative values become 0. Was asserted -1; -1 on every retail point.
        light_id "LightID": i32 = -1,
        /// Sets a capture setting to 3 when on, 1 when off (3 is also the value without a point). Meaning not traced.
        env_map_point_unk_t0f "EnvMapPoint_UnkT0F": u8 = 1,
        /// Scale of the directional light in the capture (GX: Dir Light Scale). Default 1.
        dir_light_scale "DirLightScale": f32 = 1.0,
        /// Scale of the sky light in the capture (GX: Sky Light Scale). Default 1. Was asserted 1.
        sky_light_scale "SkyLightScale": f32 = 1.0,
        /// A flag passed to the irradiance volume capture settings. Meaning not traced.
        env_map_point_unk_t1f "EnvMapPoint_UnkT1F": u8 = 1,
        /// The number EnvMapEffectBox regions use to find this point (the game reads it as a short).
        env_map_number "EnvMapNumber": i32 = 0,
        /// Not read by the game.
        env_map_point_unk_t0c "EnvMapPoint_UnkT0C" (hidden): u8 = 1,
        /// Not read by the game.
        env_map_point_unk_t0d "EnvMapPoint_UnkT0D" (hidden): u8 = 1,
        /// Not read by the game.
        env_map_point_unk_t18 "EnvMapPoint_UnkT18" (hidden): i32 = 8389120,
        /// Not read by the game (bytes 0x1C-0x1E; byte 0x1F is EnvMapPoint_UnkT1F).
        env_map_point_unk_t1c "EnvMapPoint_UnkT1C" (hidden): u8 = 0,
        /// Not read by the game.
        env_map_point_unk_t1d "EnvMapPoint_UnkT1D" (hidden): u8 = 3,
        /// Not read by the game.
        env_map_point_unk_t1e "EnvMapPoint_UnkT1E" (hidden): u8 = 6,
    }
}

layout! {
    EnvMapPoint in Section {
        type_data {
            fields(voxel_size_basis, bounce_num, light_id, env_map_point_unk_t0c, env_map_point_unk_t0d),
            consts(u8: 1),
            fields(env_map_point_unk_t0f, dir_light_scale, sky_light_scale, env_map_point_unk_t18,
                env_map_point_unk_t1c, env_map_point_unk_t1d, env_map_point_unk_t1e, env_map_point_unk_t1f),
            when(version >= 52) {
                fields(env_map_number), consts(i32: 0),
            },
        }
    }
}

structs! {
    /// A placed sound emitter: the map sound manager plays Wwise event Play_ + type letter + 9-digit ID at the
    /// region, with a Sphere radius or Box half-size as the emitter volume (other shapes play as a point).
    pub struct Sound as "SoulsFormats.MSB_AC6+Region+Sound" {
        /// The sound type: the event name's letter, from the exe table "acfopsmvxbiyzegd" (0 a, 14 g).
        sound_type "SoundType": i32 = 0,
        /// The ID of the sound (the event name's 9 digits).
        sound_id "SoundID": i32 = 0,
        /// References to other regions used to build a composite shape.
        child_region_names "ChildRegionNames" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            [Option<String>; 16] = [const { None }; 16],
        /// If true, the map sound manager creates the sound switched off (entry flag cleared, 141251C54); EMEVD
        /// 2010[03] Set Map Sound State with the region's Entity ID switches it on.
        start_disabled "StartDisabled": bool = false,
        /// If true, the emitter uses acoustic preset 1 "occlusion only" instead of preset 0 "no occlusion / reverb"
        /// (14124F2F0 → table 144CB98E0; debug label "遮蔽対象か").
        enable_occlusion "EnableOcclusion": bool = false,
    }
}

layout! {
    Sound in Section {
        type_data {
            fields(sound_type, sound_id), refs(i32, Regions, child_region_names),
            fields(start_disabled, enable_occlusion), consts(u8: 0, 0),
        }
    }
}

structs! {
    /// A map effect: a looping FXR effect placed at the region's position and rotation (the shape is not used). Init
    /// 14120FCF0 copies the activation part's display groups (part +50h, 141549F10) as the effect's groups and sets
    /// the enabled flag (object +48h bit 27) when StartDisabled is 0; create 14120F080 reads EffectID (→ object
    /// +354h), the region transform (14155E700) and the activation part's Gparam LightId ([part+70h]+0, with the
    /// MsbResCap map ID +850h), and requests the effect through 1416246F0 (EffectID −1 skips it). Event scripts
    /// switch it with Spawn / Delete Map SFX (2006[02] / 2006[01]) by EntityID.
    pub struct SFX as "SoulsFormats.MSB_AC6+Region+SFX" {
        /// The ID of the FXR effect.
        effect_id "EffectID": i32 = 0,
        /// If non-zero, the effect is off until an event script spawns it (read as a byte by 14120FCF0).
        start_disabled "StartDisabled": u8 = 0,
        unk_t05 "UnkT05" (hidden): u8 = 0,
        unk_t06 "UnkT06" (hidden): u8 = 0,
        unk_t07 "UnkT07" (hidden): u8 = 0,
    }
}

layout! {
    SFX in Section {
        type_data {
            fields(effect_id, start_disabled, unk_t05, unk_t06, unk_t07),
        }
    }
}

structs! {
    /// A wind effect: a map SFX object (the same 360h-byte object as SFX, type 5, in the map's SFX array) that plays
    /// EffectID at the region's position and rotation (create 14120F35A), with the WindAreaName region as its area
    /// (update 14120E5B0). The effect shows while the activation part's draw groups are displayed (setup 14120FCF0;
    /// no part: always) and the object is enabled; EMEVD Spawn / Delete Map SFX find it by EntityID (141218360 /
    /// 141218330). The region's own shape is not read.
    pub struct WindSFX as "SoulsFormats.MSB_AC6+Region+WindSFX" {
        /// ID of the effect FFX (stored on the SFX object at +354h).
        effect_id "EffectID": i32 = 0,
        /// Reference to a WindArea region.
        wind_area_name "WindAreaName" [MSBReference(ReferenceType = "SoulsFormats.MSB_AC6+Region")]:
            Option<String> = None,
        /// When 0 or more, sent to the created effect as a value (14268DBC0: effect control +170h, flag +16Ch; no
        /// other caller, so which effect value it is is not known). Below 0 (every retail region: -1) keeps the
        /// effect's own value. Was asserted -1.
        unk_t08 "UnkT08": f32 = -1.0,
    }
}

layout! {
    WindSFX in Section {
        type_data {
            fields(effect_id), refs(i32, Regions, wind_area_name), fields(unk_t08), consts(i32: 0),
        }
    }
}

structs! {
    /// An environment map region: a Box that lights what is inside it with the map's baked env maps (the
    /// GILM####_##_rem specular and _iem diffuse cubemaps) and, with UseIrradianceVolume, its GIIV####_## irradiance
    /// volume. Set up per box and per bake by 1412D04D0 (texture reload 1412D2210), which fills an EnvMapRegion param
    /// (debug menu labels at 14240BFA5..14240C803) and registers it (1412CE0E0 → 142403F70). Non-Box shapes are
    /// skipped.
    pub struct EnvMapEffectBox as "SoulsFormats.MSB_AC6+Region+EnvMapEffectBox" {
        /// EnvMapRegion "Draw Distance": the box is drawn while the camera is within this distance. 0 or less: a
        /// distance worked out from the box's size (142403C40).
        enable_dist "EnableDist": f32 = 0.0,
        /// EnvMapRegion "Fade Distance": the blend from the box faces inwards. Values under 0.1 are raised to 0.1.
        transition_dist "TransitionDist": f32 = 5.0,
        /// EnvMapRegion "Parallax Corrected Area: Enable" (non-zero = on); Elden Ring's ApplyParallaxCorrection. Was
        /// asserted 0.
        parallax_correction "ParallaxCorrection": u8 = 0,
        /// EnvMapRegion "Priority" (was UnkT09).
        priority "Priority": u8 = 20,
        /// When 0 or more, replaces EnvMapNumber for the textures and volume, and registers the region as
        /// "FixedRegionId" with this number (was the UnkT0A / UnkT0B bytes, read as one value). -1: none.
        fixed_env_map_number "FixedEnvMapNumber": i16 = -1,
        /// Moves the box's -X / -Y / -Z faces outwards by these amounts. Was asserted 0.
        bounds_expand_negative "BoundsExpandNegative": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Moves the box's +X / +Y / +Z faces outwards by these amounts. Was asserted 0.
        bounds_expand_positive "BoundsExpandPositive": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// EnvMapRegion "Specular Color Scale".
        specular_light_mult "SpecularLightMult": f32 = 1.0,
        /// EnvMapRegion "Diffuse Color Scale" (was PointLightMult).
        diffuse_light_mult "DiffuseLightMult": f32 = 1.0,
        /// Sets "Enable Specular" / "Enable Diffuse": 0 both, 1 diffuse only, 2 specular only; other values keep
        /// both. Also decides whether the _rem / _iem cubemaps are loaded (was UnkT2C).
        env_map_components "EnvMapComponents": u8 = 0,
        /// EnvMapRegion "EmphasisHighlight" (non-zero = on); 0 in every retail box (was UnkT2D).
        emphasis_highlight "EmphasisHighlight": u8 = 0,
        /// Loads the box's GIIV irradiance volume and gives the region the matching EnvMapPoint's volume settings
        /// (was IsModifyLight).
        use_irradiance_volume "UseIrradianceVolume": u8 = 1,
        /// EnvMapRegion "Exclude Search" (non-zero = on) (was UnkT2F).
        exclude_search "ExcludeSearch": u8 = 0,
        /// When 0 or more, a second EnvMapRegion is registered with this number and Exclude Search on (MSB version
        /// 0x27 or later; was UnkT30). -1: none.
        additional_env_map_number "AdditionalEnvMapNumber": i16 = -1,
        /// The env map number: the GILM / GIIV texture number and the EnvMapPoint the box uses (MSB version 0x32 or
        /// later; older versions take it from an "env_box" name; was UnkT32).
        env_map_number "EnvMapNumber": i16 = 0,
    }
}

layout! {
    EnvMapEffectBox in Section {
        type_data {
            fields(enable_dist, transition_dist, parallax_correction, priority, fixed_env_map_number,
                bounds_expand_negative, bounds_expand_positive, specular_light_mult, diffuse_light_mult,
                env_map_components, emphasis_highlight, use_irradiance_volume, exclude_search,
                additional_env_map_number, env_map_number),
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// The area of a wind effect: a WindSFX names it by WindAreaIndex (a global region index, looked up without a
    /// type check, 14120E5B0 → 141557A30), and the region's shape (Sphere / Cylinder / Box; others skipped) and world
    /// transform become the effect's area (14268DEF0 / 14268DE20 / 14268DE80). No other read of type 18.
    pub struct WindPlacement as "SoulsFormats.MSB_AC6+Region+WindPlacement" {
    }
}

layout! {
    WindPlacement in Section {
        type_data {
        }
    }
}

structs! {
    /// A Wwise spatial audio room (exe CSSoundSpatialRoom): a Box whose walls are sent to Wwise as reflective
    /// geometry ("Geometry_%04d"), with reverb / occlusion / reflection settings. The type data at +18 points to the
    /// room block at +20; getters 14157A270..14157A6D0 read it (version ≥ 0x21, +38..+44 version ≥ 0x26).
    pub struct MufflingBox as "SoulsFormats.MSB_AC6+Region+MufflingBox" {
        /// The room's number (getter 14157A200): names its Wwise geometry "Geometry_%04d" and is part of the room's
        /// Wwise ID (200,000,000 + number, high dword from the owner).
        box_number "BoxNumber": i32 = 0,
        /// WwiseValueToStrParam_ReverbAuxBusType row (param index 0xF0, getter 14157A390; no caller found).
        reverb_aux_bus_type "ReverbAuxBusType": i32 = 2,
        /// Reverb level in percent (getter 14157A350 divides by 100; shown as "ReverbLv" in the debug display).
        reverb_level "ReverbLevel": f32 = 100.0,
        /// Occlusion in percent (getter 14157A4F0 / 100): the transmission loss of the room's Wwise wall surfaces
        /// (debug "Occlusion").
        occlusion "Occlusion": f32 = 20.0,
        /// WwiseValueToStrParam_ReflectTextureType row (param index 0xF2, getter 14157A310): the acoustic texture of
        /// the room's Wwise wall surfaces.
        reflect_texture_type "ReflectTextureType": i32 = 1,
        /// WwiseValueToStrParam_ReflectAuxBusType row (param index 0xF1, getter 14157A270). 0 in retail.
        reflect_aux_bus_type "ReflectAuxBusType": i32 = 0,
        /// Reflection level in percent (getter 14157A2D0 / 100; debug "ReflectLv").
        reflect_level "ReflectLevel": f32 = 100.0,
        /// When set (getter 14157A6D0, byte), the room's walls are not built at load (141249700 returns early); they
        /// are built (141249CA0) while the listener is inside the box and removed when it leaves (141248F70). 0 in
        /// retail.
        build_walls_on_entry "BuildWallsOnEntry": u8 = 0,
        /// Replace the Box's Width / Depth / Height when above 0 (getter 14157A400 returns half of each); −1 keeps
        /// the shape's size.
        override_width "OverrideWidth": f32 = -1.0,
        /// See OverrideWidth.
        override_depth "OverrideDepth": f32 = -1.0,
        /// See OverrideWidth.
        override_height "OverrideHeight": f32 = -1.0,
    }
}

layout! {
    MufflingBox in Section {
        type_data {
            fields(box_number), consts(i32: 0, 0, 0, 0, 0), consts(i64: 32),
            fields(reverb_aux_bus_type, reverb_level, occlusion, reflect_texture_type, reflect_aux_bus_type,
                reflect_level, build_walls_on_entry),
            consts(u8: 0), consts(i16: 0), fields(override_width, override_depth, override_height),
        }
    }
}

structs! {
    /// The exe's CSMsbPointOcclusionPortal: a Wwise spatial audio portal (an opening between two rooms). At map load
    /// the sound manager (141241542 → 141247350) calls AK::SpatialAudio::SetPortal with the region's transform, an
    /// extent from its shape (half-sizes; a Point gives 3 on every axis, 14155E3E0), enabled, and the front / back
    /// rooms below, then SetPortalObstructionAndOcclusion. Same layout as MSBE OcclusionPortal. Retail: one portal
    /// (m50_50_00_00).
    pub struct MufflingPortal as "SoulsFormats.MSB_AC6+Region+MufflingPortal" {
        /// Getter 14157AD70: only formats the portal's debug name "Portal_box%04d". MSBE: the owning box's number.
        box_number "BoxNumber": i32 = 0,
        /// Getter 14157AF10 (version ≥ 0x21): the portal's Wwise ID = (map key << 32) + 400,000,000 + value.
        portal_id "PortalID": i32 = 0,
        /// Getter 14157AE80: the portal's front room, Wwise room ID (map key << 32) + 100,000,000 + value.
        front_room_number "FrontRoomNumber": i32 = 0,
        /// Getter 14157AEB0: the back room, as FrontRoomNumber; 0 or less uses the Outdoors room (141242E40,
        /// "Room_Outdoors").
        back_room_number "BackRoomNumber": i32 = 0,
        /// Getter 14157AE10 (version ≥ 0x23): percent; when 0 or more, value / 100 is passed as both the obstruction
        /// and the occlusion of SetPortalObstructionAndOcclusion. −1 (retail) skips the call.
        obstruction_occlusion "ObstructionOcclusion": i32 = -1,
        /// +28: no getter.
        unk_t28 "UnkT28" (hidden): i32 = 0,
        /// +2C: getter 14157AEE0 exists but has no caller.
        unk_t2c "UnkT2C" (hidden): i32 = 0,
    }
}

layout! {
    MufflingPortal in Section {
        type_data {
            fields(box_number), consts(i32: 0, 0, 0, 0, 0), consts(i64: 32),
            fields(portal_id, front_room_number, unk_t28, unk_t2c, back_room_number, obstruction_occlusion),
        }
    }
}

structs! {
    /// A box that overrides the reverb and the outdoor / indoor sound state while the player is inside. Same layout
    /// as MSBE.Region.SoundRegion. Only Box shapes are used.
    pub struct SoundOverride as "SoulsFormats.MSB_AC6+Region+SoundOverride" {
        /// Reverb type while inside, sent to the Wwise ReverbType and RoomType RTPCs (range 0-8; 16 or more is
        /// ignored) and turns off auto reverb. -1 leaves it unchanged.
        reverb_type "ReverbType": i8 = 0,
        /// Wwise OutdoorIndoor / OutdoorIndoorForEnv state while inside: 0 Outdoor, 1 IndoorHalf, 2 IndoorAll. -1 (or
        /// any other value) leaves it unchanged.
        outdoor_indoor_type "OutdoorIndoorType": i8 = 0,
    }
}

layout! {
    SoundOverride in Section {
        type_data {
            fields(reverb_type), consts(u8: 0, 0), fields(outdoor_indoor_type), consts(i32: -1, -1, 0, 0, 0, 0, 0),
        }
    }
}

structs! {
    /// A walk point of a PatrolRoute event. The route setup (1406430E0) copies each point's +0 and +4 into the
    /// route's walk point record (140628C80: +20 action ID, +24 turn type, labelled SetActionId / SetTurnType in the
    /// exe's debug text). A Sphere shape's radius is read for the point's inside test (140643EB0, Lua
    /// IsInsideMovePoint).
    pub struct Patrol as "SoulsFormats.MSB_AC6+Region+Patrol" {
        /// The action at this move point; AI scripts get it with the Lua function GetMovePointActionId (1406378F0, -1
        /// when the index is out of range). No retail AI script calls it. As MSBE.Region.PatrolRoute.ActionID. -1 or
        /// 0 in retail.
        action_id "ActionID": i32 = 0,
        /// How the AI turns at this point (debug label 旋回タイプ). 0: smooth patrol (なめらか巡回), the route is blended
        /// through the point. 1: quick turn (クイックターン). Read as a byte by the move goals through 140637960; any other
        /// value (retail -1) gets neither the smoothing nor the quick turn. Retail: 0 ×1372, -1 ×492, 1 ×172.
        turn_type "TurnType": i8 = 0,
    }
}

layout! {
    Patrol in Section {
        type_data {
            fields(action_id, turn_type), consts(u8: 0, 0, 0),
        }
    }
}

structs! {
    /// A marker shown on the HUD / mission map at the region's position (getters 14156CC50..14156CDC0). Turned on and
    /// off by EMEVD 2003[1000] Change Target Marker Enable State through the region's EntityID or one of its
    /// EntityGroupIDs (handler 140B00A60, only when UnkT00 is 1).
    pub struct FeMapDisplay as "SoulsFormats.MSB_AC6+Region+FeMapDisplay" {
        /// Marker mode. 0: never listed. 1: target marker (event-controlled; UnkT02 and UnkT03 apply). Any other
        /// value is listed with kind = this value and icon type 1. 1 on all retail regions but one (2).
        fe_map_display_unk_t00 "FeMapDisplay_UnkT00": u8 = 0,
        /// Marker icon type, used when UnkT00 is 1 (otherwise 1). Values 2 to 7 are left out of one marker list
        /// (140D12560). Retail: 101, 102, 104, 1.
        fe_map_display_unk_t02 "FeMapDisplay_UnkT02": u8 = 0,
        /// When UnkT00 is 1 and this is set, the region's name is passed as the marker's label (14156CDC0).
        fe_map_display_unk_t03 "FeMapDisplay_UnkT03": u8 = 0,
        fe_map_display_unk_t01 "FeMapDisplay_UnkT01" (hidden): u8 = 0,
        fe_map_display_unk_t04 "FeMapDisplay_UnkT04" (hidden): i32 = 0,
    }
}

layout! {
    FeMapDisplay in Section {
        type_data {
            fields(fe_map_display_unk_t00, fe_map_display_unk_t01, fe_map_display_unk_t02, fe_map_display_unk_t03,
                fe_map_display_unk_t04),
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// The mission's operational area (combat area): a box the player is tested against. EMEVD 3[29] IF In Combat
    /// Area (140A8E5C0) reads 0 inside the box, 1 inside the box grown by both margin sets, 2 elsewhere. Only Box
    /// shapes count (141579AA0), and an area disabled by 2003[1008] never counts as inside.
    pub struct OperationalArea as "SoulsFormats.MSB_AC6+Region+OperationalArea" {
        /// Margin set A, horizontal: added to every side of the box (141579A10, 141579950). Applied only when the
        /// area's runtime mode (wrapper +68h, 141573B30) is 1 or 2, and always in the warning box.
        operational_area_unk_t00 "OperationalArea_UnkT00": f32 = 0.0,
        /// Margin set A, upward: added to the top of the box.
        operational_area_unk_t04 "OperationalArea_UnkT04": f32 = 0.0,
        /// Margin set A, downward: added below the bottom of the box.
        operational_area_unk_t08 "OperationalArea_UnkT08": f32 = 0.0,
        /// Margin set B, horizontal: with set A, the warning band on every side (141579950). Also read on its own by
        /// the HUD-side area system (getter 141579420, 140D1E880).
        operational_area_unk_t0c "OperationalArea_UnkT0C": f32 = 150.0,
        /// Margin set B, upward.
        operational_area_unk_t10 "OperationalArea_UnkT10": f32 = 150.0,
        /// Margin set B, downward.
        operational_area_unk_t14 "OperationalArea_UnkT14": f32 = 150.0,
        operational_area_unk_t18 "OperationalArea_UnkT18" (hidden): i32 = 0,
    }
}

layout! {
    OperationalArea in Section {
        type_data {
            fields(operational_area_unk_t00, operational_area_unk_t04, operational_area_unk_t08,
                operational_area_unk_t0c, operational_area_unk_t10, operational_area_unk_t14,
                operational_area_unk_t18),
        }
    }
}

structs! {
    pub struct AiInformationSharing as "SoulsFormats.MSB_AC6+Region+AiInformationSharing" {
    }
}

layout! {
    AiInformationSharing in Section {
        type_data {
        }
    }
}

structs! {
    /// An AI destination point (CSMsbPointAiDest): found by the AI Lua bindings SearchAiDestinationPoint / Ex / Shoot
    /// and claimed with ReserveAiDestinationPoint.
    pub struct AiTarget as "SoulsFormats.MSB_AC6+Region+AiTarget" {
        /// Point type (AIDestPoint_Type: 0 Snipe, 1 Cover, 2 Shield, 3 Defence, 4 Search, 5 Shoot); a search matches
        /// this or UnkT01.
        ai_target_unk_t00 "AiTarget_UnkT00": u8 = 0,
        /// Secondary point type, matched the same way as UnkT00.
        ai_target_unk_t01 "AiTarget_UnkT01": u8 = 0,
        /// For Shoot points: entity ID of the target character, matched by SearchAiDestinationPointShoot.
        ai_target_unk_t04 "AiTarget_UnkT04": i32 = 0,
    }
}

layout! {
    AiTarget in Section {
        type_data {
            fields(ai_target_unk_t00, ai_target_unk_t01), consts(i16: 0), fields(ai_target_unk_t04),
        }
    }
}

structs! {
    /// Wwise ambient sound area (namelist wwise環境音). While the listener is in one, its environment ID drives the
    /// Wwise game parameters Env_Region_1st / Env_Region_2nd (type 0) or Env_Wind_1st / Env_Wind_2nd (type 1): the
    /// sound object's callback 14163A800 (registered on the point repository) collects up to two IDs per type, and
    /// 141643210 writes them through 141658A70 / 141658AA0 to RTPC slots 13-16 (range 0-99, 0 when absent).
    pub struct WwiseEnvironmentSound as "SoulsFormats.MSB_AC6+Region+WwiseEnvironmentSound" {
        /// Which pair of Wwise game parameters the region feeds: 0 Env_Region (regional ambience), 1 Env_Wind (wind).
        /// Other values are ignored. The exe's MSB debug table calls it point_wwise_env_sound_env_type (環境タイプ).
        env_type "EnvType": u8 = 0,
        /// The value written to the Env_Region / Env_Wind game parameter (clamped to 0-99). The exe's MSB debug table
        /// calls it point_wwise_env_sound_env_id (環境ID).
        env_id "EnvID": u8 = 0,
    }
}

layout! {
    WwiseEnvironmentSound in Section {
        type_data {
            fields(env_type, env_id), consts(i16: 0),
        }
    }
}

structs! {
    /// Generation bounds of the map's flying navigation (nav volume): the volume's grid is the box's world AABB
    /// (exact in 14 of 18 retail maps). Not read by armoredcore6.exe (no typed lookup or collector for type 45). No
    /// type data.
    pub struct NaviGeneration as "SoulsFormats.MSB_AC6+Region+NaviGeneration" {
    }
}

layout! {
    NaviGeneration in Section {
        type_data {
        }
    }
}

structs! {
    /// The area FromSoftware's tools capture as a top-down image of the map (namelist 上面図撮影領域). Not read by the game.
    pub struct TopdownView as "SoulsFormats.MSB_AC6+Region+TopdownView" {
    }
}

layout! {
    TopdownView in Section {
        type_data {
        }
    }
}

structs! {
    /// A region attached to a character's dummy poly (exe 141763310 / 1417631B0); its world transform follows the
    /// character.
    pub struct CharacterFollowing as "SoulsFormats.MSB_AC6+Region+CharacterFollowing" {
        /// Entity ID of the followed character (resolved like EMEVD IDs, 140AD4950).
        character_following_unk_t00 "CharacterFollowing_UnkT00": i32 = 0,
        /// Dummy poly ID on the character; if missing, the character's own transform is used.
        character_following_unk_t04 "CharacterFollowing_UnkT04": i32 = 0,
        /// Offset X from the dummy poly, in its frame.
        character_following_unk_t08 "CharacterFollowing_UnkT08": f32 = 0.0,
        /// Offset Y from the dummy poly, in its frame.
        character_following_unk_t0c "CharacterFollowing_UnkT0C": f32 = 0.0,
        /// Offset Z from the dummy poly, in its frame.
        character_following_unk_t10 "CharacterFollowing_UnkT10": f32 = 0.0,
        /// Rotation offset X from the dummy poly, in degrees.
        character_following_unk_t14 "CharacterFollowing_UnkT14": f32 = 0.0,
        /// Rotation offset Y from the dummy poly, in degrees.
        character_following_unk_t18 "CharacterFollowing_UnkT18": f32 = 0.0,
        /// Rotation offset Z from the dummy poly, in degrees.
        character_following_unk_t1c "CharacterFollowing_UnkT1C": f32 = 0.0,
    }
}

layout! {
    CharacterFollowing in Section {
        type_data {
            fields(character_following_unk_t00, character_following_unk_t04, character_following_unk_t08,
                character_following_unk_t0c, character_following_unk_t10, character_following_unk_t14,
                character_following_unk_t18, character_following_unk_t1c),
        }
    }
}

structs! {
    /// A volume that marks the navmesh faces inside it as Obstacle, Impassable or High Cost for enemy pathing. At map
    /// load (exe 14143C3E0) each type-49 region with a Sphere, Cylinder or Box shape becomes a Havok
    /// hkaiPointCloudSilhouetteGenerator (a navmesh cutter) keyed by RegionID; Change Area Enable State (EMEVD
    /// 2003[1008]) flips its enabled flag (14155FAD0 → 1414180E0).
    pub struct NavmeshCostControl as "SoulsFormats.MSB_AC6+Region+NavmeshCostControl" {
        /// Read as a byte: 1 Obstacle (cutter material 0x8), 2 Impassable (0xFFFFFFFF, cut out), 3 High Cost
        /// (0x200000); any other value builds no cutter. The same mapping as AssetGeometryParam navimeshFlag.
        navmesh_cost_control_unk_t00 "NavmeshCostControl_UnkT00": u8 = 2,
        navmesh_cost_control_unk_t01 "NavmeshCostControl_UnkT01" (hidden): u8 = 0,
        navmesh_cost_control_unk_t02 "NavmeshCostControl_UnkT02" (hidden): u8 = 0,
        navmesh_cost_control_unk_t03 "NavmeshCostControl_UnkT03" (hidden): u8 = 0,
    }
}

layout! {
    NavmeshCostControl in Section {
        type_data {
            fields(navmesh_cost_control_unk_t00, navmesh_cost_control_unk_t01, navmesh_cost_control_unk_t02,
                navmesh_cost_control_unk_t03),
        }
    }
}

structs! {
    /// An unused arena area (namelist アリーナ制圧領域, "arena control area"). armoredcore6.exe has no typed read of type 50
    /// (no ptgetters getter; typerange 32 finds no point lookup or collector call with it). One retail region
    /// (m01_40_00_00, Cylinder, Entity ID 0). The type data is one int, asserted 0.
    pub struct ArenaControl as "SoulsFormats.MSB_AC6+Region+ArenaControl" {
    }
}

layout! {
    ArenaControl in Section {
        type_data {
            consts(i32: 0),
        }
    }
}

structs! {
    /// An arena respawn point (namelist アリーナ出現位置, "arena appearance position"). The one reader is the respawn picker
    /// 141112BC0: it collects every type-51 point (141571540 with 33h) whose map matches the respawning character's
    /// and whose EntityID % 10000 is not 401..499, and sorts them into three buckets by distance to the other
    /// characters (NetworkParam row 0 +6C ArenaEneNoRespawnDist, +70 ArenaFriPrioritizeDist, +74
    /// ArenaFriNoRespawnDist). Caller 141111469 warps the character to the chosen point's position and Y rotation +
    /// pi. The type data is one int, asserted 0.
    pub struct ArenaAppearance as "SoulsFormats.MSB_AC6+Region+ArenaAppearance" {
    }
}

layout! {
    ArenaAppearance in Section {
        type_data {
            consts(i32: 0),
        }
    }
}

structs! {
    /// A point on a garage camera lane (type 52). Points are chained by ChildRegionNames (the parent list holds the
    /// reverse links); one point per lane has EntityID 101600 + the GarageCameraAnimParam laneCamPointIdx. Retail: 16
    /// in m00_10_00_00. The exe reader was not found (MSB Research.md §6b).
    pub struct GarageCamera as "SoulsFormats.MSB_AC6+Region+GarageCamera" {
        /// Not traced; one value per lane (-0.2 on lane 1, -1 elsewhere).
        garage_camera_unk_t00 "GarageCamera_UnkT00": f32 = 0.0,
        /// Not traced; one value per lane (2 on the high lanes 3 and 4, 3 elsewhere).
        garage_camera_unk_t04 "GarageCamera_UnkT04": f32 = 0.0,
    }
}

layout! {
    GarageCamera in Section {
        type_data {
            fields(garage_camera_unk_t00, garage_camera_unk_t04), consts(i32: 0),
        }
    }
}

structs! {
    /// An area AI characters can't jump into or out of (ジャンプエッジ通行制限領域). The AI jump-edge check (140532860) refuses a
    /// jump whose two ends are split by an enabled region of this type (wrapper +60h == 0), in the maps of both ends.
    /// No type data (TypeOffset 0 in retail).
    pub struct JumpEdgeRestriction as "SoulsFormats.MSB_AC6+Region+JumpEdgeRestriction" {
    }
}

layout! {
    JumpEdgeRestriction in Section {
        type_data {
        }
    }
}

structs! {
    /// The origin of an arena cutscene (カットシーン再生ポイント, cutscene playback point): when the game plays an arena or
    /// versus intro / outro cutscene it collects every enabled region of this type, takes the one whose
    /// PlaybackPointID matches the requested ID, and plays the cutscene relative to its position and rotation.
    pub struct CutscenePlayback as "SoulsFormats.MSB_AC6+Region+CutscenePlayback" {
        /// Which cutscene request uses this point: 100 versus team A intro, 101 versus team B intro, 200
        /// single-player arena start and end. No other value is requested by the game.
        playback_point_id "PlaybackPointID": i32 = 0,
    }
}

layout! {
    CutscenePlayback in Section {
        type_data {
            fields(playback_point_id), consts(i32: 0),
        }
    }
}

structs! {
    /// An area where the map's fall prevention walls (the f collision files) are left out (落下防止壁削除). Not read by the
    /// game (no typed getter, no 37h type test in either .text section); most likely an input to the offline wall
    /// generator, like ER's FallPreventionRemoval. Type data: two ints, asserted 0.
    pub struct FallPreventionWallRemoval as "SoulsFormats.MSB_AC6+Region+FallPreventionWallRemoval" {
    }
}

layout! {
    FallPreventionWallRemoval in Section {
        type_data {
            consts(i32: 0, 0),
        }
    }
}

structs! {
    /// A jump pad area. Condition switch 1407D6AC0 case 22 (category 39) asks whether the character is inside any
    /// region of this type; jump state 138 (高度指定ジャンプ（マップ指定）) takes the first one in repo order holding the character
    /// (1407AA210 / visitor 14079F3B0) and passes JumpSpecifyAltParamID to the jump setup 14083C460. The enable flag
    /// (wrapper +60h) is not read.
    pub struct BigJump as "SoulsFormats.MSB_AC6+Region+BigJump" {
        /// JumpSpecifyAltParam row for the jump; a row field below 0 keeps the normal jump value, a missing row keeps
        /// all of them.
        jump_specify_alt_param_id "JumpSpecifyAltParamID": i32 = 0,
    }
}

layout! {
    BigJump in Section {
        type_data {
            fields(jump_specify_alt_param_id), consts(i32: 0),
        }
    }
}

structs! {
    /// A general-purpose region for event scripts (type -1). The exe has no type-specific code for it: no typed
    /// getter, and no lookup or collector asks for type -1. It is reached through its entity ID / groups (EMEVD 3[2]
    /// areas, 2004[41] warps, 2000[7] event arguments, 2006[3] SFX...) or by name from Generator, PatrolRoute and
    /// MapGimmick events. 26 retail regions carry 8 zero bytes of type data, kept for the round trip.
    pub struct Other as "SoulsFormats.MSB_AC6+Region+Other" {
    }
}

layout! {
    Other in Section {
        type_data {
        }
    }
}
