use super::{LayoutMember, LayoutSemantic as Semantic, LayoutType as Type};
use sb_io::{Error, Reader, Result, Vector2, Vector3, Vector4, Writer};
use serde::{Deserialize, Serialize};

/// A vertex color with components typically from 0 to 1; some models have negative or larger ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct VertexColor {
    pub a: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

/// A single point in a mesh.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub position: Vector3,
    /// Weight of the vertex's attachment to bones.
    pub bone_weights: [f32; 4],
    /// Bones the vertex is weighted to, indexing the parent mesh's bone indices.
    pub bone_indices: [i32; 4],
    pub normal: Vector3,
    /// Fourth component of the normal, not turned into a float; the bone index of a vertex bound to a single bone.
    pub normal_w: i32,
    pub uvs: Vec<Vector3>,
    /// Vectors pointing perpendicular to the normal.
    pub tangents: Vec<Vector4>,
    /// Vector pointing perpendicular to the normal and tangent.
    pub bitangent: Vector4,
    /// Data used for alpha, blending, etc.
    pub colors: Vec<VertexColor>,
}

/// How many UVs, tangents and colors have been written, so that they are split across a mesh's buffers. Every vertex
/// of a mesh has the same count per buffer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WriteQueue {
    uv: usize,
    tangent: usize,
    color: usize,
}

fn next<T: Copy>(list: &[T], position: &mut usize, what: &str) -> Result<T> {
    let value = list.get(*position).copied().ok_or_else(|| {
        Error::invalid_operation(format!("A vertex has fewer {what} ({}) than its buffer layouts", list.len()))
    })?;
    *position += 1;
    Ok(value)
}

