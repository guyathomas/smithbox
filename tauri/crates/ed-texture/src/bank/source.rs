//! TPFs of a container that isn't opened in the editor, to copy them into another one.

use sb_assets::Tpf;
use sb_containers::{unwrap_dcx, BinderFileHeader, DcxType};
use sb_contract::{Result, TaskContext};
use sb_project::vfs::VfsPath;

use super::reading::{Opened, Reader};

/// A binder with TPFs as it is on the disk, whose files are read one by one.
pub struct StoredTpfs {
    reader: Reader,
    opened: Opened,
}

/// A TPF to put into a container, with what the binder it comes from says of it.
#[derive(Debug, Clone)]
pub struct CopiedTpf {
    /// The name in the binder.
    pub name: String,
    pub tpf: Tpf,
    /// Its own compression.
    pub compression: DcxType,
    pub binder_compression: DcxType,
}

impl StoredTpfs {
    pub fn open(cx: &TaskContext, path: &VfsPath) -> Result<Self> {
        let reader = cx.read(Reader::new)?;
        let opened = reader.open(reader.files.fs(), path)?;
        Ok(Self { reader, opened })
    }

    /// All its files.
    pub fn files(&self) -> &[BinderFileHeader] {
        self.opened.headers()
    }

    pub fn read(&self, file: &BinderFileHeader) -> Result<CopiedTpf> {
        let name = file.name.clone().unwrap_or_default();
        let data = self.opened.data_of(file, &self.reader.options)?;
        let (data, compression) = unwrap_dcx(&data, &self.reader.options)?;
        let tpf = self.reader.tpf(&name, &data)?;
        Ok(CopiedTpf { name, tpf, compression, binder_compression: file.compression_type })
    }
}
