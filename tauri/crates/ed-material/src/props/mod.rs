//! The properties of a material for the grid of `core-props` (`MaterialProperties.cs`, `MaterialPropertyInput.cs`).
//!
//! There are two sources, as the C# program has two windows: [`PARAMETERS`] has everything but the samplers or textures,
//! which [`TEXTURES`] has. The one object of a target is the id of a material file. With a view in the target only what its
//! search finds is shown. Groups and lists start open.
//!
//! What the page draws itself comes as a `Custom` decoration:
//!
//! - `material-entry`, at each param, sampler or texture, for its menu: [`EntryMark`];
//! - `material-uses`, at an entry that the shader is known to use, or that the renderer reads: [`EntryUses`];
//! - `material-fix-key`, at a key that doesn't fit its text: `material/entry/fix-key` with the path of the row corrects it;
//! - `material-texture`, at a path: the name of its texture, for `material/textures/find` and `material/textures/preview`;
//! - `material-type`: the C# name of the type, with the setting for a type column.

mod edit;
mod meta;
mod rows;
mod search;

use std::sync::Arc;

use sb_contract::{
    Action, AppError, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result, Target,
};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{MaterialBank, VanillaMaterials};
use crate::edit::MaterialViews;
use crate::material::ShaderInfo;

pub use meta::MaterialMeta;
pub use rows::{is_color, EntryMark, EntryUses};

/// The fields of the material itself and its params.
pub const PARAMETERS: &str = "material/parameters";
/// The samplers of a MATBIN, the textures of an MTD.
pub const TEXTURES: &str = "material/textures";

/// Which part of a material a property grid shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PropertySection {
    Parameters,
    Textures,
}

impl PropertySection {
    pub const ALL: [Self; 2] = [Self::Parameters, Self::Textures];
}

/// There are no commands: those are the `props/...` of `core-props`.
pub fn register(r: &mut Registry) {
    r.provider(PARAMETERS, Arc::new(MaterialProperties(PropertySection::Parameters)));
    r.provider(TEXTURES, Arc::new(MaterialProperties(PropertySection::Textures)));
}

/// For [`PARAMETERS`] and [`TEXTURES`].
struct MaterialProperties(PropertySection);

/// C# edits one material at a time.
fn file_of(target: &Target) -> Result<u32> {
    match target.objects[..] {
        [file] => Ok(file),
        _ => Err(AppError::invalid("One material is shown at a time")),
    }
}

impl PropertyProvider for MaterialProperties {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let bank = project.parts.get::<MaterialBank>()?;
        let (binder, file, material) = bank.material(file_of(target)?)?;
        // The view can have been closed
        let views = project.parts.get::<MaterialViews>()?;
        let view = target.view.and_then(|view| views.get(view).ok());
        Ok(rows::Grid {
            words: &project.shared.get::<Localization>(),
            settings: &project.shared.get::<Settings>().material_editor,
            meta: project.parts.get::<MaterialMeta>()?,
            material,
            shader: ShaderInfo::of(material, bank.shaders()),
            vanilla: project.parts.get::<VanillaMaterials>()?.modified(binder, file).map(|material| &**material),
            search: search::Search::new(view.map(|view| view.search(self.0))),
            closed: open.iter().map(String::as_str).collect(),
            rows: Vec::new(),
        }
        .rows(self.0))
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let action = edit::action(project, file_of(target)?, edit)?;
        Ok(action.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![project.parts.get::<MaterialBank>()?.material(file_of(target)?)?.0.doc])
    }
}
