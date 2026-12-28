//! Which cell or file an icon is.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ed_param::assets::{IconConfiguration, ParamAssets};
use parking_lot::{Mutex, MutexGuard};
use sb_assets::Tpf;
use sb_contract::{Project, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use sb_texture::get_info;
use serde::Deserialize;
use ts_rs::TS;

use super::direct::{self, is_direct, DirectIcon};
use super::files::SheetReader;
use super::{grids, Icons, Known};
use crate::layouts::bank::{is_beside, is_low, same, LayoutBank, LayoutContainer};
use crate::layouts::icons::{icons, IconCell, IconCells};
use crate::layouts::layout::Layout;
use crate::layouts::loading::{is_bundled, read_only};
use crate::transfer::CellRect;

/// The icon that a field of a param shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
pub struct IconOf {
    /// The name of the icon configuration, or the type of the layouts of Dark Souls II.
    pub group: String,
    /// The starts of the names that the row can have it under, in this order.
    pub prefixes: Vec<String>,
    #[ts(type = "number")]
    pub id: i64,
}

/// An icon that was found.
#[derive(Debug, Clone)]
pub struct Icon {
    pub tpf: Arc<Tpf>,
    /// The texture.
    pub index: usize,
    pub rect: CellRect,
    /// Where it is from, for the user.
    pub about: String,
    /// The sheet file and the layout from which its rectangle came.
    pub path: String,
    pub layout: String,
}

/// The cells of each configuration and start of their names, for one version of everything.
#[derive(Debug, Default)]
pub(super) struct Maps {
    version: String,
    cells: HashMap<(String, String), Arc<IconCells>>,
}

/// `None` when there is no such icon.
pub fn find(cx: &TaskContext, of: &IconOf) -> Result<Option<Icon>> {
    let (known, game) = cx.read(|project| {
        let icons = project.parts.get::<Icons>()?;
        Ok((icons.known.clone(), project.parts.get::<ProjectModel>()?.descriptor.project_type))
    })?;
    if is_direct(game) {
        return find_file(cx, &known, of);
    }
    let Ok(id) = i32::try_from(of.id) else { return Ok(None) };
    let _reading = wait(cx, &known.reading)?;
    let layouts = own_layouts(cx, &known)?;
    let snapshot = cx.read(|project| Snapshot::new(project, &of.group))?;
    let Some(snapshot) = snapshot else { return Ok(None) };
    // Its paths by the prefixes, and only as many as are needed
    for prefix in &of.prefixes {
        let cells = snapshot.cells(cx, game, layouts.as_deref(), prefix)?;
        if let Some(found) = cells.get(&id) {
            return snapshot.icon(cx, found);
        }
    }
    Ok(None)
}

/// A file is read once, and those who need it too wait for that.
fn wait<'a>(cx: &TaskContext, reading: &'a Mutex<()>) -> Result<MutexGuard<'a, ()>> {
    loop {
        cx.check()?;
        if let Some(reading) = reading.try_lock_for(Duration::from_millis(100)) {
            return Ok(reading);
        }
    }
}

/// The layouts of the files. `None` when those of the editor are enough.
fn own_layouts(cx: &TaskContext, known: &Known) -> Result<Option<Arc<Vec<LayoutContainer>>>> {
    let is_needed =
        cx.read(|project| Ok(project.parts.get::<Icons>()?.is_reloaded || !project.parts.contains::<LayoutBank>()))?;
    if !is_needed {
        return Ok(None);
    }
    if let Some(layouts) = &*known.layouts.lock() {
        return Ok(Some(layouts.clone()));
    }
    let layouts = Arc::new(read_only(cx)?);
    *known.layouts.lock() = Some(layouts.clone());
    Ok(Some(layouts))
}

/// What is needed of the project to find an icon.
struct Snapshot {
    group: IconConfiguration,
    groups: Vec<IconConfiguration>,
    /// The TPF that the configuration names.
    file: Option<VfsPath>,
    files: SheetReader,
    words: Arc<Localization>,
    known: Arc<Known>,
    version: String,
}

