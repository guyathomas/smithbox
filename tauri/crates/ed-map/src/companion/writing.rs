use sb_containers::{DcxType, ReadOptions};
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_edit::SaveFiles;
use sb_maps::read::read_options;
use sb_project::{
    project_model::{compress_for_save, save_compression, ProjectModel},
    vfs::{Text, VfsPath},
};
use sb_settings::Settings;
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// The exact packed bytes the editor last read or published. A missing member
/// is distinct from an empty member. Keep the full binder out of edit history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Fingerprint(Option<[u8; 32]>);

impl Fingerprint {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Some(Sha256::digest(bytes).into()))
    }

    pub fn is_missing(self) -> bool {
        self.0.is_none()
    }

    pub fn changed(text: &Text, name: &str) -> AppError {
        AppError::conflict(text("MAP_Companion_File_Changed", &[name]))
    }

    pub fn check(self, actual: Option<&[u8]>, text: &Text, name: &str) -> Result<()> {
        if self != actual.map(Self::of).unwrap_or_default() {
            return Err(Self::changed(text, name));
        }
        Ok(())
    }
}

/// Shared by all the undo states of a file, updated only after its write succeeds.
pub(crate) type SavedBytes = Arc<parking_lot::Mutex<Fingerprint>>;

#[derive(Clone)]
pub(super) struct Writing {
    game: ProjectType,
    settings: Arc<Settings>,
    pub options: ReadOptions,
    pub(super) text: Text,
}

impl Writing {
    pub fn new(project: &Project) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let settings = project.shared.get::<Settings>();
        let options = read_options(game, &settings);
        let text = sb_core::app_host::text(&project.shared);
        Ok(Self { game, settings, options, text })
    }

    pub fn pack(&self, data: Vec<u8>, compression: DcxType) -> Result<Vec<u8>> {
        compress_for_save(data, save_compression(self.game, &self.settings, compression), &self.text)
    }
}

/// If an undo restores the source bytes, use its original DCX stream as well. Recompressing
/// the same file with Oodle would change it byte-for-byte.
pub(super) struct Original {
    packed: Arc<[u8]>,
    plain: Arc<[u8]>,
    compression: DcxType,
    pub saved: SavedBytes,
}

impl Original {
    pub fn compression(&self) -> DcxType {
        self.compression
    }

    pub fn read<T: sb_io::SoulsFile>(bytes: Arc<[u8]>, options: &ReadOptions) -> Result<(T, Self)> {
        let (plain, compression) = sb_containers::unwrap_dcx(&bytes, options)?;
        let plain = match plain {
            std::borrow::Cow::Borrowed(_) => bytes.clone(),
            std::borrow::Cow::Owned(v) => v.into(),
        };
        let mut reader = sb_io::Reader::new(false, &plain);
        reader.ignore_asserts = options.ignore_asserts;
        let file = T::read_from(&mut reader)?;
        let saved = Arc::new(parking_lot::Mutex::new(Fingerprint::of(&bytes)));
        Ok((file, Self { packed: bytes, plain, compression, saved }))
    }

    pub fn write(&self, files: &SaveFiles, path: &VfsPath, writing: &Writing, data: Vec<u8>) -> Result<()> {
        let review = files.files().review_write(std::slice::from_ref(path))?;
        let current = files.files().fs().try_read(path)?;
        self.saved.lock().check(current.as_deref(), &writing.text, path.as_str())?;
        let bytes = self.pack(writing, data)?;
        files.write_reviewed(review, &[(path, &bytes)])?;
        *self.saved.lock() = Fingerprint::of(&bytes);
        Ok(())
    }

    pub fn pack(&self, writing: &Writing, data: Vec<u8>) -> Result<Vec<u8>> {
        if self.plain.as_ref() == data {
            Ok(self.packed.to_vec())
        } else {
            writing.pack(data, self.compression)
        }
    }
}