impl Vertex {
    /// Reads the members of a layout. Integer UVs are divided by the factor, which depends on the game.
    pub fn read(&mut self, br: &mut Reader, layout: &[LayoutMember], uv_factor: f32) -> Result<()> {
        for member in layout.iter().filter(|m| m.is_stored()) {
            match (member.semantic, member.r#type) {
                (Semantic::Position, Type::Float3) => self.position = br.read_vector3()?,
                (Semantic::Position, Type::Float4) => {
                    self.position = br.read_vector3()?;
                    br.assert_f32(&[0.0])?;
                }

                (Semantic::BoneWeights, Type::Color) => self.bone_weights = read_four(br, read_sbyte_norm)?,
                (Semantic::BoneWeights, Type::UByte4Norm) => {
                    self.bone_weights = read_four(br, |br| Ok(f32::from(br.read_u8()?) / 255.0))?
                }
                (Semantic::BoneWeights, Type::Short4) => {
                    self.bone_weights = read_four(br, |br| Ok(f32::from(br.read_u16()? ^ 0x8000) / 65535.0))?
                }
                (Semantic::BoneWeights, Type::Short4Norm) => self.bone_weights = read_four(br, read_short_norm)?,

                (Semantic::BoneIndices, Type::UByte4 | Type::Byte4 | Type::Byte4E) => {
                    self.bone_indices = read_four(br, |br| Ok(br.read_u8()?.into()))?
                }
                (Semantic::BoneIndices, Type::UShort2) => {
                    self.bone_indices[0] = br.read_u16()?.into();
                    self.bone_indices[1] = br.read_u16()?.into();
                }
                (Semantic::BoneIndices, Type::UShort4) => {
                    self.bone_indices = read_four(br, |br| Ok(br.read_u16()?.into()))?
                }

                (Semantic::Normal, Type::Float3) => self.normal = br.read_vector3()?,
                (Semantic::Normal, Type::Float4) => {
                    self.normal = br.read_vector3()?;
                    let w = br.read_f32()?;
                    self.normal_w = w as i32;
                    if w != self.normal_w as f32 {
                        return Err(Error::invalid_data(format!("Float4 Normal W was not a whole number: {w}")));
                    }
                }
                (Semantic::Normal, Type::Color | Type::UByte4 | Type::UByte4Norm | Type::Byte4E) => {
                    self.normal = read_xyz(br, read_byte_norm)?;
                    self.normal_w = br.read_u8()?.into();
                }
                (Semantic::Normal, Type::Byte4) => {
                    self.normal_w = br.read_u8()?.into();
                    let Vector3 { x: z, y, z: x } = read_xyz(br, read_sbyte_norm)?;
                    self.normal = Vector3::new(x, y, z);
                }
                (Semantic::Normal, Type::Short4Norm) => {
                    self.normal = read_xyz(br, read_short_norm)?;
                    self.normal_w = br.read_i16()?.into();
                }
                (Semantic::Normal, Type::Half4) => {
                    self.normal = read_xyz(br, |br| Ok((i32::from(br.read_u16()?) - 32767) as f32 / 32767.0))?;
                    self.normal_w = br.read_i16()?.into();
                }
                (Semantic::Normal, Type::UShort4) => {
                    // Armored Core VI
                    self.normal = read_xyz(br, |br| Ok(f32::from(br.read_i16()?) / 127.0 - 1.0))?;
                    self.normal_w = br.read_i16()?.into();
                }

                (Semantic::UV, Type::Float2) => self.uvs.push(read_float_uv(br)?),
                (Semantic::UV, Type::Float3) => self.uvs.push(br.read_vector3()?),
                (Semantic::UV, Type::Float4) => {
                    self.uvs.push(read_float_uv(br)?);
                    self.uvs.push(read_float_uv(br)?);
                }
                (Semantic::UV, Type::Color | Type::UByte4 | Type::Byte4 | Type::Short2 | Type::Half2) => {
                    self.uvs.push(read_short_uv(br, uv_factor)?)
                }
                (Semantic::UV, Type::Short4 | Type::Half4) => {
                    self.uvs.push(read_short_uv(br, uv_factor)?);
                    self.uvs.push(read_short_uv(br, uv_factor)?);
                }
                (Semantic::UV, Type::UByte4Norm) => {
                    self.uvs.push(read_byte_uv(br)?);
                    self.uvs.push(read_byte_uv(br)?);
                }

                (Semantic::Tangent, Type::Float4) => self.tangents.push(br.read_vector4()?),
                (Semantic::Tangent, Type::Color | Type::UByte4 | Type::UByte4Norm | Type::Byte4E) => {
                    self.tangents.push(read_xyzw(br, read_byte_norm)?)
                }
                (Semantic::Tangent, Type::Byte4Norm) => {
                    let Vector4 { x: w, y: z, z: y, w: x } = read_xyzw(br, read_sbyte_norm)?;
                    self.tangents.push(Vector4::new(x, y, z, w));
                }
                (Semantic::Tangent, Type::Short4Norm) => self.tangents.push(read_xyzw(br, read_short_norm)?),

                (Semantic::Bitangent, Type::Color | Type::UByte4 | Type::UByte4Norm | Type::Byte4E) => {
                    self.bitangent = read_xyzw(br, read_byte_norm)?
                }

                (Semantic::VertexColor, Type::Float4) => {
                    let Vector4 { x: r, y: g, z: b, w: a } = br.read_vector4()?;
                    self.colors.push(VertexColor { a, r, g, b });
                }
                // Definitely RGBA in DeS and DS1
                (Semantic::VertexColor, Type::Color | Type::UByte4Norm) => {
                    let [r, g, b, a] = read_four(br, |br| Ok(f32::from(br.read_u8()?) / 255.0))?;
                    self.colors.push(VertexColor { a, r, g, b });
                }

                _ => return Err(unsupported("Read", member)),
            }
        }
        Ok(())
    }

