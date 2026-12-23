//! Binary FBX.
//!
//! A magic of 23 bytes and the version, then the nodes, then a footer. A node has its end offset, the number and the
//! length of its values (32 bits each, or 64 from version 7500 on), its name, the values (a character for the type and
//! the data), its child nodes and an end marker of zeros. Such a marker ends the top level, too.

use crate::document::{FbxDocument, MAX_DEPTH};
use crate::node::{FbxNode, FbxProperty, FbxValue};
use crate::zlib;
use sb_io::{Error, Reader, Result};

const MAGIC: &[u8; 23] = b"Kaydara FBX Binary  \0\x1A\0";

/// Magic and version.
const HEADER_LENGTH: usize = 27;

/// The footer's id in files of Blender, which the FBX SDK accepts.
const FOOTER_ID: [u8; 16] =
    [0xFA, 0xBC, 0xAB, 0x09, 0xD0, 0xC8, 0xD4, 0x66, 0xB1, 0x76, 0xFB, 0x83, 0x1C, 0xF7, 0x26, 0x7E];

/// The last bytes of every binary file.
const FOOTER_MAGIC: [u8; 16] =
    [0xF8, 0x5A, 0x8C, 0x6A, 0xDE, 0xF5, 0xD9, 0x7E, 0xEC, 0xE9, 0x0C, 0xE3, 0x75, 0x8F, 0x29, 0x0B];

/// Arrays of this many bytes are compressed if they don't say themselves.
const COMPRESS_FROM: usize = 128;

pub fn has_magic(data: &[u8]) -> bool {
    data.len() >= HEADER_LENGTH && data.starts_with(MAGIC)
}

/// Whether offsets have 64 bits.
fn is_wide(version: i32) -> bool {
    version >= 7500
}

/// Whether the FBX SDK and Blender write an end marker for the node.
fn needs_end_marker(node: &FbxNode) -> bool {
    !node.children.is_empty() || node.properties.is_empty() || node.empty_body
}

pub fn read(data: &[u8]) -> Result<FbxDocument> {
    let mut br = Reader::new(false, data);
    br.set_position(MAGIC.len() as i64);
    let version = br.read_u32()? as i32;
    let mut reader = NodeReader { br, wide: is_wide(version), unusual_end_markers: 0 };

    let mut nodes = Vec::new();
    while let Some(node) = reader.read_node(0)? {
        nodes.push(node);
    }
    let footer = &data[reader.br.position() as usize..];
    Ok(FbxDocument {
        version,
        is_binary: true,
        nodes,
        footer_id: footer.first_chunk().copied(),
        unusual_end_markers: reader.unusual_end_markers,
    })
}

struct NodeReader<'a> {
    br: Reader<'a>,
    wide: bool,
    unusual_end_markers: usize,
}

