//! The binders that models are in (`ModelContainerWrapper` in `ModelBank.cs`).

use std::borrow::Cow;

use sb_containers::{BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_edit::SaveFiles;
use sb_io::SoulsFile;
use sb_project::project_model::{containers_game, read_options};
use sb_project::vfs::{FileSystem, VfsPath, WriteReview};
use sb_settings::Settings;

use super::flver0::ModelFile;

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
    game: Game,
    options: ReadOptions,
}

impl Reading {
    pub fn new(game: ProjectType, settings: &Settings) -> Result<Self> {
        let game = containers_game(game)?;
        Ok(Self { game, options: read_options(game, settings) })
    }

    /// A file in a binder or a loose one, with its compression.
    pub fn file<T: SoulsFile>(&self, data: &[u8]) -> Result<(T, DcxType)> {
        Ok(sb_containers::read_file_with(data, &self.options)?)
    }

    pub fn options(&self) -> ReadOptions {
        self.options
    }

    /// The contents without their compression.
    pub fn plain<'a>(&self, data: &'a [u8]) -> Result<Cow<'a, [u8]>> {
        Ok(sb_containers::unwrap_dcx(data, &self.options)?.0)
    }

    pub fn model(&self, game: ProjectType, data: &[u8]) -> Result<ModelFile> {
        ModelFile::read(game, data, &self.options)
    }

    /// Up to Dark Souls Remastered binders have version 3.
    fn is_old(&self) -> bool {
        matches!(self.game, Game::Des | Game::Ds1 | Game::Ds1r)
    }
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
    /// A character binder already converted in memory, before publication.
    pub fn character(binder: Bnd4, compression: DcxType) -> Self {
        Self { binder: AnyBinder::Bnd4(binder), compression }
    }

    /// `None` when it isn't there, or not a binder.
    pub fn read(fs: &dyn FileSystem, path: &VfsPath, reading: &Reading) -> Result<Option<Self>> {
        match FileForm::of(path) {
            FileForm::Loose => Ok(None),
            FileForm::Binder => {
                let Some(data) = fs.try_read(path)? else { return Ok(None) };
                let (binder, compression) = if reading.is_old() {
                    let (binder, compression) = reading.file(&data)?;
                    (AnyBinder::Bnd3(binder), compression)
                } else {
                    let (binder, compression) = reading.file(&data)?;
                    (AnyBinder::Bnd4(binder), compression)
                };
                Ok(Some(Self { binder, compression }))
            }
            FileForm::Split => Self::read_pair(fs, path, &data_path(path)?, reading),
        }
    }

    /// `None` when one of the two isn't there or has nothing in it.
    pub fn read_pair(fs: &dyn FileSystem, header: &VfsPath, data: &VfsPath, reading: &Reading) -> Result<Option<Self>> {
        let (header, data) = loop {
            let (Some(first), Some(second)) = (fs.try_read(header)?, fs.try_read(data)?) else { return Ok(None) };
            // A save writes both, and can do so between the two reads. The old header doesn't fit the new data
            if fs.try_read(header)?.as_ref() == Some(&first) {
                break (first, second);
            }
        };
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

    /// Capture both halves before a read-modify-write. A held save must run through the editor
    /// again so that it records the new sidecar names, mesh sources and collision hashes.
    pub(crate) fn read_for_save(
        files: &SaveFiles,
        path: &VfsPath,
        reading: &Reading,
    ) -> Result<(Option<Self>, WriteReview)> {
        let review = files.files().review_write(&written_paths(path)?)?;
        Ok((Self::read(files.files().fs(), path, reading)?, review))
    }

    /// Writes to the reviewed destinations together, including both files of a split binder.
    pub(crate) fn write_reviewed(&self, files: &SaveFiles, path: &VfsPath, review: WriteReview) -> Result<()> {
        let (header, data) = match &self.binder {
            AnyBinder::Bnd3(binder) => {
                return files.write_reviewed(review, &[(path, &sb_containers::write_file(binder, self.compression)?)])
            }
            AnyBinder::Bnd4(binder) => {
                return files.write_reviewed(review, &[(path, &sb_containers::write_file(binder, self.compression)?)])
            }
            AnyBinder::Bxf3(binder) => binder.write()?,
            AnyBinder::Bxf4(binder) => binder.write()?,
        };
        files.write_reviewed(review, &[(path, &header), (&data_path(path)?, &data)])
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
