//! A material config format introduced in Elden Ring, in place of MTD. Extension: .matbin

use crate::util::{count, len32, read_array};
use sb_io::{Error, Reader, Result, SoulsFile, Vector2, Writer};
use serde::{Deserialize, Serialize};

/// Which shader a material uses and with what settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Matbin {
    /// Network path to the shader source file.
    pub shader_path: String,
    /// Network path to the material source file, either a matxml or an mtd.
    pub source_path: String,
    /// Unknown, presumed to be an identifier for documentation.
    pub key: u32,
    pub params: Vec<Param>,
    pub samplers: Vec<Sampler>,
}

/// A parameter set per material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    /// Unknown, presumed to be an identifier for documentation.
    pub key: u32,
    #[serde(flatten)]
    pub value: ParamValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum ParamValue {
    Bool(bool),
    Int(i32),
    Int2([i32; 2]),
    Float(f32),
    Float2([f32; 2]),
    /// Colors of this type have two more floats in the file, which are always 1. They are read past and written as 1.
    Float3([f32; 3]),
    Float4([f32; 4]),
    Float5([f32; 5]),
}

/// A texture sampler used by a material.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sampler {
    pub r#type: String,
    /// An optional network path to the texture, if not specified in the FLVER.
    pub path: String,
    /// Unknown, presumed to be an identifier for documentation.
    pub key: u32,
    /// Unknown; most likely to be the scale, but typically 0, 0.
    pub unk14: Vector2,
}

impl Default for Param {
    fn default() -> Self {
        Self { name: String::new(), key: 0, value: ParamValue::Int(0) }
    }
}

impl ParamValue {
    fn type_number(&self) -> u32 {
        match self {
            Self::Bool(_) => 0,
            Self::Int(_) => 4,
            Self::Int2(_) => 5,
            Self::Float(_) => 8,
            Self::Float2(_) => 9,
            Self::Float3(_) => 10,
            Self::Float4(_) => 11,
            Self::Float5(_) => 12,
        }
    }

    fn read(br: &mut Reader, type_number: u32) -> Result<Self> {
        Ok(match type_number {
            0 => Self::Bool(br.read_bool()?),
            4 => Self::Int(br.read_i32()?),
            5 => Self::Int2([br.read_i32()?, br.read_i32()?]),
            8 => Self::Float(br.read_f32()?),
            9 => Self::Float2(read_array(br)?),
            10 => Self::Float3(read_array(br)?),
            11 => Self::Float4(read_array(br)?),
            12 => Self::Float5(read_array(br)?),
            _ => return Err(Error::invalid_data(format!("Unknown MATBIN param type: {type_number}"))),
        })
    }

    fn write(&self, bw: &mut Writer) {
        match self {
            Self::Bool(value) => bw.write_bool(*value),
            Self::Int(value) => bw.write_i32(*value),
            Self::Int2(values) => bw.write_i32s(values),
            Self::Float(value) => bw.write_f32(*value),
            Self::Float2(values) => bw.write_f32s(values),
            Self::Float3(values) => {
                bw.write_f32s(values);
                bw.write_f32s(&[1.0, 1.0]);
            }
            Self::Float4(values) => bw.write_f32s(values),
            Self::Float5(values) => bw.write_f32s(values),
        }
    }
}

fn read_text(br: &mut Reader) -> Result<String> {
    let offset = br.read_i64()?;
    br.get_utf16(offset)
}

fn write_text(bw: &mut Writer, offset_name: String, text: &str) -> Result<()> {
    let position = bw.position();
    bw.fill_i64(offset_name, position)?;
    bw.write_utf16(text, true);
    Ok(())
}

impl SoulsFile for Matbin {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 4 && br.get_ascii_len(0, 4)? == "MAB\0")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["MAB\0"])?;
        br.assert_i32(&[2])?;
        let shader_path = read_text(br)?;
        let source_path = read_text(br)?;
        let key = br.read_u32()?;
        let param_count = count(br.read_i32()?)?;
        let sampler_count = count(br.read_i32()?)?;
        br.assert_pattern(0x14, 0)?;
        Ok(Self {
            shader_path,
            source_path,
            key,
            params: (0..param_count).map(|_| Param::read(br)).collect::<Result<_>>()?,
            samplers: (0..sampler_count).map(|_| Sampler::read(br)).collect::<Result<_>>()?,
        })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.write_ascii("MAB\0", false);
        bw.write_i32(2);
        bw.reserve_i64("ShaderPathOffset")?;
        bw.reserve_i64("SourcePathOffset")?;
        bw.write_u32(self.key);
        bw.write_i32(len32(&self.params)?);
        bw.write_i32(len32(&self.samplers)?);
        bw.write_pattern(0x14, 0);

        for (i, param) in self.params.iter().enumerate() {
            bw.reserve_i64(format!("ParamNameOffset[{i}]"))?;
            bw.reserve_i64(format!("ParamValueOffset[{i}]"))?;
            bw.write_u32(param.key);
            bw.write_u32(param.value.type_number());
            bw.write_pattern(0x10, 0);
        }
        for (i, sampler) in self.samplers.iter().enumerate() {
            bw.reserve_i64(format!("SamplerTypeOffset[{i}]"))?;
            bw.reserve_i64(format!("SamplerPathOffset[{i}]"))?;
            bw.write_u32(sampler.key);
            bw.write_vector2(sampler.unk14);
            bw.write_pattern(0x14, 0);
        }

        for (i, param) in self.params.iter().enumerate() {
            write_text(bw, format!("ParamNameOffset[{i}]"), &param.name)?;
            let position = bw.position();
            bw.fill_i64(format!("ParamValueOffset[{i}]"), position)?;
            param.value.write(bw);
        }
        for (i, sampler) in self.samplers.iter().enumerate() {
            write_text(bw, format!("SamplerTypeOffset[{i}]"), &sampler.r#type)?;
            write_text(bw, format!("SamplerPathOffset[{i}]"), &sampler.path)?;
        }
        write_text(bw, "ShaderPathOffset".into(), &self.shader_path)?;
        write_text(bw, "SourcePathOffset".into(), &self.source_path)
    }
}

impl Param {
    fn read(br: &mut Reader) -> Result<Self> {
        let name = read_text(br)?;
        let value_offset = br.read_i64()?;
        let key = br.read_u32()?;
        let type_number = br.read_u32()?;
        br.assert_pattern(0x10, 0)?;
        Ok(Self { name, key, value: br.at(value_offset, |br| ParamValue::read(br, type_number))? })
    }
}

impl Sampler {
    fn read(br: &mut Reader) -> Result<Self> {
        let sampler =
            Self { r#type: read_text(br)?, path: read_text(br)?, key: br.read_u32()?, unk14: br.read_vector2()? };
        br.assert_pattern(0x14, 0)?;
        Ok(sampler)
    }
}
