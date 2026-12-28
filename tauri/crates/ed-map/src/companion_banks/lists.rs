//! What is in a file and is an object of the map each: lines, panels, volumes, probes and so on.

use std::marker::PhantomData;

use sb_assets::{Btab, BtabEntry};
use sb_contract::ProjectType::{self, *};
use sb_io::SoulsFile;
use sb_mapfiles::{acb, aip, btpb, fvb, mpw, msld};
use sb_maps::read::MapObject;
use sb_project::project_model;

use crate::session::{EntityData, EntityKind, FileKind, NewEntity, OpenMap};

/// A kind of file whose entries are objects of the map. The rest of the file stays as it is on the disk.
pub(super) trait List: Send + Sync + 'static {
    type File: SoulsFile + 'static;
    type Item: Send + 'static;

    const KIND: FileKind;
    const FILES: project_model::FileKind;
    const NAMES: Names;
    const GAMES: &'static [ProjectType];
    const READ_FAILED: &'static str;
    const WRITE_FAILED: &'static str;
    /// What the log says after a save.
    const SAVED: Option<&'static str> = None;

    /// Where the file is, when it is in another one.
    fn within(_game: ProjectType) -> Option<Within> {
        None
    }

    /// How the node of a file is called.
    fn node(file: &str, _map: &str) -> String {
        file.to_owned()
    }

    fn objects(file: &Self::File) -> Vec<NewEntity>;

    /// What an object under the node of the file is saved as. `None` for one that isn't of the file.
    fn item(map: &OpenMap, object: u32) -> Option<Self::Item>;

    fn fill(file: &mut Self::File, items: Vec<Self::Item>);
}

/// Which files belong to a map, by their name without extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Names {
    /// That with the name of the map. Only the first one.
    Same,
    /// Those with the name of the map and more, by their names.
    Starts,
    /// Those with the name of the map in it. Those of Dark Souls II have it without the `m`.
    Contains,
    /// Each file has those of all maps.
    Any,
}

/// A file in another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Within {
    /// The first that ends like this, in a binder with its data beside it.
    Split { end: &'static str, read_failed: &'static str, write_failed: &'static str },
    /// The one with the name of the map, in a binder for all maps.
    Shared { read_failed: &'static str, write_failed: &'static str },
}

fn object<T: MapObject + Clone>(kind: EntityKind, item: &T) -> NewEntity {
    NewEntity { kind, data: EntityData::object(item.clone()), children: Vec::new() }
}

fn held<T: MapObject + Clone>(map: &OpenMap, object: u32) -> Option<T> {
    map.entity(object).ok()?.data().downcast_ref::<T>().cloned()
}

/// The binders with the light data of a map in Dark Souls II.
fn in_lights(game: ProjectType, end: &'static str) -> Option<Within> {
    let (read_failed, write_failed) = ("MAP_Data_Failed_Read_GI", "MAP_Data_Failed_Write_GI");
    matches!(game, DS2 | DS2S).then_some(Within::Split { end, read_failed, write_failed })
}

/// Places where invaders appear in Elden Ring (`AutoInvadeBank`).
pub(super) struct InvadePoints;

impl List for InvadePoints {
    type File = aip::Aip;
    type Item = aip::AutoInvadePoint;

    const KIND: FileKind = FileKind::AIP;
    const FILES: project_model::FileKind = project_model::FileKind::AutoInvadePoints;
    const NAMES: Names = Names::Any;
    const GAMES: &'static [ProjectType] = &[ER];
    const READ_FAILED: &'static str = "MAP_Data_Failed_Read_AIP";
    const WRITE_FAILED: &'static str = "MAP_Data_Failed_Write_AIPBND";

    fn within(_: ProjectType) -> Option<Within> {
        let read_failed = "MAP_Data_Failed_Read_AIPBND";
        Some(Within::Shared { read_failed, write_failed: Self::WRITE_FAILED })
    }

    fn node(_: &str, map: &str) -> String {
        map.to_owned()
    }

    fn objects(file: &Self::File) -> Vec<NewEntity> {
        file.points.iter().map(|point| object(EntityKind::AutoInvadePoint, point)).collect()
    }

