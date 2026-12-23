//! Generated from the C# format by `parity/MsbTables`. Change that or the hooks instead: see `docs/formats/msb.md`.

use super::hooks;
use crate::{entries, enums, layout, sections, structs};
use sb_io::Vector3;

sections! { type_data }

entries! {
    Parts "PARTS_PARAM_ST" version 5, names Utf16 unique,
    kind |r| u8 at r.varint_size();
    label |v| format!("{} \"{}\"", v.kind().name, v.name);

    /// A concrete map element.
    pub struct Part as "SoulsFormats.MSB2+Part" {
        /// The name of this entry; should generally be unique.
        name "Name": String = String::from("mXXXX_XXXX"),
        /// The name of the part's model, referencing ModelParam.
        model_name "ModelName": Option<String> = None,
        model_index "ModelIndex": i16 = 0,
        /// Location of the part.
        position "Position": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Rotation of the part, in degrees.
        rotation "Rotation": Vector3 = Vector3::new(0.0, 0.0, 0.0),
        /// Scale of the part; only supported for map pieces and objects.
        scale "Scale": Vector3 = Vector3::new(1.0, 1.0, 1.0),
        draw_groups "DrawGroups" (read_only): [u32; 4] = [4294967295; 4],
        nvm_groups "NvmGroups" (read_only): [u32; 4] = [4294967295; 4],
        disp_groups "DispGroups" (read_only): [u32; 4] = [4294967295; 4],
        light_id "LightID": i32 = 0,
        fog_id "FogID": i32 = 0,
        disable_fog "DisableFog": u8 = 0,
        unk6d "Unk6D" (hidden): u8 = 0,
        unk6e "Unk6E" (hidden): u8 = 0,
        unk6f "Unk6F" (hidden): u8 = 0,
    }

    pub enum PartData {
        /// A visible but intangible model.
        MapPiece(MapPiece) = 0, "MapPieces", "mXXXX_XXXX";
        /// A dynamic or interactible element.
        Object(Object) = 1, "Objects", "oXX_XXXX_XXXX";
        /// An invisible but physical surface that controls map loading and graphics settings, among other things.
        Collision(Collision) = 3, "Collisions", "hXX_XXXX_XXXX";
        /// An AI navigation mesh.
        Navmesh(Navmesh) = 4, "Navmeshes", "nXX_XXXX_XXXX";
        /// Causes another map to be loaded when standing on the referenced collision.
        ConnectCollision(ConnectCollision) = 5, "ConnectCollisions", "hXX_XXXX_XXXX";
        WarpCollision(WarpCollision) = 6, "WarpCollisions", "hXX_XXXX_XXXX";
    }
}

layout! {
    Part {
        offset(name), kind(u8), consts(u8: 0), id(i16), shown_refs(i16, Models, model_name, model_index),
        consts(i16: 0),
        fields(position, rotation, scale, draw_groups, nvm_groups, disp_groups, light_id, fog_id, disable_fog,
            unk6d, unk6e, unk6f),
        offset(type_data),
        when(long) {
            consts(i64: 0),
        },
        at(name) {
            name(utf16), hook(part),
        },
        at(type_data) {
            section(type_data),
        },
    }
}

structs! {
    /// A visible but intangible model.
    pub struct MapPiece as "SoulsFormats.MSB2+Part+MapPiece" {
        unk_t00 "UnkT00" (hidden): i16 = 0,
        unk_t02 "UnkT02" (hidden): u8 = 0,
    }
}

layout! {
    MapPiece in Section {
        type_data {
            fields(unk_t00, unk_t02), consts(u8: 0),
            when(long) {
                consts(i32: 0),
            },
        }
    }
}

structs! {
    /// A dynamic or interactible element.
    pub struct Object as "SoulsFormats.MSB2+Part+Object" {
        object_instance_id "ObjectInstanceID": u32 = 0,
        bonfire_id "BonfireID" (hidden): i16 = 0,
    }
}

layout! {
    Object in Section {
        type_data {
            fields(object_instance_id, bonfire_id), consts(i16: 0), consts(i32: 0, 0),
        }
    }
}

