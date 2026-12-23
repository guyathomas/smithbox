//! A material definition format used in all games before Elden Ring. Extension: .mtd

use crate::util::count;
use sb_io::{encoding, Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};

/// Which shader a material uses and with what settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mtd {
    /// A path to the shader source file, which also determines which compiled shader to use for this material.
    pub shader_path: String,
    /// A description of this material's purpose.
    pub description: String,
    /// Values determining material properties.
    pub params: Vec<Param>,
    /// Texture types required by the material shader.
    pub textures: Vec<Texture>,
}

/// A value defining the material's properties.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    #[serde(flatten)]
    pub value: ParamValue,
}

/// The value of a param, whose type is stored by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum ParamValue {
    None,
    Bool(bool),
    Int(i32),
    Int2([i32; 2]),
    Float(f32),
    Float2([f32; 2]),
    Float3([f32; 3]),
    Float4([f32; 4]),
}

/// A texture type used by the material, filled in in each FLVER.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    /// The type of texture (g_Diffuse, g_Specular, etc).
    pub r#type: String,
    /// Whether the texture has extended information for Sekiro: the path and floats, which aren't written otherwise.
    pub extended: bool,
    /// Indicates the order of UVs in FLVER vertex data.
    pub uv_number: i32,
    pub shader_data_index: i32,
    /// A fixed texture path for this material, only used in Sekiro.
    pub path: String,
    pub unk_floats: Vec<f32>,
}

/// The blending mode of the material, used in the param g_BlendMode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum BlendMode {
    Normal = 0,
    TexEdge = 1,
    Blend = 2,
    Water = 3,
    Add = 4,
    Sub = 5,
    Mul = 6,
    AddMul = 7,
    SubMul = 8,
    WaterWave = 9,
    LSNormal = 32,
    LSTexEdge = 33,
    LSBlend = 34,
    LSWater = 35,
    LSAdd = 36,
    LSSub = 37,
    LSMul = 38,
    LSAddMul = 39,
    LSSubMul = 40,
    LSWaterWave = 41,
}

/// The lighting type of a material, used in the param g_LightingType.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum LightingType {
    None = 0,
    HemDirDifSpcx3 = 1,
    HemEnvDifSpc = 3,
}

impl Default for Mtd {
    fn default() -> Self {
        Self { shader_path: "Unknown.spx".into(), description: String::new(), params: Vec::new(), textures: Vec::new() }
    }
}

impl Default for Texture {
    fn default() -> Self {
        Self {
            r#type: "g_DiffuseTexture".into(),
            extended: false,
            uv_number: 0,
            shader_data_index: 0,
            path: String::new(),
            unk_floats: Vec::new(),
        }
    }
}