impl Snapshot {
    /// `None` when there is no such configuration.
    fn new(project: &Project, group: &str) -> Result<Option<Self>> {
        let Ok(assets) = project.parts.get::<ParamAssets>() else { return Ok(None) };
        let Some(group) = assets.icon_configurations.get(group) else { return Ok(None) };
        let locator = &project.parts.get::<ProjectModel>()?.locator;
        Ok(Some(Self {
            group: group.clone(),
            groups: assets.icon_configurations.values().cloned().collect(),
            file: file_of(group, locator.list(FileKind::Textures)),
            files: SheetReader::new(project, "REND_IconManager_TPF_Read_Failed")?,
            words: project.shared.get(),
            known: project.parts.get::<Icons>()?.known.clone(),
            version: Icons::version(project),
        }))
    }

    fn cells(
        &self,
        cx: &TaskContext,
        game: ProjectType,
        own: Option<&Vec<LayoutContainer>>,
        prefix: &str,
    ) -> Result<Arc<IconCells>> {
        let key = (self.group.name.clone(), prefix.to_owned());
        {
            let mut maps = self.known.maps.lock();
            if maps.version != self.version {
                *maps = Maps { version: self.version.clone(), cells: HashMap::new() };
            }
            if let Some(cells) = maps.cells.get(&key) {
                return Ok(cells.clone());
            }
        }
        // Layouts of Smithbox don't know the sheets that a mod adds
        let sheet = self.file.as_ref().filter(|_| is_bundled(game)).and_then(|path| self.files.tpf(path));
        let cells = cx.read(|project| {
            let mut containers = containers(project, own);
            let generated;
            let bundled = containers.iter().position(|container| container.entry.is_none());
            if let Some((index, tpf)) = bundled.zip(sheet.as_ref()) {
                let groups: Vec<_> = self.groups.iter().collect();
                let more = grids::generate(game, tpf, containers[index].layouts.iter(), &groups)?;
                generated = with(containers[index], more);
                containers[index] = &generated;
            }
            Ok(Arc::new(icons(&containers, &self.group, prefix)))
        })?;
        let mut maps = self.known.maps.lock();
        if maps.version == self.version {
            maps.cells.insert(key, cells.clone());
        }
        Ok(cells)
    }

    /// The first of the cells, which hides the others.
    fn icon(&self, cx: &TaskContext, cells: &[IconCell]) -> Result<Option<Icon>> {
        let Some((cell, hidden)) = cells.split_first() else { return Ok(None) };
        // Some sheets are in another TPF than the one beside their layouts
        let beside = match &cell.binder {
            Some(binder) => cx.read(|project| beside(project, binder))?,
            None => None,
        };
        for path in beside.iter().chain(self.file.iter().filter(|file| Some(*file) != beside.as_ref())) {
            cx.check()?;
            let Some(tpf) = self.files.tpf(path) else { continue };
            let Some(index) = tpf.textures.iter().position(|texture| same(&texture.name, &cell.sheet)) else {
                continue;
            };
            let info = get_info(&tpf, &tpf.textures[index]);
            let CellRect { x, y, width, height } = cell.rect;
            // The grid of a sheet can have more rows than it
            let is_outside = x.saturating_add(width) > info.width || y.saturating_add(height) > info.height;
            if info.width > 0 && is_outside {
                return Ok(None);
            }
            let mut about = about(&self.words, &cell.sheet, path.as_str(), &cell.layout, &cell.name, cell.rect);
            if !hidden.is_empty() {
                let line = |cell: &IconCell| format!("  {} ({}) {}", cell.sheet, cell.layout, cell.name);
                let lines = hidden.iter().map(line).collect::<Vec<_>>().join("\n");
                about = format!("{about}\n{}", self.words.format("PARAM_FieldDecorator_TexRef_Shadowed_TT", &[&lines]));
            }
            return Ok(Some(Icon {
                tpf,
                index,
                rect: cell.rect,
                about,
                path: path.as_str().to_owned(),
                layout: cell.layout.clone(),
            }));
        }
        Ok(None)
    }
}