structs! {
    /// An invisible but physical surface that controls map loading and graphics settings, among other things.
    pub struct Collision as "SoulsFormats.MSB2+Part+Collision" {
        /// Navmesh group 0
        nvm_group0 "NvmGroup0": u32 = 0,
        /// Navmesh group 1
        nvm_group1 "NvmGroup1": u32 = 0,
        /// Navmesh group 2
        nvm_group2 "NvmGroup2": u32 = 0,
        /// Navmesh group 3
        nvm_group3 "NvmGroup3": u32 = 0,
        /// The sound space reverb type.
        sound_space_reverb_type "SoundSpaceReverbType": SoundSpaceReverbType = SoundSpaceReverbType(0),
        /// The sound space delay type.
        sound_space_delay_type "SoundSpaceDelayType": SoundSpaceDelayType = SoundSpaceDelayType(0),
        /// Memory block ID
        memory_block_id "MemoryBlockID": i8 = 0,
        /// The fltparam ID to apply whne ont his collision.
        filter_id "FilterID": u8 = 0,
        /// The hit filter to apply for this collision.
        hit_filter_id "HitFilterID": HitFilterType = HitFilterType(255),
        /// The ambient SFX attachment type within this collision.
        ambient_sfx_attach_type "AmbientSfxAttachType": AmbientSfxAttachType = AmbientSfxAttachType(0),
        /// Whether to disable invasions when on this collision.
        disable_invasion "DisableInvasion": u8 = 0,
        /// The ambient SFX ID for this collision.
        ambient_sfx_id "AmbientSfxID": i32 = 0,
        /// The player light SFX ID for this collision.
        player_light_sfx_id "PlayerLightSfxID": i32 = 0,
        /// The play area ID for this collision.
        play_area_id "PlayAreaID": i32 = 0,
        game_brightness0 "GameBrightness0": u8 = 0,
        game_brightness1 "GameBrightness1": u8 = 0,
        enemy_wall_memory_block_id_a "EnemyWallMemoryBlockID_A": i8 = 0,
        enemy_wall_memory_block_id_b "EnemyWallMemoryBlockID_B": i8 = 0,
        /// ID of tpf in menu\tex\icon\mapname to use for area name banner. ID is also interpreted for mapname FMG for
        /// load game menu text (ID example: 102510 = FMG 10250001).
        map_name_id "MapNameID": i32 = 0,
        delay_map_name_display "DelayMapNameDisplay": u8 = 0,
        /// ID of tpf in model\map\envbnd to use for cubemaps.
        cube_env_id "CubeEnvID": i16 = 0,
        camera_ex_follow_param_id "CameraExFollowParamID": i32 = 0,
        unk_t35 "UnkT35": u8 = 0,
        unk_t36 "UnkT36": i16 = 0,
        /// Shared identifier. Checked by ESD HitGroup commands.
        hit_group_id "HitGroupID": i32 = 0,
        unk_t40 "UnkT40": u8 = 0,
        unk_t44 "UnkT44": i32 = 0,
    }
}

layout! {
    Collision in Section {
        type_data {
            fields(nvm_group0, nvm_group1, nvm_group2, nvm_group3), named(u8, sound_space_reverb_type),
            named(u8, sound_space_delay_type), fields(memory_block_id, filter_id), named(u8, hit_filter_id),
            named(u8, ambient_sfx_attach_type), consts(u8: 0),
            fields(disable_invasion, ambient_sfx_id, player_light_sfx_id, play_area_id, game_brightness0,
                game_brightness1, enemy_wall_memory_block_id_a, enemy_wall_memory_block_id_b, map_name_id,
                delay_map_name_display),
            consts(u8: 0), fields(cube_env_id, camera_ex_follow_param_id), consts(u8: 0), fields(unk_t35, unk_t36),
            consts(i32: 0), fields(hit_group_id, unk_t40), consts(u8: 0, 0, 0), fields(unk_t44), pattern(0x10, 0x00),
        }
    }
}

structs! {
    /// An AI navigation mesh.
    pub struct Navmesh as "SoulsFormats.MSB2+Part+Navmesh" {
        navmesh_group0 "NavmeshGroup0": i32 = 0,
        navmesh_group1 "NavmeshGroup1": i32 = 0,
        navmesh_group2 "NavmeshGroup2": i32 = 0,
        navmesh_group3 "NavmeshGroup3": i32 = 0,
    }
}

