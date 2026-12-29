use sb_containers::{DcxType, ReadOptions};
use sb_contract::{Project, ProjectType, Result};
use sb_maps::read::read_options;
use sb_project::{
    project_model::{compress_for_save, save_compression, ProjectModel},
    vfs::Text,
};
use sb_settings::Settings;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Writing {
    game: ProjectType,
    settings: Arc<Settings>,
    pub options: ReadOptions,
    text: Text,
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
        Ok((file, Self { packed: bytes, plain, compression }))
    }

    pub fn pack(&self, writing: &Writing, data: Vec<u8>) -> Result<Vec<u8>> {
        if self.plain.as_ref() == data {
            Ok(self.packed.to_vec())
        } else {
            writing.pack(data, self.compression)
        }
    }
}
