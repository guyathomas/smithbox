//! The local coordinates, issue list and WireVariationParam lookup are
//! shared by Sekiro object files and map files.
use ed_param::bank::ParamBanks;
use sb_contract::{AppError, Project, Result};
use sb_io::Vector3;
use sb_mapfiles::{
    edge::{Edge, EdgeEntry, EdgeType},
    edge_edit,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, TS)]
enum Kind {
    Grapple,
    Hang,
    Hug,
}

#[derive(Serialize, Deserialize, TS)]
pub struct Row {
    kind: Kind,
    a: [f32; 3],
    b: [f32; 3],
    pull: [f32; 3],
    pull_flag: f32,
    group: i32,
    variation: u8,
    unknown: u8,
}

pub fn xyz(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}
pub fn vector([x, y, z]: [f32; 3]) -> Result<Vector3> {
    if ![x, y, z].iter().all(|v| v.is_finite()) {
        return Err(AppError::invalid("Non-finite position"));
    }
    Ok(Vector3::new(x, y, z))
}

pub(super) fn changed_name(p: &Project, old: &EdgeEntry, new: &EdgeEntry) -> String {
    let grapple = old.r#type == EdgeType::Grapple;
    let key = match () {
        _ if old.r#type != new.r#type => "Type",
        _ if old.v1 != new.v1 => {
            if grapple {
                "Grapple_Start"
            } else {
                "Start"
            }
        }
        _ if old.v2 != new.v2 => {
            if grapple {
                "Grapple_End"
            } else {
                "End"
            }
        }
        _ if old.v3 != new.v3 => "Pull",
        _ if old.unk2c != new.unk2c => "HasPull",
        _ if old.unk30 != new.unk30 => {
            if grapple {
                "Group"
            } else {
                "Chain"
            }
        }
        _ if old.variation_id != new.variation_id => "Variation",
        _ => "Unk36",
    };
    crate::model_core::text(p, &format!("MAP_EdgeEditor_Field_{key}"), &[])
}

impl From<&EdgeEntry> for Row {
    fn from(e: &EdgeEntry) -> Self {
        let kind = match e.r#type {
            EdgeType::Grapple => Kind::Grapple,
            EdgeType::Hang => Kind::Hang,
            EdgeType::Hug => Kind::Hug,
        };
        Self {
            kind,
            a: xyz(e.v1),
            b: xyz(e.v2),
            pull: xyz(e.v3),
            pull_flag: e.unk2c,
            group: e.unk30,
            variation: e.variation_id,
            unknown: e.unk36,
        }
    }
}
impl Row {
    pub fn into_entry(self) -> Result<EdgeEntry> {
        let r#type = match self.kind {
            Kind::Grapple => EdgeType::Grapple,
            Kind::Hang => EdgeType::Hang,
            Kind::Hug => EdgeType::Hug,
        };
        if !self.pull_flag.is_finite() {
            return Err(AppError::invalid("Non-finite pull flag"));
        }
        Ok(EdgeEntry {
            r#type,
            v1: vector(self.a)?,
            v2: vector(self.b)?,
            v3: vector(self.pull)?,
            unk2c: self.pull_flag,
            unk30: self.group,
            variation_id: self.variation,
            unk36: self.unknown,
        })
    }
}

#[derive(Serialize, TS)]
pub struct Problem {
    kind: String,
    entry: usize,
    detail: i32,
}

pub fn problems(file: Option<&Edge>) -> Vec<Problem> {
    file.map(edge_edit::check)
        .unwrap_or_default()
        .iter()
        .map(|issue| Problem { kind: format!("{:?}", issue.kind), entry: issue.entry, detail: issue.detail })
        .collect()
}

/// Whether the parameter is available, and the selected grapple's row.
pub fn wire(p: &Project, entry: Option<&EdgeEntry>) -> (bool, Option<String>) {
    let table = p.parts.get::<ParamBanks>().ok().and_then(|b| b.primary.get("WireVariationParam"));
    let name = entry
        .filter(|e| e.r#type == EdgeType::Grapple)
        .and_then(|e| table?.param().rows().iter().find(|r| r.id == i32::from(e.variation_id)))
        .map(|r| r.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| r.id.to_string()));
    (table.is_some(), name)
}
