use sb_maps::read::MapEntry;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::edit::entity_kind;

/// What an object of a map is (`MsbEntityType`). The names are in links and settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum EntityKind {
    MapRoot,
    /// A node that groups objects: the map offset, and one for each file beside the MSB.
    Editor,
    Part,
    Region,
    Event,
    Models,
    Routes,
    Layers,
    Light,
    PartPose,
    DS2Generator,
    DS2GeneratorRegist,
    DS2Event,
    DS2EventLocation,
    DS2ObjectInstance,
    AutoInvadePoint,
    LightAtlas,
    LightProbeVolume,
    Navmesh,
    AssetConfiguration,
    MultiPlayerWall,
    MapLimitArea,
    MapLimitEdge,
    FogVolume,
}

impl EntityKind {
    /// What an entry of the MSB is as an object. `None` for one of a list that isn't shown as objects.
    pub fn of(entry: &dyn MapEntry) -> Option<Self> {
        entity_kind(entry.param())
    }

    /// Whether it is in the MSB, or in the params that Dark Souls II saves with it.
    pub fn is_msb(self) -> bool {
        matches!(
            self,
            Self::Part
                | Self::Region
                | Self::Event
                | Self::Models
                | Self::Routes
                | Self::Layers
                | Self::PartPose
                | Self::DS2Generator
                | Self::DS2GeneratorRegist
                | Self::DS2Event
                | Self::DS2EventLocation
                | Self::DS2ObjectInstance
        )
    }

    /// Whether it is placed somewhere (`MsbEntity.HasTransform`). The others hand on where their parents are.
    pub fn has_transform(self) -> bool {
        !matches!(self, Self::Event | Self::Models | Self::DS2GeneratorRegist | Self::DS2Event | Self::MapLimitArea)
    }
}

/// The files of a map (`MapFileType`), in the order they are saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[allow(clippy::upper_case_acronyms)]
pub enum FileKind {
    BTL,
    AIP,
    MPW,
    FVB,
    MSLD,
    BTAB,
    BTPB,
    ACB,
    NVA,
    NVVA,
    Collision,
    Navmesh,
    NVC,
    MFR,
    Wall,
    Edge,
    MSB,
}

#[cfg(test)]
mod tests {
    use sb_msb::{ds3, Entry};

    use super::*;

    #[test]
    fn an_entry_is_an_object_of_its_list() {
        let entries: [(&dyn MapEntry, _); 4] = [
            (&ds3::parts::Part::new_of(0), Some(EntityKind::Part)),
            (&ds3::regions::Region::new_of(0), Some(EntityKind::Region)),
            (&ds3::events::Event::new_of(0), Some(EntityKind::Event)),
            (&ds3::parts_poses::PartsPose::new_of(0), Some(EntityKind::PartPose)),
        ];
        for (entry, kind) in entries {
            assert_eq!(EntityKind::of(entry), kind);
        }
    }
}
