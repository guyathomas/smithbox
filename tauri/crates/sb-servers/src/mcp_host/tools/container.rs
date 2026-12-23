//! Files inside of a file: a binder, or a TPF (`FileContainerReader.cs`).

use std::borrow::Cow;
use std::ops::Deref;

use hyper::body::Bytes;
use sb_assets::Tpf;
use sb_containers::binder::{Bnd3Reader, Bnd4Reader, Bxf3Reader, Bxf4Reader};
use sb_containers::{unwrap_dcx, BinderFileHeader, BinderReader, DcxType, ReadOptions};
use sb_contract::AppError;
use sb_io::SoulsFile;

use super::super::tool::ToolResult;

/// Reads the file beside another, which has the data to its header. `None` when there is none.
pub type Sibling<'a> = &'a dyn Fn(&str) -> ToolResult<Option<Bytes>>;

pub struct Container {
    pub kind: &'static str,
    pub format: &'static str,
    pub names: Vec<String>,
    read: Read,
}

type Read = Box<dyn Fn(usize) -> ToolResult<Vec<u8>>>;

impl Container {
    /// By its first bytes.
    pub fn is_one(data: &[u8]) -> bool {
        matches!(data.get(..4), Some(b"BND3" | b"BND4" | b"BHF3" | b"BHF4" | b"TPF\0"))
    }

    /// `None` when it isn't one. The data is decompressed already. `name` is to find the file with the data to a header.
    pub fn open(data: Bytes, name: &str, sibling: Sibling, options: &ReadOptions) -> ToolResult<Option<Self>> {
        let container = match data.get(..4) {
            Some(b"BND3") => Self::of("BND3", Bnd3Reader::new(data.into(), options)?, |binder| &binder.files),
            Some(b"BND4") => Self::of("BND4", Bnd4Reader::new(data.into(), options)?, |binder| &binder.files),
            Some(b"BHF3") => {
                let reader = Bxf3Reader::new(&data, data_of(name, sibling)?.into(), options)?;
                Self::of("BHF3", reader, |binder| &binder.files)
            }
            Some(b"BHF4") => {
                let reader = Bxf4Reader::new(&data, data_of(name, sibling)?.into(), options)?;
                Self::of("BHF4", reader, |binder| &binder.files)
            }
            Some(b"TPF\0") => {
                Tpf::from_bytes(&data)?;
                // The C# program doesn't list the textures either
                let read = |_| Err(AppError::not_found("A texture has no file").into());
                Self { kind: "Tpf", format: "TPF", names: Vec::new(), read: Box::new(read) }
            }
            _ => return Ok(None),
        };
        Ok(Some(container))
    }

    fn of<B: 'static>(
        format: &'static str,
        reader: BinderReader<B>,
        files: impl Fn(&B) -> &Vec<BinderFileHeader>,
    ) -> Self {
        let files = files(reader.deref()).clone();
        let names = files.iter().map(|file| file.name.clone().unwrap_or_default()).collect();
        let read = move |index: usize| Ok(reader.read_file(&files[index])?.into_owned());
        Self { kind: "Binder", format, names, read: Box::new(read) }
    }

    fn find(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.names.iter().position(|other| other.to_lowercase() == name)
    }

    /// The file with the names from the outermost container inwards, with `|` between them. `None` when one isn't there,
    /// or isn't a container.
    pub fn read(&self, key: &str, options: &ReadOptions) -> ToolResult<Option<Vec<u8>>> {
        let (name, rest) = key.split_once('|').map_or((key, None), |(name, rest)| (name, Some(rest)));
        let Some(index) = self.find(name) else { return Ok(None) };
        let data = (self.read)(index)?;
        let Some(rest) = rest else { return Ok(Some(data)) };
        let sibling = |path: &str| {
            let wanted = file_name(path).to_lowercase();
            let index = self.names.iter().position(|other| file_name(other).to_lowercase() == wanted);
            index.map(|index| Ok((self.read)(index)?.into())).transpose()
        };
        let (data, _) = unpacked(data.into(), options)?;
        match Self::open(data, &self.names[index], &sibling, options)? {
            Some(inner) => inner.read(rest, options),
            None => Ok(None),
        }
    }
}

/// What is in it when it is compressed.
pub fn unpacked(data: Bytes, options: &ReadOptions) -> ToolResult<(Bytes, DcxType)> {
    Ok(match unwrap_dcx(&data, options)? {
        (Cow::Owned(unpacked), kind) => (unpacked.into(), kind),
        (Cow::Borrowed(_), kind) => (data, kind),
    })
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// The data to a header: `x.tpfbdt` to `x.tpfbhd`.
fn data_of(header: &str, sibling: Sibling) -> ToolResult<Bytes> {
    let folder = header.len() - file_name(header).len();
    let start = header.to_ascii_lowercase().rfind("bhd").filter(|start| *start >= folder);
    let path = start.map(|start| format!("{}bdt{}", &header[..start], &header[start + 3..]));
    let data = path.as_deref().map(sibling).transpose()?.flatten();
    data.ok_or_else(|| {
        AppError::not_found(format!("Data file for {header} not found: {}", path.as_deref().unwrap_or_default())).into()
    })
}

#[cfg(test)]
mod tests {
    use sb_containers::{BinderFile, Bnd4};

    use super::*;

    fn none(_: &str) -> ToolResult<Option<Bytes>> {
        Ok(None)
    }

    #[test]
    fn what_isnt_a_container_and_what_is_broken() {
        let options = ReadOptions::default();
        for data in [&b""[..], b"BND", b"\0\0\0\0\0", b"function"] {
            assert!(Container::open(Bytes::from_static(data), "/a", &none, &options).unwrap().is_none());
        }
        for data in [&b"BND3"[..], b"BND4\x01\x02", b"TPF\0", b"BHF4\0\0"] {
            assert!(Container::open(Bytes::from_static(data), "/a.tpfbhd", &none, &options).is_err());
        }
        let error = data_of("/bhd/a", &none).unwrap_err();
        assert_eq!(error.to_string(), "Data file for /bhd/a not found: ");
        let error = data_of("/map/a.TPFBHD.dcx", &none).unwrap_err();
        assert_eq!(error.to_string(), "Data file for /map/a.TPFBHD.dcx not found: /map/a.TPFbdt.dcx");
    }

    #[test]
    fn a_file_in_a_file() {
        let options = ReadOptions::default();
        let binder = |name: &str, data: &[u8]| {
            let file = BinderFile { name: Some(name.to_owned()), bytes: data.to_vec(), ..BinderFile::default() };
            Bnd4 { files: vec![file], ..Bnd4::default() }.to_bytes().unwrap()
        };
        let outer = binder(r"N:\inner.bnd", &binder("Deep.txt", b"deep"));
        let container = Container::open(outer.into(), "/outer.bnd", &none, &options).unwrap().unwrap();
        assert_eq!(container.read(r"n:\INNER.bnd|deep.TXT", &options).unwrap().unwrap(), b"deep");
        for missing in ["", "|", "deep.txt", r"N:\inner.bnd|", r"N:\inner.bnd|Deep.txt|x"] {
            assert!(container.read(missing, &options).unwrap().is_none(), "{missing}");
        }
    }
}
