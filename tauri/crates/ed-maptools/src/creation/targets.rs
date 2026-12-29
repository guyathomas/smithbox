//! CreateAction.GetCreateTargets. File entries must stay under the chosen
//! companion node, including when several files have the same type.
use super::*;
use ed_map::{
    generators::{create_rows, LoadedGenerators},
    session::FileKind,
};
use sb_mapfiles::{
    acb::{Asset, AssetKind},
    aip::AutoInvadePoint,
    btpb::Group,
    fvb::Volume,
    mpw::Panel,
    msld::{Area, Edge},
};
use sb_maps::read::MapFile;
use sb_msb::Entry;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) struct Destination {
    kind: EntityKind,
    class: String,
    parent: Option<u32>,
    file: Option<String>,
}

#[derive(Deserialize, TS)]
pub(super) struct BlankRequest {
    target: CreationTarget,
    destination: Destination,
}

pub(super) fn list(p: &Project, target: CreationTarget) -> Result<Vec<Destination>> {
    use EntityKind::*;
    let map = target.check(p)?;
    let mut choices = Vec::new();
    for kind in [Part, Region, Event] {
        for class in actions::classes(map, kind) {
            choices.push(Destination { kind, class: class.into(), parent: None, file: None });
        }
    }
    for file in map.files() {
        let Some(parent) = file.node else { continue };
        let (kind, classes): (_, &[&str]) = match file.kind {
            FileKind::BTL => (Light, &["Light"]),
            FileKind::AIP => (AutoInvadePoint, &["AutoInvadePointInstance"]),
            FileKind::MPW => (MultiPlayerWall, &["Panel"]),
            FileKind::FVB => (FogVolume, &["Volume"]),
            FileKind::MSLD => (MapLimitArea, &["Area"]),
            FileKind::BTAB => (LightAtlas, &["Entry"]),
            FileKind::BTPB => (LightProbeVolume, &["Group"]),
            FileKind::ACB => (AssetConfiguration, &["General", "GITexture", "Model", "Motion", "PWV", "Texture"]),
            _ => continue,
        };
        for class in classes {
            choices.push(Destination {
                kind,
                class: (*class).into(),
                parent: Some(parent),
                file: Some(file.path.relative().into()),
            });
        }
    }
    for (id, _) in map.of_kind(MapLimitArea) {
        choices.push(Destination {
            kind: MapLimitEdge,
            class: "Edge".into(),
            parent: Some(id),
            file: Some(map.name_of(id).into_owned()),
        });
    }
    let pose = match map.rest().as_ref() {
        MapFile::DS2(_) => Some("PartPose"),
        MapFile::DS3(_) => Some("PartsPose"),
        _ => None,
    };
    if let Some(class) = pose {
        choices.push(Destination { kind: PartPose, class: class.into(), parent: Some(map.root()), file: None });
    }
    if LoadedGenerators::has(p, target.map) {
        for (kind, class) in [
            (DS2Generator, "Generator"),
            (DS2GeneratorRegist, "Generator Regist"),
            (DS2Event, "Event"),
            (DS2EventLocation, "Event Location"),
            (DS2ObjectInstance, "Object Instance"),
        ] {
            choices.push(Destination { kind, class: class.into(), parent: None, file: None });
        }
    }
    Ok(choices)
}

fn asset(class: &str) -> Result<Asset> {
    let kind = match class {
        "PWV" => AssetKind::Pwv,
        "General" => AssetKind::General,
        "Model" => AssetKind::Model(Box::default()),
        "Texture" => AssetKind::Texture,
        "GITexture" => AssetKind::GiTexture { unk10: 0 },
        "Motion" => AssetKind::Motion,
        _ => return Err(stale()),
    };
    Ok(Asset { absolute_path: String::new(), relative_path: String::new(), kind })
}

fn entry(map: &OpenMap, dest: &Destination) -> Result<NewEntity> {
    let kind = dest.kind;
    let data = match kind {
        EntityKind::Part | EntityKind::Region | EntityKind::Event => {
            return actions::new_object(map, kind, &dest.class)
        }
        EntityKind::Light => EntityData::object(sb_assets::Light::default()),
        EntityKind::AutoInvadePoint => EntityData::object(AutoInvadePoint::default()),
        EntityKind::MultiPlayerWall => EntityData::object(Panel::default()),
        EntityKind::FogVolume => EntityData::object(Volume::default()),
        EntityKind::MapLimitArea => EntityData::object(Area::default()),
        EntityKind::MapLimitEdge => EntityData::object(Edge::default()),
        EntityKind::LightAtlas => EntityData::object(sb_assets::BtabEntry::default()),
        EntityKind::LightProbeVolume => EntityData::object(Group::default()),
        EntityKind::AssetConfiguration => EntityData::object(asset(&dest.class)?),
        EntityKind::PartPose => match map.rest().as_ref() {
            MapFile::DS2(_) => EntityData::entry(sb_msb::ds2::part_poses::PartPose::new_of(0)),
            MapFile::DS3(_) => EntityData::entry(sb_msb::ds3::parts_poses::PartsPose::new_of(0)),
            _ => return Err(stale()),
        },
        _ => return Err(stale()),
    };
    Ok(NewEntity { kind, data, children: Vec::new() })
}

pub(super) fn create(p: &mut Project, req: BlankRequest) -> Result<u32> {
    use EntityKind::*;
    p.take_back()?;
    let BlankRequest { target, destination: dest } = req;
    if !list(p, target)?.contains(&dest) {
        return Err(stale());
    }
    let map = target.check(p)?;
    let at = dest.kind.has_transform().then(|| target.origin(p)).transpose()?;
    let added = match dest.kind {
        DS2Generator | DS2GeneratorRegist | DS2Event | DS2EventLocation | DS2ObjectInstance => {
            create_rows(p, target.map, dest.kind, at)?
        }
        _ => actions::create(p, target.map, entry(map, &dest)?, Vec::new(), dest.parent, at)?.ok_or_else(stale)?,
    };
    let id = *added.objects.first().ok_or_else(stale)?;
    added.step.run(p)?;
    Ok(id)
}
