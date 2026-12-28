//! Reading and writing the files that [`CompanionFiles`](super::CompanionFiles) holds.

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_containers::binder::{FileFlags, Format};
use sb_containers::{dcx, read_file_with, write_file, BinderFile, Bnd3, Bxf4, DcxType, ReadOptions};
use sb_contract::{AppError, Result};
use sb_edit::SaveFiles;
use sb_io::SoulsFile;
use sb_mapfiles::{Edge, Mfr, NoJumpWall, Wall};
use sb_nav::{Mcg, Mcp, Ngp, Nvc};
use sb_navmesh::nav_nvm::{models::update_binder, read_binder, NvmFile, NvmGameProfile, NvmMap};
use sb_project::locators::resource_name::nested_split_data_path;
use sb_project::vfs::{FileSystem, Text, VfsPath};

use super::edges::EdgeFiles;
use super::files::{Companion, NvmFiles};
use super::walls::WallFiles;
use super::{failed, in_binder};

const WALL: &str = ".wall.dcx";
const NO_JUMP: &str = ".nojumpwall.dcx";
const EDGE: &str = ".edge.dcx";

/// What files are read and written with.
#[derive(Clone)]
pub(super) struct Reading {
    pub options: ReadOptions,
    pub text: Text,
    pub nvm: Option<&'static NvmGameProfile>,
}

/// A file that is made, or changed, or is to go.
type Changed = (String, Option<Vec<u8>>);

impl Reading {
    /// What is on the disk of a file, which is `like` another content. The error says what couldn't be read.
    pub fn read(&self, fs: &dyn FileSystem, path: &VfsPath, map: &str, like: &Companion) -> Result<Companion> {
        let key = match like {
            Companion::Regions(_) => "MAP_Forbidden_Region_Read_Failed",
            Companion::Walls(_) => "MAP_Wall_Failed_To_Read",
            Companion::Edges(_) => "MAP_Edge_Failed_To_Read",
            Companion::Nvm(_) | Companion::Ngp(_) | Companion::Nvc(_) => "MAP_Navigation_Failed_Read",
        };
        let read = || {
            Ok(match like {
                Companion::Regions(_) => Companion::Regions(self.file::<Mfr>(fs, path)?.map(Arc::new)),
                Companion::Nvc(_) => Companion::Nvc(self.file::<Nvc>(fs, path)?.map(Arc::new)),
                Companion::Ngp(_) => {
                    let ngp = self.file::<Ngp>(fs, path)?.ok_or_else(|| fs.missing(path))?;
                    Companion::Ngp(Arc::new(ngp))
                }
                Companion::Walls(_) => Companion::Walls(self.walls(fs, path)?),
                Companion::Edges(_) => Companion::Edges(self.edges(fs, path)?),
                Companion::Nvm(_) => Companion::Nvm(self.nvm(fs, path, map)?),
            })
        };
        read().map_err(|error| failed(&self.text, key, path.as_str(), error))
    }

    fn file<T: SoulsFile>(&self, fs: &dyn FileSystem, path: &VfsPath) -> Result<Option<T>> {
        let Some(data) = fs.try_read(path)? else { return Ok(None) };
        Ok(Some(read_file_with::<T>(&data, &self.options)?.0))
    }

    /// `None` when one half is missing.
    fn pair(&self, fs: &dyn FileSystem, path: &VfsPath) -> Result<Option<Bxf4>> {
        let (header, data) = (fs.try_read(path)?, fs.try_read(&data_path(path)?)?);
        let Some((header, data)) = header.zip(data) else { return Ok(None) };
        Ok(Some(Bxf4::read_with(&header, &data, &self.options)?))
    }

    fn walls(&self, fs: &dyn FileSystem, path: &VfsPath) -> Result<WallFiles> {
        let mut walls = WallFiles::default();
        for file in self.pair(fs, path)?.map(|binder| binder.files).unwrap_or_default() {
            let name = file_name(&file);
            if let Some(model) = name.strip_suffix(NO_JUMP) {
                let file = read_file_with::<NoJumpWall>(&file.bytes, &self.options)?.0;
                walls.no_jump.insert(model.to_owned(), Arc::new(file));
            } else if let Some(model) = name.strip_suffix(WALL) {
                let file = read_file_with::<Wall>(&file.bytes, &self.options)?.0;
                walls.walls.insert(model.to_owned(), Arc::new(file));
            }
        }
        Ok(walls)
    }

