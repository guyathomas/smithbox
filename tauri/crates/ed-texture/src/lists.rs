//! The lists of the page: the containers by category, the TPFs of the container that a view shows, and the textures of its TPF
//! (`TexContainerList.cs`, `TexInternalFileList.cs`, `TexTextureFileList.cs`). What a list searches is among its arguments.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, ListSource, Part, Project, ProjectType, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, FileKind, ProjectModel, TextureOwner};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use sb_texture::CHOICES;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use crate::bank::{Container, ContainerFile, TextureBank, VanillaTextures};
use crate::edit::{TextureView, TextureViews};

pub fn register(r: &mut Registry) {
    r.list("texture/files", Arc::new(Files));
    r.list("texture/tpfs", Arc::new(Tpfs));
    r.list("texture/textures", Arc::new(Textures));
    r.query("texture/files/categories", |project, (): ()| Ok(categories(game_of(project)?).to_vec()));
    // Goes up when it became known how a file compares with the game's, for which there is no event
    r.query("texture/files/status-version", |project, (): ()| {
        Ok(project.parts.get::<ProjectModel>()?.files.status_version())
    });
    r.query("texture/import/formats", |_, (): ()| {
        Ok(CHOICES.iter().map(|(format, label)| ImportFormat { format: format.0, label }).collect::<Vec<_>>())
    });
}

/// A format that images can be imported as.
#[derive(Debug, Clone, Copy, Serialize, TS)]
pub struct ImportFormat {
    /// For the setting `TextureViewerImport_Format`.
    pub format: u32,
    pub label: &'static str,
}

/// The tabs over the list of containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "TextureCategory")]
pub enum Category {
    Characters,
    Objects,
    Assets,
    Parts,
    Map,
    Other,
    Menu,
    Particles,
    Fonts,
    Facegen,
    Items,
    Adhoc,
    /// From here on the containers are packed ones.
    #[serde(rename = "Map_Textures")]
    MapTextures,
    #[serde(rename = "HD_Icons")]
    HdIcons,
    #[serde(rename = "Map_Tiles")]
    MapTiles,
    /// The terms of service.
    #[serde(rename = "TOS")]
    Tos,
}

fn game_of(project: &Project) -> Result<ProjectType> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type)
}

/// The categories of a game, in the order of the tabs.
fn categories(game: ProjectType) -> &'static [Category] {
    use Category::*;
    match game {
        ProjectType::DES => &[Characters, Objects, Parts, Map, Other, Menu, Particles, Fonts, Facegen, Items],
        ProjectType::DS1 | ProjectType::DS1R => {
            &[Characters, Objects, Parts, Map, Other, Menu, Particles, Fonts, MapTextures]
        }
        ProjectType::DS2 | ProjectType::DS2S => &[Characters, Objects, Parts, Menu, Particles, MapTextures],
        ProjectType::DS3 => &[Characters, Objects, Parts, Map, Other, Menu, Particles, Fonts, Adhoc, MapTextures],
        ProjectType::BB => &[Characters, Objects, Parts, Menu, Particles, MapTextures],
        ProjectType::SDT => &[Characters, Objects, Parts, Map, Menu, Particles, Fonts, MapTextures],
        ProjectType::ER => &[Characters, Assets, Parts, Map, Menu, Other, Particles, HdIcons, MapTiles],
        ProjectType::AC6 => &[Characters, Assets, Parts, Map, Menu, Other, Particles, MapTextures, HdIcons, Tos],
        ProjectType::NR => &[Characters, Assets, Parts, Map, Menu, Other, Particles, HdIcons],
        ProjectType::DB | ProjectType::DB_NT => &[Characters, Assets, Parts, Map, Menu, Other, Particles],
        ProjectType::Undefined => &[],
    }
}

impl Category {
    fn is_packed(self) -> bool {
        matches!(self, Self::MapTextures | Self::HdIcons | Self::MapTiles | Self::Tos)
    }

    /// The path of a container has one of these in it.
    fn folders(self, game: ProjectType) -> &'static [&'static str] {
        let is_ds2 = matches!(game, ProjectType::DS2 | ProjectType::DS2S);
        match self {
            Self::Characters if is_ds2 => &["/model/chr", "/model_lq/chr"],
            Self::Objects if is_ds2 => &["/model/object", "/model_lq/object"],
            Self::Parts if is_ds2 => &["/model/parts", "/model_lq/parts"],
            Self::MapTextures if is_ds2 => &["/model/map", "/model_lq/map"],
            Self::Menu if matches!(game, ProjectType::DB | ProjectType::DB_NT) => &["/menugf"],
            Self::Characters => &["/chr"],
            Self::Objects => &["/obj"],
            Self::Assets => &["/asset"],
            Self::Parts => &["/parts"],
            Self::Map | Self::MapTextures => &["/map"],
            Self::Other => &["/other"],
            Self::Menu => &["/menu"],
            Self::Particles => &["/sfx"],
            Self::Fonts => &["/font"],
            Self::Facegen => &["/facegen"],
            Self::Items => &["/item"],
            Self::Adhoc => &["/adhoc"],
            Self::HdIcons => &["solo"],
            Self::MapTiles => &["maptile"],
            Self::Tos => &["_tos_"],
        }
    }

    /// Whose names the containers have, if they are those of models.
    fn owner(self) -> Option<TextureOwner> {
        match self {
            Self::Characters => Some(TextureOwner::Character),
            Self::Objects => Some(TextureOwner::Object),
            Self::Assets => Some(TextureOwner::Asset),
            Self::Parts => Some(TextureOwner::Part),
            _ => None,
        }
    }

    fn shows_aliases(self, settings: &Settings) -> bool {
        let settings = &settings.texture_viewer;
        match self {
            Self::Characters => settings.TextureViewer_File_List_Display_Character_Aliases,
            Self::Objects | Self::Assets => settings.TextureViewer_File_List_Display_Asset_Aliases,
            Self::Parts => settings.TextureViewer_File_List_Display_Part_Aliases,
            _ => false,
        }
    }
}

