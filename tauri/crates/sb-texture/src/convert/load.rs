//! Reading rows of pixels of any format.

use sb_assets::tpf::DxgiFormat;

use super::pixel::{half_to_float, max, small_float, unpack_float3, unpack_shared_exponent, Pixel};
use super::yuv::{YUV_10, YUV_16, YUV_8};
use crate::error::{CodecError, Result};
use crate::format::dxgi;

const BYTE: f32 = 1.0 / 255.0;
const SIGNED_BYTE: f32 = 1.0 / 127.0;
const SHORT: f32 = 1.0 / 65535.0;
const SIGNED_SHORT: f32 = 1.0 / 32767.0;

/// Reads pixels one after another. `N` is the size of one.
fn each<const N: usize>(source: &[u8], row: &mut [Pixel], read: impl Fn([u8; N]) -> Pixel) {
    for (bytes, pixel) in source.as_chunks::<N>().0.iter().zip(row) {
        *pixel = read(*bytes);
    }
}

/// Reads pixels that share some of their bytes with the next one. `N` is the size of two.
fn pairs<const N: usize>(source: &[u8], row: &mut [Pixel], read: impl Fn([u8; N]) -> [Pixel; 2]) {
    for (bytes, pixels) in source.as_chunks::<N>().0.iter().zip(row.chunks_mut(2)) {
        pixels.copy_from_slice(&read(*bytes)[..pixels.len()]);
    }
}

fn shorts<const N: usize, const M: usize>(bytes: [u8; N]) -> [u16; M] {
    std::array::from_fn(|i| u16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]]))
}

fn words<const N: usize, const M: usize>(bytes: [u8; N]) -> [u32; M] {
    std::array::from_fn(|i| u32::from_le_bytes(std::array::from_fn(|byte| bytes[i * 4 + byte])))
}

fn floats<const N: usize, const M: usize>(bytes: [u8; N]) -> [f32; M] {
    words::<N, M>(bytes).map(f32::from_bits)
}

/// Fills missing channels: green and blue with 0, alpha with 1.
fn fill<const M: usize>(channels: [f32; M]) -> Pixel {
    let mut pixel = [0.0, 0.0, 0.0, 1.0];
    pixel[..M].copy_from_slice(&channels);
    pixel
}

fn swap_red_blue([red, green, blue, alpha]: Pixel) -> Pixel {
    [blue, green, red, alpha]
}

/// Three channels of 10 bits and one of 2, from the lowest bits up.
fn split_10(packed: u32) -> [u32; 4] {
    [packed & 0x3FF, (packed >> 10) & 0x3FF, (packed >> 20) & 0x3FF, packed >> 30]
}

fn split_4(bytes: [u8; 2]) -> [f32; 4] {
    [bytes[0] & 0xF, bytes[0] >> 4, bytes[1] & 0xF, bytes[1] >> 4].map(|bits| f32::from(bits) * (1.0 / 15.0))
}

/// Signed numbers have one more negative value than positive ones, which means -1 too.
fn signed(value: f32, scale: f32) -> f32 {
    max(value * scale, -1.0)
}

fn unorm_8(bytes: [u8; 4]) -> Pixel {
    bytes.map(|byte| f32::from(byte) * BYTE)
}