/// The layouts to look at: those of the editor, or those of the files with what was edited over them.
fn containers<'a>(project: &'a Project, own: Option<&'a Vec<LayoutContainer>>) -> Vec<&'a LayoutContainer> {
    let edited = project.parts.get::<LayoutBank>().map_or(&[][..], LayoutBank::containers);
    let Some(own) = own else { return edited.iter().collect() };
    let path = |container: &LayoutContainer| container.entry.as_ref().map(|entry| entry.path.clone());
    let unsaved: Vec<_> = edited.iter().filter(|container| project.documents().is_unsaved(container.doc)).collect();
    own.iter().map(|own| *unsaved.iter().find(|edited| path(edited) == path(own)).unwrap_or(&own)).collect()
}

fn with(container: &LayoutContainer, more: Vec<Layout>) -> LayoutContainer {
    let mut container = container.clone();
    container.layouts.extend(more);
    container
}

/// The TPF beside a binder with layouts.
fn beside(project: &Project, binder: &VfsPath) -> Result<Option<VfsPath>> {
    let locator = &project.parts.get::<ProjectModel>()?.locator;
    let entry = locator.list(FileKind::Shoeboxes).iter().find(|entry| entry.path == *binder);
    let Some(entry) = entry else { return Ok(None) };
    let textures = locator.list(FileKind::Textures).iter();
    Ok(textures.into_iter().find(|tpf| is_beside(entry, tpf)).map(|entry| entry.path.clone()))
}

/// The TPF with the name of a configuration's file, the one with large sheets if there are two (`IconIndex.GroupTpf`).
fn file_of(group: &IconConfiguration, textures: &[FileEntry]) -> Option<VfsPath> {
    let is_menu = |entry: &FileEntry| entry.path.key().starts_with("/menu");
    let named = |entry: &&FileEntry| &*entry.extension == "tpf" && same(&entry.name, &group.file);
    let mut named: Vec<_> = textures.iter().filter(named).collect();
    named.sort_by_key(|entry| match (is_menu(entry), is_low(entry)) {
        (true, false) => 0,
        (true, true) => 1,
        _ => 2,
    });
    named.first().filter(|_| !group.file.is_empty()).map(|entry| entry.path.clone())
}

fn about(words: &Localization, sheet: &str, path: &str, layout: &str, cell: &str, rect: CellRect) -> String {
    let CellRect { x, y, width, height } = rect;
    words.format("PARAM_FieldDecorator_TexRef_Source_TT", &[&sheet, &path, &layout, &cell, &x, &y, &width, &height])
}

/// An icon that is a file (`IconManager.LoadDirectIcon`).
fn find_file(cx: &TaskContext, known: &Known, of: &IconOf) -> Result<Option<Icon>> {
    let _reading = wait(cx, &known.reading)?;
    let kept = known.direct.lock().clone();
    let icons = match kept {
        Some(icons) => icons,
        None => {
            let icons = Arc::new(direct::read(cx)?);
            *known.direct.lock() = Some(icons.clone());
            icons
        }
    };
    let Some(DirectIcon { path, cell, layout }) = icons.get(&(of.group.clone(), of.id)) else { return Ok(None) };
    let Some((name, mut rect)) = cell.clone() else { return Ok(None) };
    let (files, words) = cx.read(|project| {
        let files = SheetReader::new(project, "REND_IconManager_TPF_Read_Failed")?;
        Ok((files, project.shared.get::<Localization>()))
    })?;
    let Some(tpf) = files.tpf(&VfsPath::new(path)?) else { return Ok(None) };
    // There is only one
    let Some(texture) = tpf.textures.first() else { return Ok(None) };
    if rect.width == 0 {
        let info = get_info(&tpf, texture);
        (rect.width, rect.height) = (info.width, info.height);
    }
    let about = about(&words, &texture.name, path, layout, &name, rect);
    Ok(Some(Icon { tpf: tpf.clone(), index: 0, rect, about, path: path.clone(), layout: layout.clone() }))
}
