use super::VertexFormat;
use half::f16;
use sb_assets::flver::VertexColor;
use sb_io::{Vector2, Vector3, Vector4};

/// All that the vertex formats of models hold. What a format has no place for is left out when it is written.
#[derive(Debug, Clone, Copy)]
pub(super) struct PackedVertex {
    pub position: Vector3,
    pub normal: [i8; 4],
    /// The normal as it was read, for a tangent that comes after it. That can be in another buffer.
    pub read_normal: Vector3,
    pub binormal: [i8; 4],
    pub bitangent: [i8; 4],
    pub color: [u8; 4],
    /// An alpha that takes the place of the color, wherever that comes
    pub fade: Option<u8>,
    pub uvs: [[i16; 2]; 3],
    /// TEXCOORD1 and TEXCOORD2
    pub byte_tex_coords: [[u8; 4]; 2],
    /// TEXCOORD3, as the bits of half floats
    pub half_tex_coord: [u16; 4],
}

impl PackedVertex {
    pub const ZERO: Self = Self {
        position: Vector3::ZERO,
        normal: [0; 4],
        read_normal: Vector3::UNIT_X,
        binormal: [0; 4],
        bitangent: [0; 4],
        color: [0; 4],
        fade: None,
        uvs: [[0; 2]; 3],
        byte_tex_coords: [[0; 4]; 2],
        half_tex_coord: [0; 4],
    };

    /// Before anything of the vertex was read
    pub const EMPTY: Self = Self { bitangent: [0, 0, 0, 127], ..Self::ZERO };

    pub const WHITE: [u8; 4] = [255; 4];

    pub fn set_normal(&mut self, normal: Vector3, w: i32) {
        self.read_normal = normal;
        self.normal = [signed(normal.x), signed(normal.y), signed(normal.z), w as i8];
    }

    /// The shaders call the tangent a bitangent
    pub fn set_tangent(&mut self, tangent: Vector4) {
        let direction = tangent.xyz().normalize();
        self.bitangent = [signed(direction.x), signed(direction.y), signed(direction.z), signed(tangent.w)];
        let binormal = self.read_normal.normalize().cross(direction.normalize()) * tangent.w;
        self.binormal = [signed(binormal.x), signed(binormal.y), signed(binormal.z), 0];
    }

    pub fn set_color(&mut self, color: &VertexColor) {
        self.color = [color.r, color.g, color.b, color.a].map(channel);
    }

    /// Sets the bytes of TEXCOORD1 to 3, counted from 0
    pub fn set_tex_coord(&mut self, slot: usize, bytes: [u8; 4]) {
        match self.byte_tex_coords.get_mut(slot) {
            Some(tex_coord) => *tex_coord = bytes,
            None => self.half_tex_coord = bytes.map(|b| f16::from_f32(f32::from(b) / 255.0).to_bits()),
        }
    }

    /// Puts the column of a cutscene's vertex animation into TEXCOORD3, whose materials don't read it otherwise. As two whole
    /// numbers: half floats don't have all of the columns there are.
    pub fn set_animation_column(&mut self, [low, high, ..]: [u8; 4]) {
        self.half_tex_coord[0] = f16::from(low).to_bits();
        self.half_tex_coord[1] = f16::from(high).to_bits();
    }

    /// Puts TEXCOORD4 into the second UV set, which the meshes of energy effects don't have otherwise
    pub fn set_swelling(&mut self, [x, y, z, w]: [u8; 4]) {
        self.uvs[1] = [i16::from_le_bytes([x, y]), i16::from_le_bytes([z, w])];
    }

    /// A vertex of a SpeedTree model. Its tangent follows U, where that of other models follows V, the other way around.
    pub fn speed_tree(vertex: &SpeedTreeVertex, uv_scale: f32, format: VertexFormat) -> Self {
        let normal = vertex.normal.normalize();
        let along_u = vertex.tangent.normalize();
        let along_v = normal.cross(along_u) * vertex.handedness;
        let mut packed = Self {
            position: vertex.position,
            binormal: [signed(along_u.x), signed(along_u.y), signed(along_u.z), 0],
            bitangent: [signed(along_v.x), signed(along_v.y), signed(along_v.z), signed(-vertex.handedness)],
            ..Self::ZERO
        };
        packed.set_normal(normal, 0);
        packed.uvs[0] = pack_uv(vertex.uv.x, vertex.uv.y, uv_scale);
        if matches!(format, VertexFormat::Uv2 | VertexFormat::Deform) {
            packed.uvs[1] = packed.uvs[0];
        }
        packed
    }

    pub fn write(&self, format: VertexFormat, bytes: &mut Vec<u8>) {
        let uv = |bytes: &mut Vec<u8>, set: usize| self.uvs[set].iter().for_each(|v| bytes.extend(v.to_le_bytes()));
        for value in [self.position.x, self.position.y, self.position.z] {
            bytes.extend(value.to_le_bytes());
        }
        if format == VertexFormat::Sky {
            bytes.extend(self.normal.map(|v| v as u8));
            return;
        }
        uv(bytes, 0);
        for direction in [self.normal, self.binormal, self.bitangent] {
            bytes.extend(direction.map(|v| v as u8));
        }
        bytes.extend(self.fade.map_or(self.color, |alpha| [255, 255, 255, alpha]));
        match format {
            VertexFormat::Uv2 => uv(bytes, 1),
            VertexFormat::Uv3 => {
                uv(bytes, 1);
                uv(bytes, 2);
            }
            VertexFormat::Deform => {
                uv(bytes, 1);
                bytes.extend(self.byte_tex_coords.as_flattened());
                self.half_tex_coord.iter().for_each(|v| bytes.extend(v.to_le_bytes()));
            }
            _ => {}
        }
    }
}

/// What is known of the vertices of a SpeedTree model
pub(super) struct SpeedTreeVertex {
    pub position: Vector3,
    pub uv: Vector2,
    pub normal: Vector3,
    pub tangent: Vector3,
    /// -1, 0 or 1
    pub handedness: f32,
}

/// 0 for 0, unlike `f32::signum`
pub(super) fn sign(value: f32) -> f32 {
    f32::from(i8::from(value > 0.0) - i8::from(value < 0.0))
}

/// Cuts off what is behind the point, and wraps as C# does
fn signed(value: f32) -> i8 {
    (value * 127.0) as i32 as i8
}

/// From 0 to 1 as a byte
pub(super) fn channel(value: f32) -> u8 {
    ((value * 255.0).round_ties_even() as i32).clamp(0, 255) as u8
}

/// A UV beyond what fits is wrapped
pub(super) fn pack_uv(u: f32, v: f32, scale: f32) -> [i16; 2] {
    [u, v].map(|value| (value * scale).round_ties_even() as i32 as i16)
}
