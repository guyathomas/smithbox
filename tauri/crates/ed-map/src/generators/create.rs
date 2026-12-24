use sb_contract::{AppError, DocId, Project, Result};
use sb_io::Vector3;

use super::LoadedGenerators;
use crate::actions::{add_rows, Added};
use crate::session::{EntityKind, MapSession};

/// Adds an object with new rows (`CreateDS2Row`): the next free ID, and zeros in every field. A generator gets a row and a
/// location. What has a place goes to the point `at` in the world, if there is one.
pub fn create_rows(project: &Project, map: DocId, kind: EntityKind, at: Option<Vector3>) -> Result<Added> {
    use EntityKind::{DS2Event, DS2EventLocation, DS2Generator, DS2GeneratorRegist, DS2ObjectInstance};
    if !matches!(kind, DS2Generator | DS2GeneratorRegist | DS2Event | DS2EventLocation | DS2ObjectInstance) {
        return Err(AppError::invalid(format!("A map has no params for objects of the kind {kind:?}")));
    }
    LoadedGenerators::check(project, project.parts.get::<MapSession>()?.map(map)?)?;
    add_rows(project, map, kind, at)
}