    /// Writes the members of a layout. The queue starts at its default and is passed on to the mesh's next buffer.
    pub fn write(
        &self,
        bw: &mut Writer,
        layout: &[LayoutMember],
        uv_factor: f32,
        queue: &mut WriteQueue,
    ) -> Result<()> {
        for member in layout.iter().filter(|m| m.is_stored()) {
            match (member.semantic, member.r#type) {
                (Semantic::Position, Type::Float3) => bw.write_vector3(self.position),
                (Semantic::Position, Type::Float4) => {
                    bw.write_vector3(self.position);
                    bw.write_f32(0.0);
                }

                (Semantic::BoneWeights, Type::Color) => self.bone_weights.iter().for_each(|&w| write_sbyte_norm(bw, w)),
                (Semantic::BoneWeights, Type::UByte4Norm) => {
                    self.bone_weights.iter().for_each(|&w| bw.write_u8(round(w * 255.0) as u8))
                }
                (Semantic::BoneWeights, Type::Short4) => {
                    for &weight in &self.bone_weights {
                        // Truncated to 16 bits, which is what makes 0x8000 itself wrap to 0
                        let weight = f64::from(weight * 65535.0).round_ties_even();
                        let weight = if weight > 32768.0 { weight - 32768.0 } else { weight + 32768.0 };
                        bw.write_u16(weight as i32 as u16);
                    }
                }
                (Semantic::BoneWeights, Type::Short4Norm) => {
                    self.bone_weights.iter().for_each(|&w| write_short_norm(bw, w))
                }

                (Semantic::BoneIndices, Type::UByte4 | Type::Byte4 | Type::Byte4E) => {
                    self.bone_indices.iter().for_each(|&i| bw.write_u8(i as u8))
                }
                (Semantic::BoneIndices, Type::UShort2) => {
                    self.bone_indices[..2].iter().for_each(|&i| bw.write_u16(i as u16))
                }
                (Semantic::BoneIndices, Type::UShort4) => {
                    self.bone_indices.iter().for_each(|&i| bw.write_u16(i as u16))
                }

                (Semantic::Normal, Type::Float3) => bw.write_vector3(self.normal),
                (Semantic::Normal, Type::Float4) => {
                    bw.write_vector3(self.normal);
                    bw.write_f32(self.normal_w as f32);
                }
                (Semantic::Normal, Type::Color | Type::UByte4 | Type::UByte4Norm | Type::Byte4E) => {
                    write_xyz(bw, self.normal, write_byte_norm);
                    bw.write_u8(self.normal_w as u8);
                }
                (Semantic::Normal, Type::Byte4) => {
                    bw.write_u8(self.normal_w as u8);
                    let Vector3 { x, y, z } = self.normal;
                    write_xyz(bw, Vector3::new(z, y, x), write_sbyte_norm);
                }
                (Semantic::Normal, Type::Short4Norm) => {
                    write_xyz(bw, self.normal, write_short_norm);
                    bw.write_i16(self.normal_w as i16);
                }
                (Semantic::Normal, Type::Half4) => {
                    write_xyz(bw, self.normal, |bw, v| bw.write_u16(round(v * 32767.0 + 32767.0) as u16));
                    bw.write_i16(self.normal_w as i16);
                }
                (Semantic::Normal, Type::UShort4) => {
                    write_xyz(bw, self.normal, write_short_norm_ac6);
                    // The read takes W as it is, so SoulsFormats changes it here with every save
                    write_short_norm_ac6(bw, self.normal_w as f32);
                }

                (Semantic::UV, Type::Float2) => write_float_uv(bw, self.next_uv(queue)?),
                (Semantic::UV, Type::Float3) => bw.write_vector3(self.next_uv(queue)?),
                (Semantic::UV, Type::Float4) => {
                    write_float_uv(bw, self.next_uv(queue)?);
                    write_float_uv(bw, self.next_uv(queue)?);
                }
                (Semantic::UV, Type::Color | Type::UByte4 | Type::Byte4 | Type::Short2 | Type::Half2) => {
                    write_short_uv(bw, self.next_uv(queue)?, uv_factor)
                }
                (Semantic::UV, Type::Short4 | Type::Half4) => {
                    write_short_uv(bw, self.next_uv(queue)?, uv_factor);
                    write_short_uv(bw, self.next_uv(queue)?, uv_factor);
                }
                (Semantic::UV, Type::UByte4Norm) => {
                    for _ in 0..2 {
                        let uv = self.next_uv(queue)?;
                        bw.write_u8(round(uv.x * uv_factor / uv_factor * 255.0) as u8);
                        bw.write_u8(round(uv.y * uv_factor / uv_factor * 255.0) as u8);
                    }
                }

                (Semantic::Tangent, Type::Float4) => bw.write_vector4(self.next_tangent(queue)?),
                (Semantic::Tangent, Type::Color | Type::UByte4 | Type::UByte4Norm | Type::Byte4E) => {
                    write_xyzw(bw, self.next_tangent(queue)?, write_byte_norm)
                }
                (Semantic::Tangent, Type::Byte4Norm) => {
                    let Vector4 { x, y, z, w } = self.next_tangent(queue)?;
                    write_xyzw(bw, Vector4::new(w, z, y, x), write_sbyte_norm);
                }
                (Semantic::Tangent, Type::Short4Norm) => write_xyzw(bw, self.next_tangent(queue)?, write_short_norm),

                (Semantic::Bitangent, Type::Color | Type::UByte4 | Type::UByte4Norm | Type::Byte4E) => {
                    write_xyzw(bw, self.bitangent, write_byte_norm)
                }

                (Semantic::VertexColor, Type::Float4) => {
                    let VertexColor { a, r, g, b } = next(&self.colors, &mut queue.color, "colors")?;
                    bw.write_f32s(&[r, g, b, a]);
                }
                (Semantic::VertexColor, Type::Color | Type::UByte4Norm) => {
                    let VertexColor { a, r, g, b } = next(&self.colors, &mut queue.color, "colors")?;
                    [r, g, b, a].iter().for_each(|&c| bw.write_u8(round(c * 255.0) as u8));
                }

                _ => return Err(unsupported("Write", member)),
            }
        }
        Ok(())
    }

