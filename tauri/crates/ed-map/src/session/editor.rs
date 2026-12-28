use sb_contract::list::SelectMode;
use sb_contract::{
    Availability, Descriptor, Editor, HistoryId, Project, Result, SaveReport, SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::Edit;
use sb_maps::meta::MapData;
use sb_project::project_model;
use sb_settings::Localization;

use super::loading::MapLoads;
use super::navigate::navigate;
use super::selection::select;
use super::unloading::unload_map;
use super::{history, saving, MapSession, MapViews, OpenMap, EDITOR};
use crate::break_data::BreakTemplates;
use crate::check_search::VanillaMaps;
use crate::generators::LoadedGenerators;
use crate::havok_banks::HavokFiles;
use crate::page::{Lists, Stored};
use crate::placement_rules::PlacementRules;

/// The Map Editor as the host knows it (`MapEditorScreen`).
pub(super) struct MapEditor;

impl Editor for MapEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    /// The maps are loaded when the user opens them.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        // The property grid, query tools and community lists all need the same metadata.
        // Load the files outside the project lock, before any view can query its fields.
        let needed = cx.read(|project| {
            if project.parts.get::<MapData>().is_ok() {
                return Ok(None);
            }
            let model = project.parts.get::<project_model::ProjectModel>()?;
            Ok(Some((model.descriptor.project_type, model.files.clone())))
        })?;
        let data = needed.map(|(game, files)| {
            let (data, warnings) = MapData::load(game, &files, &sb_core::app_host::text(cx.shared()));
            for warning in warnings {
                tracing::warn!("{}", warning.message);
            }
            data
        });
        cx.edit(|project| {
            self.unload(project);
            if let Some(data) = data {
                project.parts.insert(data);
            }
            project.parts.insert(MapSession::default());
            project.parts.insert(MapViews::default());
            project.parts.insert(MapLoads::new(cx.host()));
            project.parts.insert(PlacementRules::default());
            project.parts.insert(VanillaMaps::default());
            project.parts.insert(HavokFiles::default());
            project.parts.insert(LoadedGenerators::default());
            project.parts.insert(BreakTemplates::default());
            project.parts.insert(Lists::default());
            project.parts.insert(Stored::load(project));
            Ok(())
        })
    }

    fn unload(&self, project: &mut Project) {
        for tool in project.shared.services::<dyn super::ToolFiles>() {
            if let Err(error) = tool.close(project) {
                tracing::error!("Closing map tool files failed: {error}");
            }
        }
        // Without it a load that is running shows nothing
        project.parts.remove::<MapLoads>();
        let maps = project.parts.get::<MapSession>().map(|session| session.maps().iter().map(OpenMap::id).collect());
        for map in maps.unwrap_or_else(|_| Vec::new()) {
            if let Err(error) = unload_map(project, map) {
                tracing::error!("A map wasn't closed: {error}");
            }
        }
        let views = project.parts.remove::<MapViews>();
        for (view, _) in views.iter().flat_map(MapViews::open_views) {
            if let Err(error) = project.forget(history(view)) {
                tracing::error!("The history of a view wasn't dropped: {error}");
            }
        }
        project.parts.remove::<MapSession>();
        project.parts.remove::<PlacementRules>();
        project.parts.remove::<VanillaMaps>();
        project.parts.remove::<HavokFiles>();
        project.parts.remove::<LoadedGenerators>();
        project.parts.remove::<BreakTemplates>();
        project.parts.remove::<Lists>();
        project.parts.remove::<Stored>();
        project.parts.remove::<super::ViewData>();
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let unsaved = project.documents().unsaved(EDITOR);
        unsaved
            .map(|(doc, key)| UnsavedFile { editor: EDITOR.to_owned(), name: key.name().to_owned(), doc: Some(doc) })
            .collect()
    }

    fn save(&self, cx: &TaskContext, _: SaveScope) -> Result<SaveReport> {
        saving::save(cx)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let docs: Vec<_> = project.documents().of(EDITOR).map(|(doc, _)| doc).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        // The view can have been closed since
        let _ = select(project, view, objects, SelectMode::Replace);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        navigate(project, command)
    }

    /// A load that is running, of any view, stops every edit, as in the C#. A save doesn't: it has its own copy.
    fn refuse(&self, project: &Project, _: HistoryId) -> Option<String> {
        let loads = project.parts.get::<MapLoads>().ok()?;
        let is_loading = !loads.running(&project.shared).is_empty();
        is_loading.then(|| project.shared.get::<Localization>().get("MAP_Universe_Log_Edit_While_Loading").to_owned())
    }
}
