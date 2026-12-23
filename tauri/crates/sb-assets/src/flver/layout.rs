use crate::util::file_enum;
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

file_enum! {
    /// Format of a vertex property.
    LayoutType: u32 {
        Float1 = 0,
        Float2 = 1,
        Float3 = 2,
        Float4 = 3,
        /// Four bytes.
        Color = 16,
        UByte4 = 17,
        Byte4 = 18,
        UByte4Norm = 19,
        Byte4Norm = 20,
        Short2 = 21,
        Short4 = 22,
        UShort2 = 23,
        UShort4 = 24,
        Short4Norm = 26,
        Half2 = 45,
        Half4 = 46,
        Byte4E = 47,
        /// Edge compression specified by edge members in face sets.
        EdgeCompressed = 240,
    }
}

impl LayoutType {
    /// The size of a value in bytes.
    pub fn size(self) -> i32 {
        match self {
            Self::EdgeCompressed => 1,
            Self::Float1
            | Self::Color
            | Self::UByte4
            | Self::Byte4
            | Self::UByte4Norm
            | Self::Byte4Norm
            | Self::Short2
            | Self::UShort2
            | Self::Byte4E
            | Self::Half2 => 4,
            Self::Float2 | Self::Short4 | Self::UShort4 | Self::Short4Norm | Self::Half4 => 8,
            Self::Float3 => 12,
            Self::Float4 => 16,
        }
    }
}

file_enum! {
    /// Property of a vertex.
    LayoutSemantic: u32 {
        Position = 0,
        BoneWeights = 1,
        /// Bones the vertex is weighted to, indexing the parent mesh's bone indices.
        BoneIndices = 2,
        Normal = 3,
        #[allow(clippy::upper_case_acronyms)]
        UV = 5,
        Tangent = 6,
        Bitangent = 7,
        /// Data used for blending, alpha, etc.
        VertexColor = 10,
    }
}

/// Represents one property of a vertex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutMember {
    /// Combines members of several buffers into a single layout, mostly in edge-compressed PS3 models, whose positions
    /// have to be separate.
    pub stream: i32,
    /// [`LayoutMember::NOT_STORED`] for members a Speedtree model leaves out of the vertex buffer.
    pub special_modifier: i16,
    pub r#type: LayoutType,
    pub semantic: LayoutSemantic,
    /// Which one this is of a semantic that appears more than once, such as UVs.
    pub index: i32,
}

/// C# has none: a new one there always has a type and a semantic.
impl Default for LayoutMember {
    fn default() -> Self {
        Self::new(LayoutType::Float1, LayoutSemantic::Position, 0)
    }
}

impl LayoutMember {
    pub const NOT_STORED: i16 = i16::MIN;

    pub fn new(r#type: LayoutType, semantic: LayoutSemantic, index: i32) -> Self {
        Self { stream: 0, special_modifier: 0, r#type, semantic, index }
    }

    /// The size of the member's value, whether or not it is stored.
    pub fn size(&self) -> i32 {
        self.r#type.size()
    }

    pub fn is_stored(&self) -> bool {
        self.special_modifier != Self::NOT_STORED
    }

    fn read(br: &mut Reader, struct_offset: i32, is_speedtree: bool) -> Result<Self> {
        let (stream, special_modifier) = if is_speedtree {
            let values = (br.read_i16()?.into(), br.read_i16()?);
            // Not always the struct offset in Speedtree models
            br.read_i32()?;
            values
        } else {
            let stream = br.read_i32()?;
            br.assert_i32(&[struct_offset])?;
            (stream, 0)
        };
        Ok(Self {
            stream,
            special_modifier,
            r#type: br.read_u32()?.try_into()?,
            semantic: br.read_u32()?.try_into()?,
            index: br.read_i32()?,
        })
    }

    fn write(&self, bw: &mut Writer, struct_offset: i32, is_speedtree: bool) {
        if is_speedtree {
            bw.write_i16(self.stream as i16);
            bw.write_i16(self.special_modifier);
        } else {
            bw.write_i32(self.stream);
        }
        bw.write_i32(struct_offset);
        bw.write_u32(self.r#type as u32);
        bw.write_u32(self.semantic as u32);
        bw.write_i32(self.index);
    }
}

/// Which properties of a vertex a buffer holds, in what order and format.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferLayout(pub Vec<LayoutMember>);

impl BufferLayout {
    /// The size of one vertex in bytes.
    pub fn size(&self) -> i32 {
        self.0.iter().filter(|m| m.is_stored()).map(LayoutMember::size).sum()
    }

    pub(crate) fn read_members(br: &mut Reader, count: usize, is_speedtree: bool) -> Result<Self> {
        let mut members = Vec::new();
        let mut struct_offset = 0i32;
        for _ in 0..count {
            let member = LayoutMember::read(br, struct_offset, is_speedtree)?;
            struct_offset = struct_offset
                .checked_add(member.size())
                .ok_or_else(|| Error::invalid_data("A buffer layout is too large"))?;
            members.push(member);
        }
        Ok(Self(members))
    }

    pub(crate) fn write_members(&self, bw: &mut Writer, is_speedtree: bool) {
        let mut struct_offset = 0;
        for member in &self.0 {
            member.write(bw, struct_offset, is_speedtree);
            struct_offset += member.size();
        }
    }
}