    fn edges(&self, fs: &dyn FileSystem, path: &VfsPath) -> Result<EdgeFiles> {
        let mut edges = EdgeFiles::default();
        for file in self.pair(fs, path)?.map(|binder| binder.files).unwrap_or_default() {
            if let Some(name) = file_name(&file).strip_suffix(EDGE) {
                let edge = read_file_with::<Edge>(&file.bytes, &self.options)?.0;
                edges.files.insert(name.to_owned(), Arc::new(edge));
            }
        }
        Ok(edges)
    }

    fn nvm(&self, fs: &dyn FileSystem, path: &VfsPath, map: &str) -> Result<NvmFiles> {
        let profile = self.profile()?;
        let files = read_binder(&fs.read(path)?, &self.options)?;
        Ok(NvmFiles {
            files: files.into_iter().map(|(name, nvm)| (name, Arc::new(nvm))).collect(),
            mcp: self.file::<Mcp>(fs, &VfsPath::new(&profile.mcp_path(map))?)?.map(Arc::new),
            mcg: self.file::<Mcg>(fs, &VfsPath::new(&profile.mcg_path(map))?)?.map(Arc::new),
        })
    }

    fn profile(&self) -> Result<&'static NvmGameProfile> {
        self.nvm.ok_or_else(|| AppError::unsupported("The game has no NVM nav meshes"))
    }

    /// The files that a save of a content can write.
    pub fn paths(&self, path: &VfsPath, map: &str, content: &Companion) -> Result<Vec<VfsPath>> {
        let mut paths = vec![path.clone()];
        match content {
            Companion::Walls(_) | Companion::Edges(_) => paths.push(data_path(path)?),
            Companion::Nvm(files) => {
                let profile = self.profile()?;
                paths.push(VfsPath::new(&profile.mcp_path(map))?);
                paths.push(VfsPath::new(&profile.mcg_path(map))?);
                if profile.has_loose_files {
                    let loose = files.files.iter().map(|(name, _)| VfsPath::new(&profile.loose_path(map, name)));
                    paths.extend(loose.collect::<Result<Vec<_>>>()?);
                }
            }
            Companion::Regions(_) | Companion::Ngp(_) | Companion::Nvc(_) => {}
        }
        Ok(paths)
    }

    /// Writes what differs between two contents of a file, of which the old one is on the disk.
    pub fn write(&self, files: &SaveFiles, file: &Unsaved) -> Result<()> {
        let Unsaved { path, map, content, saved, .. } = file;
        let (key, name) = match content {
            Companion::Regions(_) => ("MAP_Forbidden_Region_Save_Failed", path.as_str()),
            Companion::Walls(_) => ("MAP_Wall_Failed_To_Write", path.as_str()),
            Companion::Edges(_) => ("MAP_Edge_Failed_To_Write", path.as_str()),
            Companion::Nvm(_) | Companion::Ngp(_) | Companion::Nvc(_) => ("MAP_Navigation_Failed_Write", path.as_str()),
        };
        let write = || match (content, saved) {
            (Companion::Regions(regions), _) => {
                let data = regions.as_ref().map(|regions| with_cells(regions).to_bytes()).transpose()?;
                self.write_or_remove(files, path, data, None)
            }
            (Companion::Nvc(nvc), _) => {
                let data = nvc.as_ref().map(|nvc| nvc.to_bytes()).transpose()?;
                self.write_or_remove(files, path, data, file.like.as_ref())
            }
            (Companion::Ngp(ngp), _) => write_new(files, path, &ngp.to_bytes()?),
            (Companion::Walls(new), Companion::Walls(old)) => {
                let walls = changed(&old.walls, &new.walls, WALL, |wall| Ok(Some(wall.to_bytes()?)));
                // Collision without any such triangle has no file, rather than an empty one
                let no_jump = |file: &NoJumpWall| match file.shape_keys.is_empty() {
                    true => Ok(None),
                    false => Ok(Some(file.to_bytes()?)),
                };
                let no_jump = changed(&old.no_jump, &new.no_jump, NO_JUMP, no_jump);
                let is_written = self.write_pair(files, path, [walls?, no_jump?].concat(), false)?;
                if is_written > 0 {
                    tracing::info!("{}", (self.text)("MAP_Wall_Save_PASS", &[map.as_str()]));
                }
                Ok(())
            }
            (Companion::Edges(new), Companion::Edges(old)) => {
                let edges = changed(&old.files, &new.files, EDGE, |edge| Ok(Some(edge.to_bytes()?)))?;
                let count = self.write_pair(files, path, edges, true)?;
                if count > 0 {
                    tracing::info!("{}", (self.text)("MAP_Edge_Saved", &[path.as_str(), &count.to_string()]));
                }
                Ok(())
            }
            (Companion::Nvm(new), Companion::Nvm(old)) => self.write_nvm(files, path, map, new, old),
            _ => Err(AppError::internal("A file holds something else than it was read with")),
        };
        write().map_err(|error| failed(&self.text, key, name, error))
    }

    /// Without data the file is taken out of the project. That of the game stays.
    fn write_or_remove(
        &self,
        files: &SaveFiles,
        path: &VfsPath,
        data: Option<Vec<u8>>,
        like: Option<&VfsPath>,
    ) -> Result<()> {
        let Some(data) = data else { return files.files().remove(path).map(drop) };
        let current = files.files().fs().try_read(path)?;
        let vanilla = files.files().vanilla().try_read(path)?;
        let like = match (&current, like) {
            (None, Some(like)) => files.files().fs().try_read(like)?,
            _ => None,
        };
        let packed = self.packed(&data, &[current.as_deref(), vanilla.as_deref(), like.as_deref()])?;
        write_new(files, path, &packed)
    }

    /// Compresses like the first of these files that is there. One of them that has the same data is taken as it is, so
    /// that an edit that was taken back leaves the file of the game.
    fn packed(&self, data: &[u8], stored: &[Option<&[u8]>]) -> Result<Vec<u8>> {
        let mut compression = None;
        for stored in stored.iter().flatten() {
            let (unpacked, kind) = dcx::unwrap_dcx(stored, &self.options)?;
            if *unpacked == *data {
                return Ok(stored.to_vec());
            }
            compression.get_or_insert(kind);
        }
        match compression.unwrap_or(DcxType::DcxKrak) {
            DcxType::None => Ok(data.to_vec()),
            compression => Ok(dcx::compress(data, compression)?),
        }
    }

    /// Puts files into a binder as it is now, or makes one. Gives how many there were.
    fn write_pair(&self, files: &SaveFiles, path: &VfsPath, changed: Vec<Changed>, is_unicode: bool) -> Result<usize> {
        if changed.is_empty() {
            return Ok(0);
        }
        let count = changed.len();
        let mut binder = self.pair(files.files().fs(), path)?.unwrap_or_else(|| new_binder(is_unicode));
        let vanilla = self.pair(files.files().vanilla(), path)?;
        // The names of edges can have a folder. That of the last one goes for new ones too
        let folder = binder.files.iter().rev().filter_map(|file| {
            let name = file.name.as_deref()?;
            (is_unicode && file_name(file).ends_with(EDGE))
                .then(|| name[..name.len() - in_binder(name).len()].to_owned())
        });
        let folder = folder.into_iter().next().unwrap_or_default();
        for (name, data) in changed {
            let is_it = |file: &BinderFile| file_name(file) == name;
            let Some(data) = data else {
                binder.files.retain(|file| !is_it(file));
                continue;
            };
            let of_game = vanilla.as_ref().and_then(|binder| binder.files.iter().find(|file| is_it(file)));
            let current = binder.files.iter().position(is_it);
            let stored = [current.map(|index| &*binder.files[index].bytes), of_game.map(|file| &*file.bytes)];
            let bytes = self.packed(&data, &stored)?;
            match current {
                Some(index) => binder.files[index].bytes = bytes,
                None => {
                    let id = binder.files.iter().map(|file| file.id).max().map_or(0, |id| id + 1);
                    let name = Some(format!("{folder}{name}"));
                    binder.files.push(BinderFile::new(FileFlags::FLAG1, id, name, bytes));
                }
            }
        }
        let (header, data) = binder.write()?;
        files.write_pair((path, &header), (&data_path(path)?, &data))?;
        Ok(count)
    }

    fn write_nvm(&self, files: &SaveFiles, path: &VfsPath, map: &str, new: &NvmFiles, old: &NvmFiles) -> Result<()> {
        let profile = self.profile()?;
        let names = |of: &NvmFiles, is_wanted: &dyn Fn(&str, &Arc<sb_nav::Nvm>) -> bool| {
            let files = of.files.iter().filter(|(name, nvm)| is_wanted(name, nvm));
            files.map(|(name, _)| name.clone()).collect::<Vec<_>>()
        };
        let edited = names(new, &|name, nvm| old.find(name).is_some_and(|old| old != nvm));
        let added = names(new, &|name, _| old.find(name).is_none());
        let removed = names(old, &|name, _| new.find(name).is_none());
        if !(edited.is_empty() && added.is_empty() && removed.is_empty()) {
            let (mut binder, compression) = read_file_with::<Bnd3>(&files.files().fs().read(path)?, &self.options)?;
            let named = new.files.iter().map(|(name, nvm)| NvmFile { name: name.clone(), nvm: nvm.clone() });
            let mut state = NvmMap::new(map, profile, Vec::new(), &[], None, None);
            state.files = named.collect();
            update_binder(&mut binder, &state, &edited, &added, &removed)?;
            write_new(files, path, &write_file(&binder, compression)?)?;
            // Demon's Souls also has each file beside the binder, and the two must not differ. That of a file that was
            // removed stays, as no part loads it
            if profile.has_loose_files {
                for (name, is_new) in edited.iter().map(|name| (name, false)).chain(added.iter().map(|n| (n, true))) {
                    let loose = VfsPath::new(&profile.loose_path(map, name))?;
                    if let Some(nvm) = new.find(name).filter(|_| is_new || files.files().fs().exists(&loose)) {
                        write_new(files, &loose, &nvm.to_bytes()?)?;
                    }
                }
            }
        }
        if let Some(mcp) = new.mcp.as_ref().filter(|mcp| old.mcp.as_ref() != Some(mcp)) {
            write_new(files, &VfsPath::new(&profile.mcp_path(map))?, &mcp.to_bytes()?)?;
        }
        if let Some(mcg) = new.mcg.as_ref().filter(|mcg| old.mcg.as_ref() != Some(mcg)) {
            write_new(files, &VfsPath::new(&profile.mcg_path(map))?, &mcg.to_bytes()?)?;
        }
        Ok(())
    }
}

