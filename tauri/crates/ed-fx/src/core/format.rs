//! Effects as files: the format that a game has them in, their bytes, and what is needed to read one without the bank.

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use sb_contract::{AppError, InFile, ProjectType, Result};
use sb_fx::ffxdlse::{FfxDlse, FfxGame, FfxSchema};
use sb_fx::fxr1::Fxr1;
use sb_fx::fxr3::{Fxr, FxrGame, FxrSchema};
use sb_fxmodel::fx_model::{DlseEffect, FxEffect, FxFormat, Fxr1Effect, FxrEffect};
use sb_io::SoulsFile;
use sb_settings::Assets;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

/// The effects of one game: their format, and the schema that names what is in them.
#[derive(Debug, Clone)]
pub enum GameFormat {
    Fxr { schema: Arc<FxrSchema>, game: FxrGame },
    Dlse { schema: Arc<FfxSchema>, game: FfxGame },
    Fxr1 { schema: Arc<FfxSchema>, game: FfxGame },
}

impl GameFormat {
    /// Reads the schema that comes with the program.
    pub fn load(game: ProjectType) -> Result<Self> {
        let Some(ffx_game) = ffx_game(game) else {
            let schema = Arc::new(FxrSchema::parse(&read_text(Self::schema_path(game))?)?);
            return Ok(Self::Fxr { schema, game: fxr_game(game) });
        };
        let schema = Arc::new(FfxSchema::parse(&read_text(Self::schema_path(game))?)?);
        Ok(match ffx_game {
            FfxGame::DES | FfxGame::DS2 | FfxGame::DS2S => Self::Dlse { schema, game: ffx_game },
            FfxGame::DS1 | FfxGame::DS1R | FfxGame::BB => Self::Fxr1 { schema, game: ffx_game },
        })
    }

    pub fn schema_path(game: ProjectType) -> PathBuf {
        let is_ffx = ffx_game(game).is_some();
        Assets::path(if is_ffx { "FXR/ffx_schema.json" } else { "FXR/fxr_schema.json" })
    }

    pub fn format(&self) -> FxFormat {
        match self {
            Self::Fxr { .. } => FxFormat::Fxr3,
            Self::Dlse { .. } => FxFormat::Dlse,
            Self::Fxr1 { .. } => FxFormat::Fxr1,
        }
    }

    /// One of the older games, whose binders are of both kinds and number their files in other ways.
    pub fn is_ffx(&self) -> bool {
        !matches!(self, Self::Fxr { .. })
    }

    /// Of the effect files, with the dot.
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Fxr { .. } | Self::Fxr1 { game: FfxGame::BB, .. } => ".fxr",
            Self::Dlse { .. } | Self::Fxr1 { .. } => ".ffx",
        }
    }

    pub fn read(&self, bytes: &[u8], ignore_asserts: bool) -> Result<FxEffect> {
        Ok(match self {
            Self::Fxr { schema, game } => {
                FxrEffect::new(Fxr::from_bytes_with(bytes, ignore_asserts)?, schema.clone(), *game).into()
            }
            Self::Dlse { schema, game } => {
                FxEffect::Dlse(DlseEffect::new(FfxDlse::from_bytes_with(bytes, ignore_asserts)?, schema.clone(), *game))
            }
            Self::Fxr1 { schema, game } => {
                FxEffect::Fxr1(Fxr1Effect::new(Fxr1::from_bytes_with(bytes, ignore_asserts)?, schema.clone(), *game))
            }
        })
    }
}

fn read_text(path: PathBuf) -> Result<String> {
    let text = fs::read_to_string(&path).in_file(&path)?;
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

fn fxr_game(game: ProjectType) -> FxrGame {
    match game {
        ProjectType::DS3 => FxrGame::Ds3,
        ProjectType::SDT => FxrGame::Sdt,
        ProjectType::AC6 => FxrGame::Ac6,
        ProjectType::NR => FxrGame::Nr,
        _ => FxrGame::Er,
    }
}

fn ffx_game(game: ProjectType) -> Option<FfxGame> {
    Some(match game {
        ProjectType::DES => FfxGame::DES,
        ProjectType::DS1 => FfxGame::DS1,
        ProjectType::DS1R => FfxGame::DS1R,
        ProjectType::DS2 => FfxGame::DS2,
        ProjectType::DS2S => FfxGame::DS2S,
        ProjectType::BB => FfxGame::BB,
        _ => return None,
    })
}

/// The bytes of a file, compressed, because the bank has thousands. A copy shares them.
#[derive(Clone, PartialEq, Eq)]
pub struct Packed {
    data: Arc<[u8]>,
    length: usize,
}

impl std::fmt::Debug for Packed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Packed({} bytes)", self.length)
    }
}

impl Packed {
    pub fn new(bytes: &[u8]) -> Self {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        // Writing to memory can't fail
        let data = encoder.write_all(bytes).and_then(|()| encoder.finish()).unwrap_or_default();
        Self { data: data.into(), length: bytes.len() }
    }

    /// The number of bytes of the file.
    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn unpack(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.length);
        DeflateDecoder::new(&*self.data).read_to_end(&mut bytes)?;
        match bytes.len() == self.length {
            true => Ok(bytes),
            false => Err(AppError::internal("The copy of an effect in memory is damaged")),
        }
    }

    pub fn is_same(&self, bytes: &[u8]) -> Result<bool> {
        Ok(self.length == bytes.len() && self.unpack()? == bytes)
    }
}

/// An effect that can be read without the bank, and so without a lock of the project: as it was when this was taken. It
/// costs nothing to have.
#[derive(Debug, Clone)]
pub struct EffectSource {
    pub(super) content: Content,
    pub(super) format: Arc<GameFormat>,
    pub(super) ignore_asserts: bool,
}

#[derive(Debug, Clone)]
pub(super) enum Content {
    Open(Arc<FxEffect>),
    Packed(Packed),
}

impl EffectSource {
    /// The effect itself. Reading it takes some milliseconds unless it was open.
    pub fn read(&self) -> Result<Arc<FxEffect>> {
        match &self.content {
            Content::Open(effect) => Ok(effect.clone()),
            Content::Packed(packed) => Ok(Arc::new(self.format.read(&packed.unpack()?, self.ignore_asserts)?)),
        }
    }

    /// The file as a save would write it, but that a save also completes the lists in it.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        match &self.content {
            Content::Open(effect) => Ok(effect.to_bytes()?),
            Content::Packed(packed) => packed.unpack(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_bytes_come_back() {
        for bytes in [vec![], vec![7], b"effect".repeat(5000)] {
            let packed = Packed::new(&bytes);
            assert_eq!((packed.len(), packed.unpack().unwrap()), (bytes.len(), bytes.clone()));
            assert!(packed.is_same(&bytes).unwrap());
            assert!(!packed.is_same(&[bytes, vec![0]].concat()).unwrap());
        }
        let packed = Packed { data: Arc::from([1, 2, 3]), length: 3 };
        assert!(packed.unpack().is_err());
    }

    #[test]
    fn every_game_has_a_schema() {
        for game in ProjectType::GAMES {
            let format = GameFormat::load(game).unwrap();
            let is_old_name = matches!(game.folder(), "DES" | "DS1" | "DS1R" | "DS2" | "DS2S");
            assert_eq!(format.extension() == ".ffx", is_old_name, "{game:?}");
        }
    }
}