impl NodeReader<'_> {
    fn read_offset(&mut self) -> Result<i64> {
        if self.wide {
            self.br.read_i64()
        } else {
            self.br.read_u32().map(i64::from)
        }
    }

    /// The next node, or None at an end marker.
    fn read_node(&mut self, depth: usize) -> Result<Option<FbxNode>> {
        let start = self.br.position();
        let (end, count, length) = (self.read_offset()?, self.read_offset()?, self.read_offset()?);
        let name_length = self.br.read_u8()?;
        if (end, count, length, name_length) == (0, 0, 0, 0) {
            return Ok(None);
        }
        if depth == MAX_DEPTH {
            return Err(Error::invalid_data(format!("Nodes of a binary FBX are nested more than {MAX_DEPTH} deep.")));
        }

        let mut node = FbxNode::new(String::from_utf8_lossy(self.br.read_bytes(name_length.into())?));
        let error =
            |name: &str, what: String| Error::invalid_data(format!("Binary FBX: node {name} at {start} {what}"));

        let values_start = self.br.position();
        for _ in 0..count {
            node.properties.push(self.read_property()?);
        }
        let values_length = self.br.position() - values_start;
        if values_length != length {
            return Err(error(
                &node.name,
                format!("has {values_length} bytes of values, but its header says {length}"),
            ));
        }

        let mut has_marker = false;
        while !has_marker && self.br.position() < end {
            match self.read_node(depth + 1)? {
                Some(child) => node.children.push(child),
                None => has_marker = true,
            }
        }
        if !has_marker && !node.children.is_empty() {
            return Err(error(&node.name, "has no end marker".into()));
        }
        if self.br.position() != end {
            let position = self.br.position();
            return Err(error(&node.name, format!("ends at {position}, but its header says {end}")));
        }

        node.empty_body = has_marker && node.children.is_empty() && !node.properties.is_empty();
        self.unusual_end_markers += usize::from(has_marker != needs_end_marker(&node));
        Ok(Some(node))
    }

    fn read_property(&mut self) -> Result<FbxProperty> {
        let br = &mut self.br;
        let value = match br.read_u8()? {
            b'C' => FbxValue::Bool(br.read_u8()?),
            b'Y' => FbxValue::Int16(br.read_i16()?),
            b'I' => FbxValue::Int32(br.read_i32()?),
            b'L' => FbxValue::Int64(br.read_i64()?),
            b'F' => FbxValue::Float(br.read_f32()?),
            b'D' => FbxValue::Double(br.read_f64()?),
            b'S' => FbxValue::String(String::from_utf8_lossy(self.read_sized()?).into_owned()),
            b'R' => FbxValue::Raw(self.read_sized()?.to_vec()),
            b'b' => return self.read_array(|bytes: [u8; 1]| bytes[0], FbxValue::BoolArray),
            b'i' => return self.read_array(i32::from_le_bytes, FbxValue::Int32Array),
            b'l' => return self.read_array(i64::from_le_bytes, FbxValue::Int64Array),
            b'f' => return self.read_array(f32::from_le_bytes, FbxValue::FloatArray),
            b'd' => return self.read_array(f64::from_le_bytes, FbxValue::DoubleArray),
            other => {
                let (kind, position) = (char::from(other), br.position() - 1);
                return Err(Error::invalid_data(format!("Binary FBX: unknown type of value '{kind}' at {position}")));
            }
        };
        Ok(value.into())
    }

    fn read_sized(&mut self) -> Result<&[u8]> {
        let length = self.br.read_u32()?;
        self.br.read_bytes(length as usize)
    }

    fn read_array<T, const N: usize>(
        &mut self,
        element: impl Fn([u8; N]) -> T,
        make: impl Fn(Vec<T>) -> FbxValue,
    ) -> Result<FbxProperty> {
        let (count, encoding) = (self.br.read_u32()? as usize, self.br.read_u32()?);
        let stored = self.read_sized()?;
        let size = count
            .checked_mul(N)
            .filter(|&size| size <= i32::MAX as usize)
            .ok_or_else(|| Error::invalid_data(format!("Binary FBX: an array of {count} values is too large")))?;
        let elements = |bytes: &[u8]| bytes.as_chunks().0.iter().map(|&bytes| element(bytes)).collect();
        let values = match encoding {
            0 if stored.len() == size => elements(stored),
            0 => {
                let length = stored.len();
                let message = format!("Binary FBX: an array of {count} values has {length} bytes, not {size}");
                return Err(Error::invalid_data(message));
            }
            1 => elements(&zlib::decompress(stored, size)?),
            _ => return Err(Error::invalid_data(format!("Binary FBX: unknown encoding {encoding} of an array"))),
        };
        Ok(FbxProperty { value: make(values), compressed: Some(encoding == 1) })
    }
}

pub fn write(document: &FbxDocument, version: i32) -> Result<Vec<u8>> {
    let mut writer = NodeWriter { out: MAGIC.to_vec(), wide: is_wide(version) };
    writer.out.extend(version.to_le_bytes());
    for node in &document.nodes {
        writer.write_node(node, 0)?;
    }
    writer.write_end_marker();
    let mut out = writer.out;
    write_footer(&mut out, version, document.footer_id.as_ref().unwrap_or(&FOOTER_ID));
    Ok(out)
}

/// The id, zeros up to a multiple of 16 bytes (5 to 20 of them), the version, more zeros and the closing magic.
fn write_footer(out: &mut Vec<u8>, version: i32, id: &[u8; 16]) {
    out.extend(id);
    out.extend([0; 4]);
    let padding = 16 - out.len() % 16;
    out.extend(std::iter::repeat_n(0, padding));
    out.extend(version.to_le_bytes());
    out.extend([0; 120]);
    out.extend(FOOTER_MAGIC);
}