/// A file with what is to be written, and what is on the disk.
#[derive(Debug, Clone)]
pub(super) struct Unsaved {
    pub path: VfsPath,
    pub map: String,
    pub content: Companion,
    pub saved: Companion,
    /// A file of the same kind, whose compression a new one gets.
    pub like: Option<VfsPath>,
}

/// The regions with the cells of the grid that they are in, which the game finds them by.
fn with_cells(regions: &Mfr) -> Mfr {
    let mut regions = regions.clone();
    regions.update_cells();
    regions
}

/// The files that differ between two sets, by their names in the binder.
fn changed<T: PartialEq>(
    old: &BTreeMap<String, Arc<T>>,
    new: &BTreeMap<String, Arc<T>>,
    extension: &str,
    write: impl Fn(&T) -> Result<Option<Vec<u8>>>,
) -> Result<Vec<Changed>> {
    let gone = old.keys().filter(|name| !new.contains_key(*name)).map(|name| Ok((format!("{name}{extension}"), None)));
    let differs = new.iter().filter(|(name, file)| old.get(*name) != Some(file));
    let written = differs.map(|(name, file)| Ok((format!("{name}{extension}"), write(file)?)));
    written.chain(gone).collect()
}

/// Leaves a file alone that has the same already, so that one of the game doesn't get into the project.
fn write_new(files: &SaveFiles, path: &VfsPath, data: &[u8]) -> Result<()> {
    if files.files().fs().try_read(path)?.is_some_and(|old| *old == *data) {
        return Ok(());
    }
    files.write(path, data)
}

fn file_name(file: &BinderFile) -> String {
    in_binder(file.name.as_deref().unwrap_or_default()).to_ascii_lowercase()
}

/// Where the data of a binder is, by the path of its header.
fn data_path(path: &VfsPath) -> Result<VfsPath> {
    VfsPath::new(&nested_split_data_path(path.as_str(), path.as_str()))
}

fn new_binder(is_unicode: bool) -> Bxf4 {
    Bxf4 {
        version: "07D7R6".to_owned(),
        format: Format::IDS | Format::NAMES1 | Format::NAMES2 | Format::COMPRESSION,
        unicode: is_unicode,
        extended: 4,
        ..Bxf4::default()
    }
}
