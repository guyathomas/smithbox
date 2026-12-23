//! Reading the containers of the games.

use std::borrow::Cow;
use std::ops::ControlFlow;

use sb_containers::{
    unwrap_dcx, BinderFile, BinderFileHeader, Bnd3, Bnd3Reader, Bnd4, Bnd4Reader, DcxType, ReadOptions,
};
use sb_contract::{ProjectType, Result};
use sb_io::SoulsFile;
use sb_project::project_model::{containers_game, read_options};
use sb_settings::Settings;

/// How the containers of a game are read, with the settings for damaged ones.
#[derive(Debug, Clone, Copy)]
pub struct Containers {
    game: ProjectType,
    pub options: ReadOptions,
}

/// A binder of either kind.
pub enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

impl Containers {
    pub fn new(game: ProjectType, settings: &Settings) -> Result<Self> {
        Ok(Self { game, options: read_options(containers_game(game)?, settings) })
    }

    /// Whether the containers of the game are BND3 and BXF3. Those of the later ones are BND4 and BXF4.
    pub fn are_old(&self) -> bool {
        matches!(self.game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R)
    }

    /// A binder and its compression.
    pub fn read(&self, data: &[u8], is_old: bool) -> Result<(AnyBinder, DcxType)> {
        Ok(if is_old {
            let (binder, compression) = sb_containers::read_file_with(data, &self.options)?;
            (AnyBinder::Bnd3(binder), compression)
        } else {
            let (binder, compression) = sb_containers::read_file_with(data, &self.options)?;
            (AnyBinder::Bnd4(binder), compression)
        })
    }
}

impl AnyBinder {
    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
        }
    }

    /// Without compression.
    pub fn write(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Bnd3(binder) => binder.to_bytes()?,
            Self::Bnd4(binder) => binder.to_bytes()?,
        })
    }
}

/// A kind of file to look for in containers.
pub struct Wanted {
    /// Whether decompressed data is one.
    pub is_one: fn(&[u8]) -> bool,
    /// Of its files in binders, in lower case.
    pub extension: &'static str,
}

/// What [`Containers::each_file`] calls with the name and the decompressed data of a file. A file outside of a binder has no
/// name.
pub type OnFile<'a> = &'a mut dyn FnMut(&str, &[u8]) -> ControlFlow<()>;

impl Containers {
    /// Goes through the files of one kind in a container: itself if it is one, else those in the binder and in the binders in
    /// that. One that can't be decompressed is left out. After an error in the container `found` was called for what came
    /// before.
    pub fn each_file(&self, data: &[u8], wanted: &Wanted, found: OnFile) -> Result<ControlFlow<()>> {
        self.search(data, wanted, found, true)
    }

    fn search(&self, data: &[u8], wanted: &Wanted, found: OnFile, is_outer: bool) -> Result<ControlFlow<()>> {
        let (data, _) = unwrap_dcx(data, &self.options)?;
        if (wanted.is_one)(&data) {
            return Ok(found("", &data));
        }
        match data.get(..4) {
            Some(b"BND4") => {
                let reader = Bnd4Reader::new(data.into_owned(), &self.options)?;
                self.in_binder(&reader.files, |file| Ok(reader.read_file(file)?), wanted, found, is_outer)
            }
            Some(b"BND3") => {
                let reader = Bnd3Reader::new(data.into_owned(), &self.options)?;
                self.in_binder(&reader.files, |file| Ok(reader.read_file(file)?), wanted, found, is_outer)
            }
            _ => Ok(ControlFlow::Continue(())),
        }
    }

    fn in_binder<'a>(
        &self,
        files: &[BinderFileHeader],
        read: impl Fn(&BinderFileHeader) -> Result<Cow<'a, [u8]>>,
        wanted: &Wanted,
        found: OnFile,
        is_outer: bool,
    ) -> Result<ControlFlow<()>> {
        for file in files {
            let name = file.name.as_deref().unwrap_or_default();
            let lower = name.to_ascii_lowercase();
            let pure = lower.strip_suffix(".dcx").unwrap_or(&lower);
            let flow = if pure.ends_with(wanted.extension) {
                let data = read(file)?;
                match unwrap_dcx(&data, &self.options) {
                    Ok((data, _)) => found(name, &data),
                    Err(_) => ControlFlow::Continue(()),
                }
            } else if is_outer && pure.ends_with("bnd") {
                self.search(&read(file)?, wanted, found, false)?
            } else {
                ControlFlow::Continue(())
            };
            if flow.is_break() {
                return Ok(flow);
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}