/// The ids of the containers in the lists, which needn't be open. They stay when others are added.
#[derive(Debug, Default)]
pub(crate) struct FileIds(Mutex<KnownFiles>);

#[derive(Debug, Default)]
struct KnownFiles {
    ids: HashMap<String, u32>,
    entries: HashMap<u32, FileEntry>,
}

impl Part for FileIds {}

impl FileIds {
    pub(crate) fn id(&self, project: &Project, entry: &FileEntry) -> u32 {
        let mut known = self.0.lock();
        if let Some(id) = known.ids.get(entry.path.key()) {
            return *id;
        }
        let id = project.new_id();
        known.ids.insert(entry.path.key().to_owned(), id);
        known.entries.insert(id, entry.clone());
        id
    }

    pub(crate) fn entry(&self, id: u32) -> Option<FileEntry> {
        self.0.lock().entries.get(&id).cloned()
    }
}

#[derive(Deserialize)]
struct OfCategory {
    view: u32,
    category: Category,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
}

#[derive(Deserialize)]
struct OfView {
    view: u32,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
}

pub(crate) fn args<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
}

pub(crate) fn view(project: &Project, number: u32) -> Result<&TextureView> {
    project.parts.get::<TextureViews>()?.get(number)
}

/// The container that a view shows, if it is open.
fn container<'a>(project: &'a Project, view: &TextureView) -> Result<Option<&'a Container>> {
    let bank = project.parts.get::<TextureBank>()?;
    Ok(view.container().and_then(|path| bank.find(path)))
}

pub(crate) fn one(selection: &ListSelection) -> Option<u32> {
    selection.active.or(selection.ids.last().copied())
}

pub(crate) fn flag(is_it: bool) -> String {
    if is_it { "1" } else { "" }.to_owned()
}

/// `texture/files`: the containers of a category. Cells: the path, the alias if the settings show it, the name, and then `1` or
/// nothing for one that isn't saved, one that is in the project, and a packed one.
struct Files;

