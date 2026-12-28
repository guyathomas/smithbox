//! ParamPinGroups.cs saves three distinct pin shapes in sibling folders. In particular,
//! an empty object is valid for both rows and fields. The folder determines its type.

use indexmap::IndexMap;
use sb_contract::{AppError, Descriptor, Result};
use sb_project::project_model::names::is_safe_file_name;
use sb_project::vfs::VfsPath;
use sb_settings::settings::json::{self, Encoder};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Deserialize, TS)]
pub struct PinList {
    pub kind: PinKind,
}

#[derive(Clone, Copy, Deserialize, TS)]
pub enum PinKind {
    Params,
    Rows,
    Fields,
}

#[derive(Deserialize, TS)]
pub struct PinGroup {
    pub kind: PinKind,
    pub name: String,
}

#[derive(Serialize, TS)]
pub struct PinSection {
    param: Option<String>,
    pins: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct File<T> {
    name: String,
    pins: T,
}

#[derive(PartialEq, Serialize)]
#[serde(untagged)]
pub(super) enum Pins {
    Params(Vec<String>),
    Rows(IndexMap<String, Vec<i32>>),
    Fields(IndexMap<String, Vec<String>>),
}

impl PinKind {
    pub(super) fn directory(self) -> Result<VfsPath> {
        let folder = match self {
            Self::Params => "Params",
            Self::Rows => "Rows",
            Self::Fields => "Fields",
        };
        VfsPath::new(&format!("/.smithbox/Workflow/Pin Groups/{folder}"))
    }

    pub(super) fn current(self, descriptor: &Descriptor) -> Pins {
        match self {
            Self::Params => Pins::Params(descriptor.pinned_params.clone()),
            Self::Rows => Pins::Rows(descriptor.pinned_rows.clone()),
            Self::Fields => Pins::Fields(descriptor.pinned_fields.clone()),
        }
    }

    pub(super) fn read(self, bytes: &[u8]) -> Result<(String, Pins)> {
        let text = json::decode(bytes);
        Ok(match self {
            Self::Params => {
                let file: File<_> = json::from_str(&text)?;
                (file.name, Pins::Params(file.pins))
            }
            Self::Rows => {
                let file: File<_> = json::from_str(&text)?;
                (file.name, Pins::Rows(file.pins))
            }
            Self::Fields => {
                let file: File<_> = json::from_str(&text)?;
                (file.name, Pins::Fields(file.pins))
            }
        })
    }
}

impl PinGroup {
    pub(super) fn path(&self) -> Result<VfsPath> {
        if !is_safe_file_name(&self.name) {
            return Err(AppError::invalid("Choose a valid file name for the pin group"));
        }
        self.kind.directory()?.join(&format!("{}.json", self.name))
    }
}

impl Pins {
    pub(super) fn encode(&self, name: String) -> Result<String> {
        json::to_string(&File { name, pins: self }, Encoder::Default)
    }

    pub(super) fn set(self, descriptor: &mut Descriptor) {
        match self {
            Self::Params(pins) => descriptor.pinned_params = pins,
            Self::Rows(pins) => descriptor.pinned_rows = pins,
            Self::Fields(pins) => descriptor.pinned_fields = pins,
        }
    }

    pub(super) fn sections(self) -> Vec<PinSection> {
        match self {
            Self::Params(pins) => vec![PinSection { param: None, pins }],
            Self::Rows(rows) => rows
                .into_iter()
                .map(|(param, rows)| PinSection { param: Some(param), pins: rows.iter().map(i32::to_string).collect() })
                .collect(),
            Self::Fields(fields) => {
                fields.into_iter().map(|(param, pins)| PinSection { param: Some(param), pins }).collect()
            }
        }
    }
}
