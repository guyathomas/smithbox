use std::collections::HashSet;

use ed_param::bank::map_param_files;
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_settings::{Localization, Settings};

use super::{loading, LoadedGenerators};
use crate::actions::rows::params_of;
use crate::entities::Places;
use crate::session::{EntityData, FileKind, MapBank, MapSource, OpenMap, Publish, WithMsb};

/// Loads the rows with the map and saves them with its MSB.
pub(super) struct GeneratorBank;

impl MapBank for GeneratorBank {
    fn kind(&self) -> FileKind {
        FileKind::MSB
    }

    fn read(&self, _: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let has_rows = matches!(source.model.descriptor.project_type, ProjectType::DS2 | ProjectType::DS2S);
        // The params are in memory already
        Ok(has_rows.then(|| Box::new(loading::load) as Publish))
    }

    fn save_with_msb(&self, project: &Project, map: &OpenMap) -> Result<Option<WithMsb>> {
        if !LoadedGenerators::has(project, map.id()) {
            return Ok(None);
        }
        check_ids(project, map)?;
        let always = project.shared.get::<Settings>().map_editor.MapEditor_Allow_Unmodified_Save;
        let Some(files) = map_param_files(project, map.name(), always)? else { return Ok(None) };
        let (docs, paths) = (files.docs.clone(), files.paths.clone());
        Ok(Some(WithMsb { docs, paths, write: Box::new(move |to| files.write(to)) }))
    }

    fn unload(&self, project: &mut Project, map: DocId) {
        if let Ok(loaded) = project.parts.get_mut::<LoadedGenerators>() {
            loaded.0.remove(&map);
        }
    }
}

/// Refuses a map where two objects of a kind have the same ID, and says which in the log: the first of each kind, as the C#.
fn check_ids(project: &Project, map: &OpenMap) -> Result<()> {
    let words = project.shared.get::<Localization>();
    let places = Places::of(project, map);
    let (mut seen, mut refused) = (HashSet::new(), HashSet::new());
    for object in map.objects() {
        let entity = map.entity(*object)?;
        let kind = entity.kind();
        if params_of(kind).is_empty() || !matches!(entity.data(), EntityData::Rows { .. }) {
            continue;
        }
        let Some(id) = places.row_id(*object) else { continue };
        if !seen.insert((kind, id)) && refused.insert(kind) {
            let name = places.name(*object);
            tracing::error!("{}", words.format("MAP_Data_DS2_Generator_ID_Collision", &[&id, &&*name]));
        }
    }
    if refused.is_empty() {
        return Ok(());
    }
    Err(AppError::refused(words.format("MAP_Universe_DS2_Generator_Save_Failed", &[&map.name()])))
}