impl SoulsFile for Mtd {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.length() >= 0x30 && br.get_ascii_len(0x2C, 4)? == "MTD ")
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        read_block(br, 0, 3, 0x01)?; // File
        read_block(br, 1, 2, 0xB0)?; // Header
        let magic = read_marked_string(br, 0x34)?;
        if magic != "MTD " {
            return Err(Error::invalid_data(format!("Read marked string: {magic} | Expected: MTD ")));
        }
        br.assert_i32(&[1000])?;
        assert_marker(br, 0x01)?;

        read_block(br, 2, 4, 0xA3)?; // Data
        let shader_path = read_marked_string(br, 0xA3)?;
        let description = read_marked_string(br, 0x03)?;
        br.assert_i32(&[1])?;

        read_block(br, 3, 4, 0xA3)?; // Lists
        br.assert_i32(&[0])?;
        assert_marker(br, 0x03)?;
        let param_count = count(br.read_i32()?)?;
        let params = (0..param_count).map(|_| Param::read(br)).collect::<Result<_>>()?;
        assert_marker(br, 0x03)?;
        let texture_count = count(br.read_i32()?)?;
        let textures = (0..texture_count).map(|_| Texture::read(br)).collect::<Result<_>>()?;

        // The ends of the lists, the data and the file
        for _ in 0..3 {
            assert_marker(br, 0x04)?;
            br.assert_i32(&[0])?;
        }
        Ok(Self { shader_path, description, params, textures })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        write_block(bw, 0, 3, 0x01, |bw| {
            write_block(bw, 1, 2, 0xB0, |bw| {
                write_marked_string(bw, 0x34, "MTD ")?;
                bw.write_i32(1000);
                Ok(())
            })?;
            write_marker(bw, 0x01)?;

            write_block(bw, 2, 4, 0xA3, |bw| {
                write_marked_string(bw, 0xA3, &self.shader_path)?;
                write_marked_string(bw, 0x03, &self.description)?;
                bw.write_i32(1);

                write_block(bw, 3, 4, 0xA3, |bw| {
                    bw.write_i32(0);
                    write_marker(bw, 0x03)?;
                    bw.write_i32(self.params.len() as i32);
                    self.params.iter().try_for_each(|param| param.write(bw))?;
                    write_marker(bw, 0x03)?;
                    bw.write_i32(self.textures.len() as i32);
                    self.textures.iter().try_for_each(|texture| texture.write(bw))?;
                    write_marker(bw, 0x04)?;
                    bw.write_i32(0);
                    Ok(())
                })?;
                write_marker(bw, 0x04)?;
                bw.write_i32(0);
                Ok(())
            })?;
            write_marker(bw, 0x04)?;
            bw.write_i32(0);
            Ok(())
        })
    }
}

impl Param {
    fn read(br: &mut Reader) -> Result<Self> {
        read_block(br, 4, 4, 0xA3)?;
        let name = read_marked_string(br, 0xA3)?;
        let type_name = read_marked_string(br, 0x04)?;
        br.assert_i32(&[1])?;

        // Value block, whose type and marker follow from the param's
        br.assert_i32(&[0])?;
        br.read_u32()?;
        br.read_i32()?;
        br.assert_i32(&[1])?;
        br.read_u8()?;
        br.pad(4)?;

        br.read_i32()?; // Value count
        let value = match type_name.to_ascii_lowercase().as_str() {
            "none" => ParamValue::None,
            "bool" => ParamValue::Bool(br.read_bool()?),
            "int" => ParamValue::Int(br.read_i32()?),
            "int2" => ParamValue::Int2([br.read_i32()?, br.read_i32()?]),
            "float" => ParamValue::Float(br.read_f32()?),
            "float2" => ParamValue::Float2(crate::util::read_array(br)?),
            "float3" => ParamValue::Float3(crate::util::read_array(br)?),
            "float4" => ParamValue::Float4(crate::util::read_array(br)?),
            _ => return Err(Error::invalid_data(format!("Unknown MTD param type: {type_name}"))),
        };
        assert_marker(br, 0x04)?;
        br.assert_i32(&[0])?;
        Ok(Self { name, value })
    }

    fn write(&self, bw: &mut Writer) -> Result<()> {
        // Block type and marker, and the number of values
        let (type_name, r#type, marker, value_count) = match self.value {
            ParamValue::None => ("none", -1, 0xFF, -1),
            ParamValue::Bool(_) => ("bool", 0x1000, 0xC0, 1),
            ParamValue::Int(_) => ("int", 0x1001, 0xC5, 1),
            ParamValue::Int2(_) => ("int2", 0x1001, 0xC5, 2),
            ParamValue::Float(_) => ("float", 0x1002, 0xCA, 1),
            ParamValue::Float2(_) => ("float2", 0x1002, 0xCA, 2),
            ParamValue::Float3(_) => ("float3", 0x1002, 0xCA, 3),
            ParamValue::Float4(_) => ("float4", 0x1002, 0xCA, 4),
        };
        write_block(bw, 4, 4, 0xA3, |bw| {
            write_marked_string(bw, 0xA3, &self.name)?;
            write_marked_string(bw, 0x04, type_name)?;
            bw.write_i32(1);
            write_block(bw, r#type, 1, marker, |bw| {
                bw.write_i32(value_count);
                match &self.value {
                    ParamValue::None => (),
                    ParamValue::Bool(value) => bw.write_bool(*value),
                    ParamValue::Int(value) => bw.write_i32(*value),
                    ParamValue::Int2(values) => bw.write_i32s(values),
                    ParamValue::Float(value) => bw.write_f32(*value),
                    ParamValue::Float2(values) => bw.write_f32s(values),
                    ParamValue::Float3(values) => bw.write_f32s(values),
                    ParamValue::Float4(values) => bw.write_f32s(values),
                }
                Ok(())
            })?;
            write_marker(bw, 0x04)?;
            bw.write_i32(0);
            Ok(())
        })
    }
}

