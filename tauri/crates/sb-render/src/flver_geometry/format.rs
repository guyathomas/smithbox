use crate::gpu_core::VertexLayout;
use wgpu::VertexFormat as Attribute;

/// How the vertices of a mesh are stored. The attributes of each have the numbers from 0 in the shaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VertexFormat {
    /// A position and a normal
    Sky,
    /// With a UV, a normal, a binormal, a bitangent and a color. All below but the last three start with these.
    Standard,
    Uv2,
    Uv3,
    /// Two UVs, and TEXCOORD1 to 3 for blend weights and vertex animation. TEXCOORD3 has half floats, as it can be a place in the
    /// model.
    Deform,
    /// Of collision and navmeshes: position, normal, color and the corner of the triangle
    Corners,
    PositionColor,
    PositionColorNormal,
}

impl VertexFormat {
    pub const ALL: [Self; 8] = [
        Self::Sky,
        Self::Standard,
        Self::Uv2,
        Self::Uv3,
        Self::Deform,
        Self::Corners,
        Self::PositionColor,
        Self::PositionColorNormal,
    ];

    fn attributes(self) -> &'static [Attribute] {
        use Attribute::{Float16x4, Float32x3, Sint16x2, Sint8x4, Uint8x4, Unorm8x4};
        const DEFORM: [Attribute; 10] =
            [Float32x3, Sint16x2, Sint8x4, Sint8x4, Sint8x4, Uint8x4, Sint16x2, Unorm8x4, Unorm8x4, Float16x4];
        const UV3: [Attribute; 8] = [Float32x3, Sint16x2, Sint8x4, Sint8x4, Sint8x4, Uint8x4, Sint16x2, Sint16x2];
        match self {
            Self::Sky => &[Float32x3, Sint8x4],
            Self::Standard => UV3.split_at(6).0,
            Self::Uv2 => UV3.split_at(7).0,
            Self::Uv3 => &UV3,
            Self::Deform => &DEFORM,
            Self::Corners => &[Float32x3, Sint8x4, Uint8x4, Uint8x4],
            Self::PositionColor => &[Float32x3, Uint8x4],
            Self::PositionColorNormal => &[Float32x3, Uint8x4, Float32x3],
        }
    }

    /// The bytes of one vertex
    pub fn size(self) -> usize {
        self.attributes().iter().map(|a| a.size() as usize).sum()
    }

    /// For [`RenderPipelineDesc`](crate::gpu_core::RenderPipelineDesc)
    pub fn layout(self) -> VertexLayout {
        let mut offset = 0;
        let attribute = |(location, &format): (u32, &Attribute)| {
            let attribute = wgpu::VertexAttribute { format, offset, shader_location: location };
            offset += format.size();
            attribute
        };
        let attributes = (0..).zip(self.attributes()).map(attribute).collect();
        VertexLayout { stride: self.size() as u64, step: wgpu::VertexStepMode::Vertex, attributes }
    }
}
