use sb_contract::{DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::{Edit, PendingFile};
use sb_maps::read::read_options;
use sb_nav::Ngp;
use sb_navmesh::nav_model::{nvc_names_for, nvc_path};
use sb_navmesh::nav_ngp::NgpGameProfile;
use sb_navmesh::nav_nvm::NvmGameProfile;
use sb_project::project_model::{MapNavmesh, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_settings::Settings;

use super::disk::{Reading, Unsaved};
use super::edges::EdgeFiles;
use super::files::{Companion, CompanionFile, CompanionFiles, NvmFiles};
use super::walls::WallFiles;
use super::{log, stem};
use crate::session::{FileKind, MapBank, MapSession, MapSource, NewFile, OpenMap, Publish};

/// Reads the files of a kind when a map loads, and saves those that changed.
pub(super) struct WholeBank(pub FileKind);

impl MapBank for WholeBank {
    fn kind(&self) -> FileKind {
        self.0
    }

    fn read(&self, cx: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let reading = reading(source.model.descriptor.project_type, &source.settings, source.text.clone());
        let mut read = Vec::new();
        for (path, like) in self.files(source)? {
            cx.check()?;
            match reading.read(source.model.files.fs(), &path, &source.map.name, &like) {
                Ok(content) => read.push((path, content)),
                Err(error) => log(&error),
            }
        }
        if read.is_empty() {
            return Ok(None);
        }
        let kind = self.0;
        Ok(Some(Box::new(move |project, map| {
            read.into_iter().try_for_each(|(path, content)| open(project, map, kind, path, content).map(drop))
        })))
    }

    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let reading = reading(game, &project.shared.get::<Settings>(), sb_core::app_host::text(&project.shared));
        let store = project.parts.get::<CompanionFiles>()?;
        let is_on_disk = |file: &&CompanionFile| matches!(file.saved, Companion::Nvc(Some(_)));
        let like = store.files.values().find(is_on_disk).map(|file| file.path.clone());
        let files = due.iter().filter_map(|doc| Some((*doc, store.files.get(doc)?)));
        let unsaved = |file: &CompanionFile| Unsaved {
            path: file.path.clone(),
            map: map.name().to_owned(),
            content: file.content.clone(),
            saved: file.saved.clone(),
            like: like.clone(),
        };
        files.map(|(doc, file)| pending_file(doc, unsaved(file), &reading)).collect()
    }

    fn unload(&self, project: &mut Project, map: DocId) {
        let documents = project.documents();
        let Ok(store) = project.parts.get::<CompanionFiles>() else { return };
        // Edits that go with this map also go from the other map that has the file, unless that has them as its own
        let given_up = store.of(map).filter(|(_, file)| file.content.kind() == self.0 && file.is_unsaved());
        let others = given_up.flat_map(|(doc, _)| store.same_file(doc));
        let others: Vec<_> = others.filter(|doc| !documents.is_unsaved(*doc)).collect();
        let Ok(store) = project.parts.get_mut::<CompanionFiles>() else { return };
        for doc in others {
            if let Some(file) = store.files.get_mut(&doc) {
                file.content = file.saved.clone();
            }
        }
        store.files.retain(|_, file| file.map != map || file.content.kind() != self.0);
    }
}

impl WholeBank {
    /// The files that a map has or can get, with something like what they hold.
    fn files(&self, source: &MapSource) -> Result<Vec<(VfsPath, Companion)>> {
        let (game, map, fs) = (source.model.descriptor.project_type, source.map.name.as_str(), source.model.files.fs());
        let path = |path: String| VfsPath::new(&path);
        Ok(match self.0 {
            FileKind::MFR if game == ProjectType::ER => {
                let Some(area) = map.get(..3) else { return Ok(Vec::new()) };
                vec![(path(format!("/map/{area}/{map}/{map}.mfr.dcx"))?, Companion::Regions(None))]
            }
            FileKind::Wall if game == ProjectType::SDT => {
                vec![(path(format!("/map/{map}/{map}.wallbhd"))?, Companion::Walls(WallFiles::default()))]
            }
            FileKind::Edge if game == ProjectType::SDT => {
                vec![(path(format!("/map/{map}/{map}.edgebhd"))?, Companion::Edges(EdgeFiles::default()))]
            }
            FileKind::NVC if has_nvcs(&source.model) => {
                let listed = fs.list(&VfsPath::new(NVC_FOLDER)?)?;
                let mut names: Vec<_> = listed.iter().filter(|file| !file.is_folder).map(|file| &*file.name).collect();
                names.retain(|name| name.to_ascii_lowercase().contains(".nvc"));
                let mut names: Vec<_> = nvc_names_for(map, names.into_iter().map(stem));
                names.sort_unstable();
                names.dedup();
                names
                    .into_iter()
                    .map(|name| Ok((path(nvc_path(name))?, Companion::Nvc(None))))
                    .collect::<Result<_>>()?
            }
            FileKind::Navmesh => {
                let name = format!("{game:?}");
                if let Some(profile) = NvmGameProfile::of_game(&name) {
                    let binder = profile.binder_path(map);
                    let loose = binder.strip_suffix(".dcx").unwrap_or(&binder).to_owned();
                    let paths = [path(binder)?, path(loose)?];
                    let like = Companion::Nvm(NvmFiles::default());
                    paths.into_iter().find(|path| fs.exists(path)).map(|path| (path, like)).into_iter().collect()
                } else if let Some(profile) = NgpGameProfile::of_game(&name) {
                    let like = Companion::Ngp(std::sync::Arc::new(Ngp { version: profile.version, ..Ngp::default() }));
                    let path = path(profile.ngp_path(map))?;
                    fs.exists(&path).then_some((path, like)).into_iter().collect()
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        })
    }
}

const NVC_FOLDER: &str = "/map/nvc";

/// Whether the maps of a game are connected with NVC files. That is asked of the game's own files.
pub(super) fn has_nvcs(model: &ProjectModel) -> bool {
    model.profile.navmesh == MapNavmesh::NvmHktBnd
}

pub(super) fn reading(game: ProjectType, settings: &Settings, text: Text) -> Reading {
    let nvm = NvmGameProfile::of_game(&format!("{game:?}"));
    Reading { options: read_options(game, settings), text, nvm }
}

/// Adds a file to a map. An NVC file that another map has open already is as it is there.
pub(super) fn open(
    project: &mut Project,
    map: DocId,
    kind: FileKind,
    path: VfsPath,
    content: Companion,
) -> Result<DocId> {
    let doc = MapSession::open_file(project, map, NewFile { kind, path: path.clone(), node: None })?;
    let files = &mut project.parts.get_mut::<CompanionFiles>()?.files;
    let same = files.values().find(|file| file.path == path).cloned();
    let new = CompanionFile { map, path, saved: content.clone(), content };
    files.insert(doc, same.map_or(new, |file| CompanionFile { map, ..file }));
    Ok(doc)
}

fn pending_file(doc: DocId, unsaved: Unsaved, reading: &Reading) -> Result<PendingFile> {
    let name = unsaved.path.as_str().to_owned();
    if unsaved.content == unsaved.saved {
        // Edits that were taken back one by one, for example. It counts as saved
        return Ok(PendingFile::new(name, vec![doc], Vec::new(), |_| Ok(())));
    }
    let paths = reading.paths(&unsaved.path, &unsaved.map, &unsaved.content)?;
    let (reading, written) = (reading.clone(), unsaved.content.clone());
    let file = PendingFile::new(name, vec![doc], paths, move |files| reading.write(files, &unsaved));
    Ok(file.on_saved(move |project| {
        let Ok(store) = project.parts.get_mut::<CompanionFiles>() else { return };
        for doc in [doc].into_iter().chain(store.same_file(doc)) {
            if let Some(file) = store.files.get_mut(&doc) {
                file.saved = written.clone();
            }
        }
    }))
}