impl Texture {
    fn read(br: &mut Reader) -> Result<Self> {
        br.assert_i32(&[0])?;
        br.read_u32()?; // Block length
        br.assert_i32(&[0x2000])?;
        // Never ignored: an extended texture read as a plain one would lose its path
        let extended = match br.read_i32()? {
            3 => false,
            5 => true,
            version => return Err(Error::invalid_data(format!("Unknown texture block version: {version}"))),
        };
        assert_marker(br, 0xA3)?;

        let r#type = read_marked_string(br, 0x35)?;
        let uv_number = br.read_i32()?;
        assert_marker(br, 0x35)?;
        let shader_data_index = br.read_i32()?;
        let mut texture = Self { r#type, extended, uv_number, shader_data_index, ..Self::default() };
        if extended {
            br.assert_i32(&[0xA3])?;
            texture.path = read_marked_string(br, 0xBA)?;
            let float_count = count(br.read_i32()?)?;
            texture.unk_floats = br.read_f32s(float_count)?;
        }
        Ok(texture)
    }

    fn write(&self, bw: &mut Writer) -> Result<()> {
        write_block(bw, 0x2000, if self.extended { 5 } else { 3 }, 0xA3, |bw| {
            write_marked_string(bw, 0x35, &self.r#type)?;
            bw.write_i32(self.uv_number);
            write_marker(bw, 0x35)?;
            bw.write_i32(self.shader_data_index);
            if self.extended {
                bw.write_i32(0xA3);
                write_marked_string(bw, 0xBA, &self.path)?;
                bw.write_i32(self.unk_floats.len() as i32);
                bw.write_f32s(&self.unk_floats);
            }
            Ok(())
        })
    }
}

fn assert_marker(br: &mut Reader, marker: u8) -> Result<()> {
    br.assert_u8(&[marker])?;
    br.pad(4)?;
    Ok(())
}

fn write_marker(bw: &mut Writer, marker: u8) -> Result<()> {
    bw.write_u8(marker);
    bw.pad(4)
}

fn read_marked_string(br: &mut Reader, marker: u8) -> Result<String> {
    let length = count(br.read_i32()?)?;
    let text = br.read_shift_jis_len(length)?;
    assert_marker(br, marker)?;
    Ok(text)
}

fn write_marked_string(bw: &mut Writer, marker: u8, text: &str) -> Result<()> {
    let bytes = encoding::encode_shift_jis(text);
    bw.write_i32(bytes.len() as i32);
    bw.write_bytes(&bytes);
    write_marker(bw, marker)
}

fn read_block(br: &mut Reader, r#type: i32, version: i32, marker: u8) -> Result<()> {
    br.assert_i32(&[0])?;
    br.read_u32()?; // Length
    br.assert_i32(&[r#type])?;
    br.assert_i32(&[version])?;
    assert_marker(br, marker)
}

fn write_block(
    bw: &mut Writer,
    r#type: i32,
    version: i32,
    marker: u8,
    write_content: impl FnOnce(&mut Writer) -> Result<()>,
) -> Result<()> {
    bw.write_i32(0);
    let start = bw.position() + 4;
    bw.reserve_u32(format!("Block{start:X}"))?;
    bw.write_i32(r#type);
    bw.write_i32(version);
    write_marker(bw, marker)?;
    write_content(bw)?;
    let length = bw.position() - start;
    bw.fill_u32(format!("Block{start:X}"), length as u32)
}