    fn item(map: &OpenMap, object: u32) -> Option<Self::Item> {
        held(map, object)
    }

    fn fill(file: &mut Self::File, items: Vec<Self::Item>) {
        file.points = items;
    }
}

/// Walls that only players in another world can't pass (`MultiPlayerWallBank`).
pub(super) struct MultiplayerWalls;

impl List for MultiplayerWalls {
    type File = mpw::Mpw;
    type Item = mpw::Panel;

    const KIND: FileKind = FileKind::MPW;
    const FILES: project_model::FileKind = project_model::FileKind::MultiplayerWalls;
    const NAMES: Names = Names::Same;
    const GAMES: &'static [ProjectType] = &[ER];
    const READ_FAILED: &'static str = "MAP_Data_Failed_Read_MPW";
    const WRITE_FAILED: &'static str = "MAP_Data_Failed_Write_MPW";
    const SAVED: Option<&'static str> = Some("MAP_Data_Save_MPW_PASS");

    fn node(_: &str, map: &str) -> String {
        format!("{map} (MPW)")
    }

    fn objects(file: &Self::File) -> Vec<NewEntity> {
        file.panels.iter().map(|panel| object(EntityKind::MultiPlayerWall, panel)).collect()
    }

    fn item(map: &OpenMap, object: u32) -> Option<Self::Item> {
        held(map, object)
    }

    fn fill(file: &mut Self::File, items: Vec<Self::Item>) {
        file.panels = items;
    }
}

/// Boxes of fog (`FogVolumeBank`).
pub(super) struct FogVolumes;

impl List for FogVolumes {
    type File = fvb::Fvb;
    type Item = fvb::Volume;

    const KIND: FileKind = FileKind::FVB;
    const FILES: project_model::FileKind = project_model::FileKind::FogVolumes;
    const NAMES: Names = Names::Starts;
    const GAMES: &'static [ProjectType] = &[AC6, ER, NR];
    const READ_FAILED: &'static str = "MAP_Data_Failed_Read_FVB";
    const WRITE_FAILED: &'static str = "MAP_Data_Failed_Write_FVB";
    const SAVED: Option<&'static str> = Some("MAP_Data_Save_FVB_PASS");

    fn objects(file: &Self::File) -> Vec<NewEntity> {
        file.volumes.iter().map(|volume| object(EntityKind::FogVolume, volume)).collect()
    }

    fn item(map: &OpenMap, object: u32) -> Option<Self::Item> {
        held(map, object)
    }

    fn fill(file: &mut Self::File, items: Vec<Self::Item>) {
        file.volumes = items;
    }
}

/// Where the player may go in Armored Core VI (`MapLimitBank`). The edges of an area are objects under it.
pub(super) struct MapLimits;

/// How far an edge has to be outside the bounds of its area for these to grow: those of the game are only rounded.
const BOUNDS_TOLERANCE: f32 = 0.01;

impl List for MapLimits {
    type File = msld::Msld;
    type Item = msld::Area;

    const KIND: FileKind = FileKind::MSLD;
    const FILES: project_model::FileKind = project_model::FileKind::MapLimits;
    const NAMES: Names = Names::Same;
    const GAMES: &'static [ProjectType] = &[AC6];
    const READ_FAILED: &'static str = "MAP_Data_Failed_Read_MSLD";
    const WRITE_FAILED: &'static str = "MAP_Data_Failed_Write_MSLD";
    const SAVED: Option<&'static str> = Some("MAP_Data_Save_MSLD_PASS");

    fn node(_: &str, map: &str) -> String {
        format!("{map} (MSLD)")
    }

    fn objects(file: &Self::File) -> Vec<NewEntity> {
        let area = |area: &msld::Area| NewEntity {
            children: area.edges.iter().map(|edge| object(EntityKind::MapLimitEdge, edge)).collect(),
            ..object(EntityKind::MapLimitArea, area)
        };
        file.areas.iter().map(area).collect()
    }

    fn item(map: &OpenMap, object: u32) -> Option<Self::Item> {
        let mut area: msld::Area = held(map, object)?;
        area.edges = map.entity(object).ok()?.children().iter().filter_map(|edge| held(map, *edge)).collect();
        area.expand_bounds_to_edges(BOUNDS_TOLERANCE);
        Some(area)
    }

