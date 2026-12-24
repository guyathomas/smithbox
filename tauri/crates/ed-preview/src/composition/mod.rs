//! Characters that are put together from models, and faces. Package `core-composition` (tauri/docs/formats/core-composition.md).
//!
//! The model of `c0000` is only a skeleton. What is seen of a player or a human NPC is a body from the parts folder, with the
//! armor and weapons that params give it, and the parts of a face. [`Characters`] finds those models and makes a mesh of them,
//! [`Faces`] does the same for a row of a face param and shapes the head after its sliders. [`model_choices`] lists the models
//! that a project has.

mod appearance;
mod character;
mod face;
mod face_model;
mod facegen;
mod files;
mod mesh;
pub mod model_choices;
mod row;
mod weapon;

use std::sync::Arc;

use sb_contract::services::ProjectExtension;
use sb_contract::{Host, Project, Registry, Result};

pub use appearance::{Appearance, CharacterPart, Hand, Loadout, Masks, Outfit, Sex, Slot, MASK_COUNT};
pub use character::{is_appearance_property, is_composite, Characters, COMPOSITE_MODEL};
pub use face::{is_head, is_part_field, FacePart, FacePartChoice, Faces, BUNDLE_HEAD, SHARED_HEAD};
pub use face_model::{
    byte_to_coefficient, coefficient_to_byte, parse_field, slider_id, stores_modes, ByteFit, FaceField, Overrides,
    MODE_COUNT,
};
pub use facegen::{FaceGenFiles, Image, Slider, SliderTable};
pub use files::CharacterFiles;
pub use mesh::{AnimatedPart, CharacterMesh, PartModel, PartSource};
pub use row::FieldRow;
pub use weapon::{Attachment, WeaponLocation};

pub fn register(r: &mut Registry) {
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
}

/// Gives each project its [`CharacterFiles`].
struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, _host: &Arc<Host>, project: &mut Project) -> Result<()> {
        project.parts.insert(CharacterFiles::default());
        Ok(())
    }
}
