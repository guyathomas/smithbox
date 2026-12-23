//! The binders that models are in (`ModelContainerWrapper` in `ModelBank.cs`).

use sb_containers::{Bnd3, Bnd4, BinderFile, Bxf3, Bxf4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_edit::SaveFiles;
use sb_project::vfs::{FileSystem, VfsPath};
use sb_settings::Settings;

/// How a file holds its models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileForm {
    /// It is the model.
    Loose,
    Binder,
    /// A header and a data file.
    Split,
}

impl FileForm {
    /// By the path of the file, or of the header.
    pub fn of(path: &VfsPath) -> Self {
        let path = path.as_str().replace(".dcx", "");
        // C# compares with the case of the path
        if ["mapbhd", "hkxbhd", "tpfbhd"].iter().any(|end| path.ends_with(end)) {
            Self::Split
        } else if path.ends_with("bnd") {
            Self::Binder
        } else {
            Self::Loose
        }
    }
}

/// How files of a game are read.
#[derive(Debug, Clone, Copy)]
pub struct Reading {
    pub game: ProjectType,
    pub options: ReadOptions,
}

impl Reading {
    pub fn new(game: ProjectType, settings: &Settings) -> Self {
        let program = &settings.program;
        let fallback = || DcxType::fallback_for(containers_game(game)?);
        let dcx_fallback = program.System_Apply_DCX_Heuristic.then(fallback).flatten();
        Self { game, options: ReadOptions { ignore_asserts: program.System_Ignore_Read_Asserts, dcx_fallback } }
    }

    /// Up to Dark Souls Remastered binders have version 3.
    fn is_old(&self) -> bool {
        matches!(self.game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R)
    }
}

fn containers_game(game: ProjectType) -> Option<Game> {
    Some(match game {
        ProjectType::DES => Game::Des,
        ProjectType::DS1 => Game::Ds1,
        ProjectType::DS1R => Game::Ds1r,
        ProjectType::DS2 => Game::Ds2,
        ProjectType::DS2S => Game::Ds2s,
        ProjectType::DS3 => Game::Ds3,
        ProjectType::BB => Game::Bb,
        ProjectType::SDT => Game::Sdt,
        ProjectType::ER => Game::Er,
        ProjectType::AC6 => Game::Ac6,
        ProjectType::NR => Game::Nr,
        ProjectType::DB_NT => Game::DbNt,
        ProjectType::DB => Game::Db,
        ProjectType::Undefined => return None,
    })
}

/// A binder that was read, of any of the four formats.
#[derive(Debug, Clone)]
pub struct ModelBinder {
    binder: AnyBinder,
    compression: DcxType,
}

#[derive(Debug, Clone)]
enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
    Bxf3(Bxf3),
    Bxf4(Bxf4),
}

/// The data file of a split binder: `m10.mapbdt` for `m10.mapbhd`.
pub fn data_path(header: &VfsPath) -> Result<VfsPath> {
    VfsPath::new(&header.as_str().replace("bhd", "bdt"))
}

impl ModelBinder {
    /// `None` when it isn't there, or not a binder.
    pub fn read(fs: &dyn FileSystem, path: &VfsPath, reading: &Reading) -> Result<Option<Self>> {
        match FileForm::of(path) {
            FileForm::Loose => Ok(None),
            FileForm::Binder => {
                let Some(data) = fs.try_read(path)? else { return Ok(None) };
                let (binder, compression) = if reading.is_old() {
                    let (binder, compression) = sb_containers::read_file_with(&data, &reading.options)?;
                    (AnyBinder::Bnd3(binder), compression)
                } else {
                    let (binder, compression) = sb_containers::read_file_with(&data, &reading.options)?;
                    (AnyBinder::Bnd4(binder), compression)
                };
                Ok(Some(Self { binder, compression }))
            }
            FileForm::Split => Self::read_pair(fs, path, &data_path(path)?, reading),
        }
    }

    /// `None` when one of the two isn't there or has nothing in it.
    pub fn read_pair(
        fs: &dyn FileSystem,
        header: &VfsPath,
        data: &VfsPath,
        reading: &Reading,
    ) -> Result<Option<Self>> {
        let (Some(header), Some(data)) = (fs.try_read(header)?, fs.try_read(data)?) else { return Ok(None) };
        if header.is_empty() || data.is_empty() {
            return Ok(None);
        }
        let binder = if reading.is_old() {
            AnyBinder::Bxf3(Bxf3::read_with(&header, &data, &reading.options)?)
        } else {
            AnyBinder::Bxf4(Bxf4::read_with(&header, &data, &reading.options)?)
        };
        Ok(Some(Self { binder, compression: DcxType::None }))
    }

    pub fn files(&self) -> &[BinderFile] {
        match &self.binder {
            AnyBinder::Bnd3(binder) => &binder.files,
            AnyBinder::Bnd4(binder) => &binder.files,
            AnyBinder::Bxf3(binder) => &binder.files,
            AnyBinder::Bxf4(binder) => &binder.files,
        }
    }

    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match &mut self.binder {
            AnyBinder::Bnd3(binder) => &mut binder.files,
            AnyBinder::Bnd4(binder) => &mut binder.files,
            AnyBinder::Bxf3(binder) => &mut binder.files,
            AnyBinder::Bxf4(binder) => &mut binder.files,
        }
    }

    /// Writes it to the project, both files of a split one.
    pub fn write(&self, files: &SaveFiles, path: &VfsPath) -> Result<()> {
        let (header, data) = match &self.binder {
            AnyBinder::Bnd3(binder) => {
                return files.write(path, &sb_containers::write_file(binder, self.compression)?)
            }
            AnyBinder::Bnd4(binder) => {
                return files.write(path, &sb_containers::write_file(binder, self.compression)?)
            }
            AnyBinder::Bxf3(binder) => binder.write()?,
            AnyBinder::Bxf4(binder) => binder.write()?,
        };
        files.write_pair((path, &header), (&data_path(path)?, &data))
    }
}

/// The files that a save of this one writes.
pub fn written_paths(path: &VfsPath) -> Result<Vec<VfsPath>> {
    Ok(match FileForm::of(path) {
        FileForm::Split => vec![path.clone(), data_path(path)?],
        _ => vec![path.clone()],
    })
}

/// Whether a file of a binder is a model, by its name in lower case.
pub fn is_model(lower: &str) -> bool {
    // Also `.flver`
    lower.contains(".flv")
}

/// The name of a file in a binder. C# fails on one without; here it is empty.
pub fn name_of(file: &BinderFile) -> &str {
    file.name.as_deref().unwrap_or_default()
}

pub(super) fn missing(path: &VfsPath, text: &sb_project::vfs::Text) -> AppError {
    AppError::not_found(text("MODEL_Data_Failed_To_Find_Binder", &[path.as_str()]))
}
