use crate::session::{EntityData, EntityKind, FileKind, NewEntity, OpenMap};
use sb_assets::Btab;
use sb_containers::{read_file_with, DcxType, ReadOptions};
use sb_contract::{AppError, Result};
use sb_io::SoulsFile;
use sb_mapfiles::{msld::Area, Acb, Aip, Btpb, Fvb, Mpw, Msld};
use sb_maps::read::MapObject;

pub(super) enum Document {
    Points(Aip),
    Panels(Mpw),
    Areas(Msld),
    Assets(Acb),
    Atlas(Btab),
    Probes(Btpb),
    Fog(Fvb),
}

fn read<T: SoulsFile>(
    bytes: &[u8],
    options: &ReadOptions,
    document: impl FnOnce(T) -> Document,
) -> Result<(Document, DcxType)> {
    let (file, compression) = read_file_with(bytes, options)?;
    Ok((document(file), compression))
}

fn objects<T: MapObject>(items: Vec<T>, kind: EntityKind) -> Vec<NewEntity> {
    items.into_iter().map(|item| NewEntity { kind, data: EntityData::object(item), children: Vec::new() }).collect()
}

impl Document {
    pub fn read(kind: FileKind, bytes: &[u8], options: &ReadOptions) -> Result<(Self, DcxType)> {
        match kind {
            FileKind::AIP => read(bytes, options, Self::Points),
            FileKind::MPW => read(bytes, options, Self::Panels),
            FileKind::MSLD => read(bytes, options, Self::Areas),
            FileKind::ACB => read(bytes, options, Self::Assets),
            FileKind::BTAB => read(bytes, options, Self::Atlas),
            FileKind::BTPB => read(bytes, options, Self::Probes),
            FileKind::FVB => read(bytes, options, Self::Fog),
            _ => Err(AppError::internal("Unexpected companion file kind")),
        }
    }

    pub fn bytes(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Points(file) => file.to_bytes()?,
            Self::Panels(file) => file.to_bytes()?,
            Self::Areas(file) => file.to_bytes()?,
            Self::Assets(file) => file.to_bytes()?,
            Self::Atlas(file) => file.to_bytes()?,
            Self::Probes(file) => file.to_bytes()?,
            Self::Fog(file) => file.to_bytes()?,
        })
    }

    pub fn objects(self) -> Vec<NewEntity> {
        use EntityKind::*;
        match self {
            Self::Points(file) => objects(file.points, AutoInvadePoint),
            Self::Panels(file) => objects(file.panels, MultiPlayerWall),
            Self::Assets(file) => objects(file.assets, AssetConfiguration),
            Self::Atlas(file) => objects(file.entries, LightAtlas),
            Self::Probes(file) => objects(file.groups, LightProbeVolume),
            Self::Fog(file) => objects(file.volumes, FogVolume),
            Self::Areas(file) => file
                .areas
                .into_iter()
                .map(|area| {
                    let children = objects(area.edges.clone(), MapLimitEdge);
                    NewEntity { kind: MapLimitArea, data: EntityData::object(area), children }
                })
                .collect(),
        }
    }

    pub fn replace(&mut self, items: Items) -> Result<()> {
        match self {
            Self::Points(file) => file.points = items.values()?,
            Self::Panels(file) => file.panels = items.values()?,
            Self::Assets(file) => file.assets = items.values()?,
            Self::Atlas(file) => file.entries = items.values()?,
            Self::Probes(file) => file.groups = items.values()?,
            Self::Fog(file) => {
                file.volumes = items.values()?;
                if file.version < 2
                    && file.volumes.iter().any(|v| v.color_map_name.is_some() || v.texture_name3.is_some())
                {
                    return Err(AppError::invalid("Version 1 fog volumes only store the height map texture"));
                }
            }
            Self::Areas(file) => {
                file.areas.clear();
                for (data, children) in items.0 {
                    let mut area: Area = value(data)?;
                    area.edges = children.values()?;
                    area.expand_bounds_to_edges(0.01);
                    file.areas.push(area)
                }
            }
        }
        Ok(())
    }
}

/// Capture shared pointers under the map lock. Cloning large property lists happens on the save thread.
pub(super) struct Items(Vec<(EntityData, Items)>);

fn value<T: MapObject + Clone>(data: EntityData) -> Result<T> {
    data.downcast_ref::<T>().cloned().ok_or_else(|| AppError::invalid("Wrong object type under a map file"))
}

impl Items {
    pub fn of(map: &OpenMap, node: u32) -> Result<Self> {
        let mut items = Vec::new();
        for &id in map.entity(node)?.children() {
            let entity = map.entity(id)?;
            let nested = if entity.kind() == EntityKind::MapLimitArea {
                let mut edges = Vec::new();
                for &edge in entity.children() {
                    let e = map.entity(edge)?;
                    if !e.children().is_empty() {
                        return Err(AppError::invalid("A mission boundary edge cannot own another object"));
                    }
                    edges.push((e.data().clone(), Self(Vec::new())));
                }
                Self(edges)
            } else {
                Self(Vec::new())
            };
            items.push((entity.data().clone(), nested));
        }
        Ok(Self(items))
    }
    fn values<T: MapObject + Clone>(self) -> Result<Vec<T>> {
        self.0.into_iter().map(|(item, _)| value(item)).collect()
    }
}
