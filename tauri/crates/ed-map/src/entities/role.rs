use sb_contract::Result;
use sb_maps::read::MapEntry;
use sb_msb::ParamId;
use serde::Serialize;
use ts_rs::TS;

use crate::session::{Entity, OpenMap};

/// What a part, region or event is, by one name for all games (`EntityHelper`). An object of the older games is an
/// asset here. Those that the editor treats like any other have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
pub enum Role {
    MapPiece,
    Asset,
    /// Not there in the game, unless a cutscene uses it.
    DummyAsset,
    /// The Duskbloods: it places the parts of an MSB of its own.
    PrefabAsset,
    Enemy,
    DummyEnemy,
    Player,
    Collision,
    /// It loads another map when a player stands on it.
    ConnectCollision,
    /// A part of the games before Dark Souls III. Those of newer games are not in the MSB.
    Navmesh,
    Treasure,
    /// Something to use, such as a door.
    ObjAct,
    PatrolInfo,
    /// Someone who rides on someone else.
    Mount,
    /// A region where another map begins.
    Connection,
}

impl Role {
    pub fn of(entry: &dyn MapEntry) -> Option<Self> {
        Some(match (entry.param(), entry.kind().name) {
            (ParamId::Parts, "MapPiece") => Self::MapPiece,
            (ParamId::Parts, "Object" | "Asset") => Self::Asset,
            (ParamId::Parts, "DummyObject" | "DummyAsset") => Self::DummyAsset,
            (ParamId::Parts, "PrefabAsset") => Self::PrefabAsset,
            (ParamId::Parts, "Enemy") => Self::Enemy,
            (ParamId::Parts, "DummyEnemy") => Self::DummyEnemy,
            (ParamId::Parts, "Player") => Self::Player,
            (ParamId::Parts, "Collision") => Self::Collision,
            (ParamId::Parts, "ConnectCollision") => Self::ConnectCollision,
            (ParamId::Parts, "Navmesh") => Self::Navmesh,
            (ParamId::Events, "Treasure") => Self::Treasure,
            (ParamId::Events, "ObjAct") => Self::ObjAct,
            (ParamId::Events, "PatrolInfo") => Self::PatrolInfo,
            (ParamId::Events, "Mount" | "Riding") => Self::Mount,
            (ParamId::Regions, "Connection" | "MapConnection") => Self::Connection,
            _ => return None,
        })
    }

    /// An enemy that is there, or one that isn't.
    pub fn is_character(self) -> bool {
        matches!(self, Self::Enemy | Self::DummyEnemy)
    }
}

impl Entity {
    /// `None` for what is not a part, region or event as well.
    pub fn role(&self) -> Option<Role> {
        self.entry().and_then(Role::of)
    }
}

impl OpenMap {
    /// What the lists call the type of an object: the last part of its C# name, such as `Enemy`, or its kind when it
    /// has no fields.
    pub fn type_name(&self, id: u32) -> Result<String> {
        let kind = self.entity(id)?.kind();
        let Some(object) = self.fields(id) else { return Ok(format!("{kind:?}")) };
        let name = &object.object_type().name;
        Ok(name.rsplit(['+', '.']).next().unwrap_or(name).to_owned())
    }
}