struct NodeWriter {
    out: Vec<u8>,
    wide: bool,
}

impl NodeWriter {
    fn write_node(&mut self, node: &FbxNode, depth: usize) -> Result<()> {
        let name = &node.name;
        if depth == MAX_DEPTH {
            return Err(Error::invalid_operation(format!("FBX nodes can't be nested more than {MAX_DEPTH} deep.")));
        }
        let name_length = u8::try_from(name.len())
            .map_err(|_| Error::invalid_operation(format!("The FBX node name {name} is longer than 255 bytes.")))?;

        let header = self.out.len();
        self.out.resize(header + 3 * self.offset_size(), 0);
        self.out.push(name_length);
        self.out.extend(name.as_bytes());

        let values_start = self.out.len();
        for property in &node.properties {
            self.write_property(property)?;
        }
        let values_length = self.out.len() - values_start;

        if needs_end_marker(node) {
            for child in &node.children {
                self.write_node(child, depth + 1)?;
            }
            self.write_end_marker();
        }

        let end = self.out.len();
        self.fill_header(header, [end, node.properties.len(), values_length])
    }

    fn offset_size(&self) -> usize {
        if self.wide {
            8
        } else {
            4
        }
    }

    fn fill_header(&mut self, position: usize, values: [usize; 3]) -> Result<()> {
        let size = self.offset_size();
        for (slot, value) in self.out[position..].chunks_exact_mut(size).zip(values) {
            let bytes = (value as u64).to_le_bytes();
            if bytes[size..].iter().any(|&b| b != 0) {
                return Err(Error::invalid_operation("An FBX file over 4 GB needs version 7500 or later."));
            }
            slot.copy_from_slice(&bytes[..size]);
        }
        Ok(())
    }

    fn write_end_marker(&mut self) {
        let length = 3 * self.offset_size() + 1;
        self.out.extend(std::iter::repeat_n(0, length));
    }

    fn write_property(&mut self, property: &FbxProperty) -> Result<()> {
        let out = &mut self.out;
        out.push(property.value.type_code());
        match &property.value {
            FbxValue::Bool(v) => out.push(*v),
            FbxValue::Int16(v) => out.extend(v.to_le_bytes()),
            FbxValue::Int32(v) => out.extend(v.to_le_bytes()),
            FbxValue::Int64(v) => out.extend(v.to_le_bytes()),
            FbxValue::Float(v) => out.extend(v.to_le_bytes()),
            FbxValue::Double(v) => out.extend(v.to_le_bytes()),
            FbxValue::String(v) => return self.write_sized(v.as_bytes()),
            FbxValue::Raw(v) => return self.write_sized(v),
            FbxValue::BoolArray(v) => return self.write_array(property, v.iter().map(|&v| [v])),
            FbxValue::Int32Array(v) => return self.write_array(property, v.iter().map(|v| v.to_le_bytes())),
            FbxValue::Int64Array(v) => return self.write_array(property, v.iter().map(|v| v.to_le_bytes())),
            FbxValue::FloatArray(v) => return self.write_array(property, v.iter().map(|v| v.to_le_bytes())),
            FbxValue::DoubleArray(v) => return self.write_array(property, v.iter().map(|v| v.to_le_bytes())),
        }
        Ok(())
    }

    fn write_length(&mut self, length: usize) -> Result<()> {
        let length = u32::try_from(length)
            .map_err(|_| Error::invalid_operation("A value of an FBX file can't be larger than 4 GB."))?;
        self.out.extend(length.to_le_bytes());
        Ok(())
    }

    fn write_sized(&mut self, bytes: &[u8]) -> Result<()> {
        self.write_length(bytes.len())?;
        self.out.extend(bytes);
        Ok(())
    }

    fn write_array<const N: usize>(
        &mut self,
        property: &FbxProperty,
        elements: impl ExactSizeIterator<Item = [u8; N]>,
    ) -> Result<()> {
        let count = elements.len();
        let compress = property.compressed.unwrap_or(count * N >= COMPRESS_FROM);
        let mut bytes = Vec::with_capacity(count * N);
        bytes.extend(elements.flatten());
        if compress {
            bytes = zlib::compress(&bytes)?;
        }
        self.write_length(count)?;
        self.out.extend(u32::from(compress).to_le_bytes());
        self.write_sized(&bytes)
    }
}