layout! {
    Navmesh in Section {
        type_data {
            fields(navmesh_group0, navmesh_group1, navmesh_group2, navmesh_group3), pattern(0x10, 0x00),
        }
    }
}

structs! {
    /// Causes another map to be loaded when standing on the referenced collision.
    pub struct ConnectCollision as "SoulsFormats.MSB2+Part+ConnectCollision" {
        /// Name of the referenced collision part.
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB2+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        collision_index "CollisionIndex": i32 = 0,
        /// The map to load when on this collision.
        map_id "MapID" (private_set): [u8; 4] = [0; 4],
        unk_t08 "UnkT08" (hidden): i32 = 0,
        unk_t0c "UnkT0C" (hidden): u8 = 0,
    }
}

layout! {
    ConnectCollision in Section {
        type_data {
            shown_refs(i32, Parts.Collision, collision_name, collision_index), fields(map_id, unk_t08, unk_t0c),
            consts(u8: 0, 0, 0),
        }
    }
}

structs! {
    pub struct WarpCollision as "SoulsFormats.MSB2+Part+WarpCollision" {
        /// Name of the referenced collision part.
        collision_name "CollisionName"
            [MSBReference(ReferenceType = "SoulsFormats.MSB2+Part+Collision"), NoRenderGroupInheritence]:
            Option<String> = None,
        collision_index "CollisionIndex": i32 = 0,
        offset "Offset" (hidden): f32 = 0.0,
    }
}

layout! {
    WarpCollision in Section {
        type_data {
            shown_refs(i32, Parts.Collision, collision_name, collision_index), fields(offset),
        }
    }
}

enums! {
    pub SoundSpaceReverbType: u8 as "SoulsFormats.MSB2+SoundSpaceReverbType" {
        OUTDOORS "Outdoors" = 0,
        SMALL_ROOM "Small_Room" = 1,
        MEDIUM_ROOM "Medium_Room" = 2,
        LARGE_ROOM "Large_Room" = 3,
        GIANT_ROOM "Giant_Room" = 4,
    }
}

enums! {
    pub SoundSpaceDelayType: u8 as "SoulsFormats.MSB2+SoundSpaceDelayType" {
        OUTDOORS "Outdoors" = 0,
        SMALL_ROOM "Small_Room" = 1,
        MEDIUM_ROOM "Medium_Room" = 2,
        LARGE_ROOM "Large_Room" = 3,
        GIANT_ROOM "Giant_Room" = 4,
    }
}

enums! {
    pub HitFilterType: u8 as "SoulsFormats.MSB2+HitFilterType" {
        AUTOMATIC "Automatic" = 255,
        MAP "Map" = 100,
        FALL_DEATH "Fall_Death" = 1,
        FALL_DEATH_NO_CAMERA_DISCONNECTION "Fall_Death_No_Camera_Disconnection" = 2,
        FALL_DEATH_ON_LANDING "Fall_Death_on_Landing" = 3,
        FALL_DEATH_ON_LANDING_NO_CAMERA_DISCONNECTION "Fall_Death_on_Landing_No_Camera_Disconnection" = 4,
        UNKNOWN_5 "Unknown_5" = 5,
        CAMERA_DISCONNECTION "Camera_Disconnection" = 10,
        UNKNOWN_11 "Unknown_11" = 11,
        REFLECT_DRAW_GROUPS_ONLY "Reflect_Draw_Groups_Only" = 20,
        PER_ENEMY_MEMORY_BLOCK_BOUNDARY "Per_Enemy_Memory_Block_Boundary" = 30,
        PER_ENEMY_AREA_BOUNDARY "Per_Enemy_Area_Boundary" = 31,
        PER_WATER_SURFACE "Per_Water_Surface" = 40,
        UNKNOWN_50 "Unknown_50" = 50,
    }
}

enums! {
    pub AmbientSfxAttachType: u8 as "SoulsFormats.MSB2+AmbientSfxAttachType" {
        POSITION "Position" = 0,
        POSITION_AND_ANGLE "Position_and_Angle" = 1,
        POSITION_AND_Y_AXIS_ANGLE "Position_and_Y_axis_Angle" = 2,
    }
}