/// Reads as many pixels as the row holds. Formats that are compressed, planar, typeless or use a palette aren't read.
pub(crate) fn load_row(format: DxgiFormat, source: &[u8], row: &mut [Pixel]) -> Result<()> {
    match format.0 {
        dxgi::R32G32B32A32_FLOAT => each(source, row, floats::<16, 4>),
        dxgi::R32G32B32A32_UINT => each(source, row, |b| words::<16, 4>(b).map(unsigned_to_float)),
        dxgi::R32G32B32A32_SINT => each(source, row, |b| words::<16, 4>(b).map(|value| value as i32 as f32)),
        dxgi::R32G32B32_FLOAT => each(source, row, |b| fill(floats::<12, 3>(b))),
        dxgi::R32G32B32_UINT => each(source, row, |b| fill(words::<12, 3>(b).map(unsigned_to_float))),
        dxgi::R32G32B32_SINT => each(source, row, |b| fill(words::<12, 3>(b).map(|value| value as i32 as f32))),
        dxgi::R32G32_FLOAT => each(source, row, |b| fill(floats::<8, 2>(b))),
        dxgi::R32G32_UINT => each(source, row, |b| fill(words::<8, 2>(b).map(unsigned_to_float))),
        dxgi::R32G32_SINT => each(source, row, |b| fill(words::<8, 2>(b).map(|value| value as i32 as f32))),
        dxgi::R32_FLOAT | dxgi::D32_FLOAT => each(source, row, |b| fill(floats::<4, 1>(b))),
        dxgi::R32_UINT => each(source, row, |b| fill(words::<4, 1>(b).map(unsigned_to_float))),
        dxgi::R32_SINT => each(source, row, |b| fill(words::<4, 1>(b).map(|value| value as i32 as f32))),

        dxgi::R16G16B16A16_FLOAT => each(source, row, |b| shorts::<8, 4>(b).map(half_to_float)),
        dxgi::R16G16B16A16_UNORM => each(source, row, |b| shorts::<8, 4>(b).map(|value| f32::from(value) * SHORT)),
        dxgi::R16G16B16A16_UINT => each(source, row, |b| shorts::<8, 4>(b).map(f32::from)),
        dxgi::R16G16B16A16_SNORM => {
            each(source, row, |b| shorts::<8, 4>(b).map(|value| signed(f32::from(value as i16), SIGNED_SHORT)));
        }
        dxgi::R16G16B16A16_SINT => each(source, row, |b| shorts::<8, 4>(b).map(|value| f32::from(value as i16))),
        dxgi::R16G16_FLOAT => each(source, row, |b| fill(shorts::<4, 2>(b).map(half_to_float))),
        dxgi::R16G16_UNORM => each(source, row, |b| fill(shorts::<4, 2>(b).map(|value| f32::from(value) * SHORT))),
        dxgi::R16G16_UINT => each(source, row, |b| fill(shorts::<4, 2>(b).map(f32::from))),
        dxgi::R16G16_SNORM => {
            each(source, row, |b| fill(shorts::<4, 2>(b).map(|value| signed(f32::from(value as i16), SIGNED_SHORT))));
        }
        dxgi::R16G16_SINT => each(source, row, |b| fill(shorts::<4, 2>(b).map(|value| f32::from(value as i16)))),
        // A single channel is divided where several are multiplied, which differs in the last bit.
        dxgi::R16_FLOAT => each(source, row, |b| fill([half_to_float(u16::from_le_bytes(b))])),
        dxgi::R16_UNORM | dxgi::D16_UNORM => {
            each(source, row, |b| fill([f32::from(u16::from_le_bytes(b)) / 65535.0]));
        }
        dxgi::R16_UINT => each(source, row, |b| fill([f32::from(u16::from_le_bytes(b))])),
        dxgi::R16_SNORM => each(source, row, |b| fill([f32::from(i16::from_le_bytes(b)) / 32767.0])),
        dxgi::R16_SINT => each(source, row, |b| fill([f32::from(i16::from_le_bytes(b))])),

        dxgi::R8G8B8A8_UNORM | dxgi::R8G8B8A8_UNORM_SRGB => each(source, row, unorm_8),
        dxgi::B8G8R8A8_UNORM | dxgi::B8G8R8A8_UNORM_SRGB => each(source, row, |b| swap_red_blue(unorm_8(b))),
        dxgi::B8G8R8X8_UNORM | dxgi::B8G8R8X8_UNORM_SRGB => {
            each(source, row, |b: [u8; 4]| swap_red_blue(unorm_8([b[0], b[1], b[2], 255])));
        }
        dxgi::R8G8B8A8_UINT => each(source, row, |b: [u8; 4]| b.map(f32::from)),
        dxgi::R8G8B8A8_SNORM => {
            each(source, row, |b: [u8; 4]| b.map(|value| signed(f32::from(value as i8), SIGNED_BYTE)));
        }
        dxgi::R8G8B8A8_SINT => each(source, row, |b: [u8; 4]| b.map(|value| f32::from(value as i8))),
        dxgi::R8G8_UNORM => each(source, row, |b: [u8; 2]| fill(b.map(|value| f32::from(value) * BYTE))),
        dxgi::R8G8_UINT => each(source, row, |b: [u8; 2]| fill(b.map(f32::from))),
        dxgi::R8G8_SNORM => {
            each(source, row, |b: [u8; 2]| fill(b.map(|value| signed(f32::from(value as i8), SIGNED_BYTE))));
        }
        dxgi::R8G8_SINT => each(source, row, |b: [u8; 2]| fill(b.map(|value| f32::from(value as i8)))),
        dxgi::R8_UNORM => each(source, row, |[value]| fill([f32::from(value) / 255.0])),
        dxgi::R8_UINT => each(source, row, |[value]| fill([f32::from(value)])),
        dxgi::R8_SNORM => each(source, row, |[value]| fill([f32::from(value as i8) / 127.0])),
        dxgi::R8_SINT => each(source, row, |[value]| fill([f32::from(value as i8)])),
        dxgi::A8_UNORM => each(source, row, |[value]| [0.0, 0.0, 0.0, f32::from(value) / 255.0]),
        dxgi::R1_UNORM => {
            for (&bits, pixels) in source.iter().zip(row.chunks_mut(8)) {
                for (i, pixel) in pixels.iter_mut().enumerate() {
                    *pixel = fill([f32::from((bits >> (7 - i)) & 1)]);
                }
            }
        }

        dxgi::D32_FLOAT_S8X24_UINT => {
            each(source, row, |b: [u8; 8]| fill([f32::from_le_bytes([b[0], b[1], b[2], b[3]]), f32::from(b[4])]))
        }
        dxgi::D24_UNORM_S8_UINT => each(source, row, |b: [u8; 4]| {
            fill([u32::from_le_bytes([b[0], b[1], b[2], 0]) as f32 / 16_777_215.0, f32::from(b[3])])
        }),

        dxgi::R10G10B10A2_UNORM => each(source, row, |b| {
            let [red, green, blue, alpha] = split_10(u32::from_le_bytes(b)).map(|bits| bits as f32);
            [red * (1.0 / 1023.0), green * (1.0 / 1023.0), blue * (1.0 / 1023.0), alpha * (1.0 / 3.0)]
        }),
        dxgi::R10G10B10_XR_BIAS_A2_UNORM => each(source, row, |b| {
            let [red, green, blue, alpha] = split_10(u32::from_le_bytes(b)).map(|bits| bits as f32);
            let [red, green, blue] = [red, green, blue].map(|value| (value - 384.0) * (1.0 / 510.0));
            [red, green, blue, alpha * (1.0 / 3.0)]
        }),
        dxgi::R10G10B10A2_UINT => each(source, row, |b| split_10(u32::from_le_bytes(b)).map(|bits| bits as f32)),
        dxgi::R10G10B10_SNORM_A2_UNORM => each(source, row, |b| {
            let [red, green, blue, alpha] = split_10(u32::from_le_bytes(b));
            let [red, green, blue] =
                [red, green, blue].map(|bits| signed((bits as i32 - ((bits as i32 & 0x200) << 1)) as f32, 1.0 / 511.0));
            [red, green, blue, alpha as f32 * (1.0 / 3.0)]
        }),
        dxgi::R10G10B10_7E3_A2_FLOAT => each(source, row, |b| xbox_float(u32::from_le_bytes(b), 7)),
        dxgi::R10G10B10_6E4_A2_FLOAT => each(source, row, |b| xbox_float(u32::from_le_bytes(b), 6)),
        dxgi::R11G11B10_FLOAT => each(source, row, |b| fill(unpack_float3(u32::from_le_bytes(b)))),
        dxgi::R9G9B9E5_SHAREDEXP => each(source, row, |b| fill(unpack_shared_exponent(u32::from_le_bytes(b)))),

        dxgi::B5G6R5_UNORM => each(source, row, |b| {
            let bits = u16::from_le_bytes(b);
            let channel = |bits: u16, scale: f32| f32::from(bits) * scale;
            fill([
                channel(bits >> 11, 1.0 / 31.0),
                channel((bits >> 5) & 0x3F, 1.0 / 63.0),
                channel(bits & 0x1F, 1.0 / 31.0),
            ])
        }),
        dxgi::B5G5R5A1_UNORM => each(source, row, |b| {
            let bits = u16::from_le_bytes(b);
            let channel = |bits: u16| f32::from(bits & 0x1F) * (1.0 / 31.0);
            [channel(bits >> 10), channel(bits >> 5), channel(bits), f32::from(bits >> 15)]
        }),
        dxgi::B4G4R4A4_UNORM => each(source, row, |b| swap_red_blue(split_4(b))),
        dxgi::A4B4G4R4_UNORM => each(source, row, |b| {
            let [alpha, blue, green, red] = split_4(b);
            [red, green, blue, alpha]
        }),
        dxgi::R4G4_UNORM => each(source, row, |[byte]| {
            let [red, green, ..] = split_4([byte, 0]);
            fill([red, green])
        }),

        dxgi::R8G8_B8G8_UNORM => pairs(source, row, |b| {
            let [red, green, blue, next] = unorm_8(b);
            [[red, green, blue, 1.0], [red, next, blue, 1.0]]
        }),
        dxgi::G8R8_G8B8_UNORM => pairs(source, row, |b| {
            let [green, red, next, blue] = unorm_8(b);
            [[red, green, blue, 1.0], [red, next, blue, 1.0]]
        }),

        dxgi::AYUV => each(source, row, |b: [u8; 4]| {
            let [v, u, y, alpha] = b;
            let [red, green, blue] = YUV_8.decode(y.into(), u.into(), v.into());
            [red, green, blue, f32::from(alpha) / 255.0]
        }),
        dxgi::Y410 => each(source, row, |b| {
            let [u, y, v, alpha] = split_10(u32::from_le_bytes(b));
            let [red, green, blue] = YUV_10.decode(y.into(), u.into(), v.into());
            [red, green, blue, alpha as f32 / 3.0]
        }),
        dxgi::Y416 => each(source, row, |b| {
            let [u, y, v, alpha] = shorts::<8, 4>(b);
            let [red, green, blue] = YUV_16.decode(y.into(), u.into(), v.into());
            [red, green, blue, f32::from(alpha) / 65535.0]
        }),
        dxgi::YUY2 => pairs(source, row, |b: [u8; 4]| {
            let [y, u, next, v] = b.map(i64::from);
            [y, next].map(|y| fill(YUV_8.decode(y, u, v)))
        }),
        // The lowest 6 bits of each channel mean nothing.
        dxgi::Y210 => pairs(source, row, |b| {
            let [y, u, next, v] = shorts::<8, 4>(b).map(|value| i64::from(value >> 6));
            [y, next].map(|y| fill(YUV_10.decode(y, u, v)))
        }),
        dxgi::Y216 => pairs(source, row, |b| {
            let [y, u, next, v] = shorts::<8, 4>(b).map(i64::from);
            [y, next].map(|y| fill(YUV_16.decode(y, u, v)))
        }),
        _ => return Err(CodecError::NOT_SUPPORTED),
    }
    Ok(())
}

/// Large numbers are rounded twice, once without their highest bit, as DirectXMath does.
fn unsigned_to_float(value: u32) -> f32 {
    let float = (value & 0x7FFF_FFFF) as f32;
    if value >= 0x8000_0000 {
        float + 2_147_483_648.0
    } else {
        float
    }
}

fn xbox_float(packed: u32, mantissa_bits: u32) -> Pixel {
    let (exponent_bits, bias) = if mantissa_bits == 7 { (3, 124) } else { (4, 120) };
    let [red, green, blue, alpha] = split_10(packed);
    let [red, green, blue] = [red, green, blue].map(|bits| small_float(bits, exponent_bits, mantissa_bits, bias));
    [red, green, blue, alpha as f32 / 3.0]
}