    fn next_uv(&self, queue: &mut WriteQueue) -> Result<Vector3> {
        next(&self.uvs, &mut queue.uv, "UVs")
    }

    fn next_tangent(&self, queue: &mut WriteQueue) -> Result<Vector4> {
        next(&self.tangents, &mut queue.tangent, "tangents")
    }
}

fn unsupported(action: &str, member: &LayoutMember) -> Error {
    Error::unsupported(format!("{action} not implemented for {:?} {:?}.", member.r#type, member.semantic))
}

type ReadValue<T> = fn(&mut Reader) -> Result<T>;

fn read_four<T>(br: &mut Reader, read: ReadValue<T>) -> Result<[T; 4]> {
    Ok([read(br)?, read(br)?, read(br)?, read(br)?])
}

fn read_xyz(br: &mut Reader, read: ReadValue<f32>) -> Result<Vector3> {
    Ok(Vector3::new(read(br)?, read(br)?, read(br)?))
}

fn read_xyzw(br: &mut Reader, read: ReadValue<f32>) -> Result<Vector4> {
    let [x, y, z, w] = read_four(br, read)?;
    Ok(Vector4::new(x, y, z, w))
}

fn read_byte_norm(br: &mut Reader) -> Result<f32> {
    Ok((i32::from(br.read_u8()?) - 127) as f32 / 127.0)
}

fn read_sbyte_norm(br: &mut Reader) -> Result<f32> {
    Ok(f32::from(br.read_i8()?) / 127.0)
}

fn read_short_norm(br: &mut Reader) -> Result<f32> {
    Ok(f32::from(br.read_i16()?) / 32767.0)
}

fn read_float_uv(br: &mut Reader) -> Result<Vector3> {
    let Vector2 { x, y } = br.read_vector2()?;
    Ok(Vector3::new(x, y, 0.0))
}

fn read_short_uv(br: &mut Reader, uv_factor: f32) -> Result<Vector3> {
    let (x, y) = (f32::from(br.read_i16()?), f32::from(br.read_i16()?));
    Ok(Vector3::new(x / uv_factor, y / uv_factor, 0.0))
}

fn read_byte_uv(br: &mut Reader) -> Result<Vector3> {
    let (x, y) = (f32::from(br.read_u8()?), f32::from(br.read_u8()?));
    Ok(Vector3::new(x / 255.0, y / 255.0, 0.0))
}

/// Rounds halves to even, as .NET's `Math.Round`. .NET converts to small integers by way of Int32, so callers cut the
/// result down further rather than saturating it.
fn round(value: f32) -> i32 {
    f64::from(value).round_ties_even() as i32
}

fn write_xyz(bw: &mut Writer, value: Vector3, write: fn(&mut Writer, f32)) {
    for component in [value.x, value.y, value.z] {
        write(bw, component);
    }
}

fn write_xyzw(bw: &mut Writer, value: Vector4, write: fn(&mut Writer, f32)) {
    for component in [value.x, value.y, value.z, value.w] {
        write(bw, component);
    }
}

fn write_byte_norm(bw: &mut Writer, value: f32) {
    bw.write_u8(round(value * 127.0 + 127.0) as u8);
}

fn write_sbyte_norm(bw: &mut Writer, value: f32) {
    bw.write_i8(round(value * 127.0) as i8);
}

fn write_short_norm(bw: &mut Writer, value: f32) {
    bw.write_i16(round(value * 32767.0) as i16);
}

fn write_short_norm_ac6(bw: &mut Writer, value: f32) {
    bw.write_i16(round((value + 1.0) * 127.0) as i16);
}

fn write_float_uv(bw: &mut Writer, uv: Vector3) {
    bw.write_f32s(&[uv.x, uv.y]);
}

fn write_short_uv(bw: &mut Writer, uv: Vector3, uv_factor: f32) {
    bw.write_i16(round(uv.x * uv_factor) as i16);
    bw.write_i16(round(uv.y * uv_factor) as i16);
}
