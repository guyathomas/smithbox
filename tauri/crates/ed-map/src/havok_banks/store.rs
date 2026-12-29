use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{DocId, Part, Project, Result};
use sb_havok::HavokDocument;
use sb_project::project_model::{MapCollision, ProjectModel};
use sb_settings::Settings;

use super::files::{Archive, HavokFile, Layer};
use crate::session::{FileKind, MapSession};

/// The collision and nav mesh files of the open maps (`HavokCollisionBank`, `HavokNavmeshBank`).
///
/// `kind` is [`FileKind::Collision`] or [`FileKind::Navmesh`]. Names are found whatever their case.
#[derive(Debug, Default)]
pub struct HavokFiles {
    pub(super) archives: HashMap<DocId, Archive>,
    pub(super) nav_data: HashMap<(DocId, FileKind), crate::companion::SavedBytes>,
}

impl Part for HavokFiles {}

impl HavokFiles {
    /// The files that a map has of a kind, by layer, and in the order of their binder. Those of the map that weren't read
    /// are among them.
    pub fn of(&self, map: DocId, kind: FileKind) -> impl Iterator<Item = &HavokFile> {
        self.archives(map, kind).into_iter().flat_map(|(_, archive)| archive.there())
    }

    /// Removed files still exist on disk until the map is saved. Viewports must not reload them.
    pub fn removed_names(&self, map: DocId, kind: FileKind) -> impl Iterator<Item = &str> {
        self.archives(map, kind)
            .into_iter()
            .flat_map(|(_, archive)| archive.files.iter())
            .filter(|file| !file.is_there())
            .map(HavokFile::name)
    }

    pub fn find(&self, map: DocId, kind: FileKind, name: &str) -> Option<&HavokFile> {
        self.of(map, kind).find(|file| file.is_named(name))
    }

    /// `None` when the map has no such file, or it wasn't read or can't be.
    pub fn document(&self, map: DocId, kind: FileKind, name: &str) -> Option<&Arc<HavokDocument>> {
        self.find(map, kind, name)?.document()
    }

    /// Whether a map has collision of a layer, or a binder that new collision of it can go into (`HasCollisionBinder`).
    pub fn has_layer(&self, map: DocId, layer: Layer) -> bool {
        self.archives(map, FileKind::Collision).into_iter().any(|(_, archive)| match archive.layer {
            Some(own) => own == layer,
            None => archive.there().any(|file| Layer::of(file.name()) == Some(layer)),
        })
    }

    pub(super) fn archives(&self, map: DocId, kind: FileKind) -> Vec<(DocId, &Archive)> {
        let archives = self.archives.iter().filter(|(_, archive)| archive.map == map && archive.kind == kind);
        let mut archives: Vec<_> = archives.map(|(doc, archive)| (*doc, archive)).collect();
        archives.sort_by_key(|(doc, archive)| (archive.layer, doc.0));
        archives
    }
}

/// The layers that are shown for each collision, of those that the game has, and never none: a part would be out of reach
/// then (`GetVisibleCollisionTypes`). The first is for what can only show one, such as the collision of objects.
pub fn visible_layers(project: &Project) -> Result<Vec<Layer>> {
    let has_fall_protection = project.parts.get::<ProjectModel>()?.profile.map_collision == MapCollision::LayeredHkxBhd;
    let settings = project.shared.get::<Settings>();
    let shown = [
        (Layer::Low, settings.map_editor.MapEditor_Display_Low_Collision),
        (Layer::High, settings.map_editor.MapEditor_Display_High_Collision),
        (Layer::FallProtection, has_fall_protection && settings.map_editor.MapEditor_Display_FallProtection_Collision),
    ];
    let mut layers: Vec<_> = shown.into_iter().filter(|(_, is_shown)| *is_shown).map(|(layer, _)| layer).collect();
    if layers.is_empty() {
        layers.push(Layer::Low);
    }
    Ok(layers)
}

/// The view that a map is in.
pub(super) fn view_of(project: &Project, map: DocId) -> Result<u32> {
    Ok(project.parts.get::<MapSession>()?.map(map)?.view())
}