    fn fill(file: &mut Self::File, items: Vec<Self::Item>) {
        file.areas = items;
    }
}

/// Which part of a lightmap each part of the map has (`LightAtlasBank`).
pub(super) struct LightAtlases;

impl List for LightAtlases {
    type File = Btab;
    type Item = BtabEntry;

    const KIND: FileKind = FileKind::BTAB;
    const FILES: project_model::FileKind = project_model::FileKind::LightAtlases;
    const NAMES: Names = Names::Contains;
    const GAMES: &'static [ProjectType] = &[DS3, BB, DS2, DS2S];
    const READ_FAILED: &'static str = "MAP_Data_Failed_Read_BTAB";
    const WRITE_FAILED: &'static str = "MAP_Data_Failed_Write_BTAB";

    fn within(game: ProjectType) -> Option<Within> {
        in_lights(game, "atlasinfo.btab.dcx")
    }

    fn objects(file: &Self::File) -> Vec<NewEntity> {
        file.entries.iter().map(|entry| object(EntityKind::LightAtlas, entry)).collect()
    }

    fn item(map: &OpenMap, object: u32) -> Option<Self::Item> {
        held(map, object)
    }

    fn fill(file: &mut Self::File, items: Vec<Self::Item>) {
        file.entries = items;
    }
}

/// Points with the light around them, for characters (`LightProbeBank`).
pub(super) struct LightProbes;

impl List for LightProbes {
    type File = btpb::Btpb;
    type Item = btpb::Group;

    const KIND: FileKind = FileKind::BTPB;
    const FILES: project_model::FileKind = project_model::FileKind::LightProbes;
    const NAMES: Names = Names::Contains;
    const GAMES: &'static [ProjectType] = &[DS3, BB, DS2, DS2S];
    const READ_FAILED: &'static str = "MAP_Data_Failed_Read_BTPB";
    const WRITE_FAILED: &'static str = "MAP_Data_Failed_Write_BTPB";

    fn within(game: ProjectType) -> Option<Within> {
        in_lights(game, "pointcloud.btpb.dcx")
    }

    fn objects(file: &Self::File) -> Vec<NewEntity> {
        file.groups.iter().map(|group| object(EntityKind::LightProbeVolume, group)).collect()
    }

    fn item(map: &OpenMap, object: u32) -> Option<Self::Item> {
        held(map, object)
    }

    fn fill(file: &mut Self::File, items: Vec<Self::Item>) {
        file.groups = items;
    }
}

/// How Dark Souls II draws the models of a map (`AssetConfigurationBank`).
pub(super) struct AssetConfigurations;

impl List for AssetConfigurations {
    type File = acb::Acb;
    type Item = acb::Asset;

    const KIND: FileKind = FileKind::ACB;
    const FILES: project_model::FileKind = project_model::FileKind::MapPieces;
    const NAMES: Names = Names::Contains;
    const GAMES: &'static [ProjectType] = &[DS2, DS2S];
    const READ_FAILED: &'static str = "MAP_Data_Failed_Read_ACB";
    const WRITE_FAILED: &'static str = "MAP_Data_Failed_Write_ACB";

    fn within(_: ProjectType) -> Option<Within> {
        let (read_failed, write_failed) = ("MAP_Data_Failed_Read_MAPBND", "MAP_Data_Failed_Write_MAPBND");
        Some(Within::Split { end: ".acb", read_failed, write_failed })
    }

    fn objects(file: &Self::File) -> Vec<NewEntity> {
        file.assets.iter().map(|asset| object(EntityKind::AssetConfiguration, asset)).collect()
    }

    fn item(map: &OpenMap, object: u32) -> Option<Self::Item> {
        held(map, object)
    }

    fn fill(file: &mut Self::File, items: Vec<Self::Item>) {
        file.assets = items;
    }
}

/// Shows the entries of a kind of file, and saves them.
pub(super) struct ListBank<L>(PhantomData<L>);

impl<L> ListBank<L> {
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}