impl ListSource for Files {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let OfCategory { category, text, exact, .. } = args(of)?;
        let model = project.parts.get::<ProjectModel>()?;
        let ids = project.parts.get::<FileIds>()?;
        let folders = category.folders(model.descriptor.project_type);
        let settings = project.shared.get::<Settings>();
        let has_low = settings.texture_viewer.TextureViewer_File_List_Display_Low_Detail_Entries;
        let filter = Filter::parse(&text, exact);
        let kind = if category.is_packed() { FileKind::PackedTextures } else { FileKind::Textures };
        let is_shown = |entry: &&FileEntry| {
            let status = || VanillaTextures::container_status(&model.files, &entry.path);
            let matches = || {
                let alias = category.owner().and_then(|owner| model.aliases.texture_container(owner, &entry.name));
                let candidate = Candidate::new(entry.path.as_str()).alias(alias.unwrap_or_default());
                filter.matches(&candidate.secondary(&entry.name).split_text().split_alias().status(&status))
            };
            folders.iter().any(|folder| entry.path.key().contains(folder))
                && (has_low || !entry.name.contains("_l"))
                && (filter.is_empty() || matches())
        };
        let rows = model.locator.list(kind).iter().filter(is_shown).map(|entry| ids.id(project, entry)).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let OfCategory { view: number, category, .. } = args(of)?;
        let shown = view(project, number)?.container();
        let (model, bank) = (project.parts.get::<ProjectModel>()?, project.parts.get::<TextureBank>()?);
        let files = project.parts.get::<FileIds>()?;
        let owner = category.owner().filter(|_| category.shows_aliases(&project.shared.get::<Settings>()));
        let row = |id: &u32| {
            let Some(entry) = files.entry(*id) else { return ListRow::gone(*id) };
            let alias = owner.and_then(|owner| model.aliases.texture_container(owner, &entry.name));
            let is_open = bank.find(&entry.path);
            let is_unsaved = is_open.is_some_and(|container| project.documents().is_unsaved(container.doc));
            let selected = shown == Some(&entry.path);
            let cells = vec![
                entry.path.as_str().to_owned(),
                alias.unwrap_or_default().to_owned(),
                entry.name.clone(),
                flag(is_unsaved),
                flag(bank.is_project_file(&entry.path)),
                flag(category.is_packed()),
            ];
            let vanilla = VanillaTextures::container_status(&model.files, &entry.path);
            ListRow { vanilla, selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// Typing finds the name, not the folder.
    fn text(&self, project: &Project, _: &Json, id: u32) -> Result<String> {
        Ok(project.parts.get::<FileIds>()?.entry(id).map(|entry| entry.name.clone()).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let OfCategory { view: number, .. } = args(of)?;
        let files = project.parts.get::<FileIds>()?;
        let Some(entry) = one(&selection).and_then(|id| files.entry(id)) else { return Ok(()) };
        // The list says so again when it gets the focus, and that must not lose the texture
        match view(project, number)?.container() == Some(&entry.path) {
            true => Ok(()),
            false => TextureViews::select_container(project, number, VfsPath::clone(&entry.path)),
        }
    }
}

/// `texture/tpfs`: the TPFs of the container that the view shows, in its order. Cells: the name in the container, and `1` or
/// nothing for one that isn't saved and one that can't be read.
struct Tpfs;

impl ListSource for Tpfs {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let OfView { view: number, text, exact } = args(of)?;
        let Some(container) = container(project, view(project, number)?)? else { return Ok(ListContent::default()) };
        let files = &project.parts.get::<ProjectModel>()?.files;
        let vanilla = project.parts.get::<VanillaTextures>()?;
        let filter = Filter::parse(&text, exact);
        let is_shown = |file: &&ContainerFile| {
            let status = || vanilla.status(files, container, file, None);
            filter.is_empty() || filter.matches(&Candidate::new(&file.name).split_text().status(&status))
        };
        let rows = container.shown_files().filter(is_shown).map(|file| file.id).collect();
        Ok(ListContent { rows, docs: vec![container.doc] })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let view = view(project, args::<OfView>(of)?.view)?;
        let Some(container) = container(project, view)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let files = &project.parts.get::<ProjectModel>()?.files;
        let vanilla = project.parts.get::<VanillaTextures>()?;
        let row = |id: &u32| {
            let Some(file) = container.files().iter().find(|file| file.id == *id) else { return ListRow::gone(*id) };
            let selected = view.tpf() == Some(*id);
            let cells = vec![file.name.to_string(), flag(file.is_modified()), flag(file.tpf().is_none())];
            let vanilla = vanilla.status(files, container, file, None);
            ListRow { vanilla, selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let number = args::<OfView>(of)?.view;
        let Some(tpf) = one(&selection) else { return Ok(()) };
        // One that can't be read is shown, but has nothing to show
        let can_show = project.parts.get::<TextureBank>()?.tpf(tpf).is_ok();
        match can_show && view(project, number)?.tpf() != Some(tpf) {
            true => TextureViews::select_tpf(project, number, tpf),
            false => Ok(()),
        }
    }
}

/// `texture/textures`: the textures of the TPF that the view shows, in its order. The cell is the name.
struct Textures;

impl ListSource for Textures {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let OfView { view: number, text, exact } = args(of)?;
        let bank = project.parts.get::<TextureBank>()?;
        let Some((container, file, tpf)) = view(project, number)?.tpf().and_then(|tpf| bank.tpf(tpf).ok()) else {
            return Ok(ListContent::default());
        };
        let files = &project.parts.get::<ProjectModel>()?.files;
        let vanilla = project.parts.get::<VanillaTextures>()?;
        let filter = Filter::parse(&text, exact);
        let is_shown = |(_, texture): &(u32, &sb_assets::tpf::Texture)| {
            let status = || vanilla.status(files, container, file, Some(&texture.name));
            filter.is_empty() || filter.matches(&Candidate::new(&texture.name).split_text().status(&status))
        };
        let rows = tpf.textures().filter(is_shown).map(|(id, _)| id).collect();
        Ok(ListContent { rows, docs: vec![container.doc] })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let bank = project.parts.get::<TextureBank>()?;
        let shown = view(project, args::<OfView>(of)?.view)?.texture();
        let files = &project.parts.get::<ProjectModel>()?.files;
        let vanilla = project.parts.get::<VanillaTextures>()?;
        let row = |id: &u32| {
            let Ok(found) = bank.texture(*id) else { return ListRow::gone(*id) };
            let selected = shown == Some(*id);
            let vanilla = vanilla.status(files, found.container, found.file, Some(&found.texture.name));
            ListRow { vanilla, selected, active: selected, ..ListRow::new(*id, vec![found.texture.name.clone()]) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let number = args::<OfView>(of)?.view;
        let Some(texture) = one(&selection) else { return Ok(()) };
        match project.parts.get::<TextureBank>()?.texture(texture).is_ok() {
            true => TextureViews::select_texture(project, number, texture),
            false => Ok(()),
        }
    }
}
