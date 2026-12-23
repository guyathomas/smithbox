//! Writing rows of pixels in any format.

use sb_assets::tpf::DxgiFormat;

use super::pixel::{
    float_to_half, limit, limit_number, max, pack_float3, pack_shared_exponent, pack_xbox_float, saturate, Pixel,
};
use super::yuv::{Yuv, YUV_10, YUV_16, YUV_8};
use crate::error::{CodecError, Result};
use crate::format::dxgi;

const LARGEST_HALF: f32 = 65504.0;
/// Half a step of 8 bits, which turns the cut into rounding.
const BYTE_BIAS: f32 = 0.5 / 255.0;

/// Writes pixels one after another. `N` is the size of one.
fn each<const N: usize>(row: &[Pixel], out: &mut [u8], write: impl Fn(&Pixel) -> [u8; N]) {
    for (pixel, bytes) in row.iter().zip(out.as_chunks_mut::<N>().0) {
        *bytes = write(pixel);
    }
}

/// Writes pixels that share some of their bytes with the next one. `N` is the size of two. At the end of an odd row the
/// next pixel is missing.
fn pairs<const N: usize>(row: &[Pixel], out: &mut [u8], write: impl Fn(&Pixel, Option<&Pixel>) -> [u8; N]) {
    for (pixels, bytes) in row.chunks(2).zip(out.as_chunks_mut::<N>().0) {
        *bytes = write(&pixels[0], pixels.get(1));
    }
}

fn join<const N: usize, const M: usize>(channels: impl IntoIterator<Item = [u8; M]>) -> [u8; N] {
    let mut bytes = [0; N];
    for (bytes, channel) in bytes.as_chunks_mut::<M>().0.iter_mut().zip(channels) {
        *bytes = channel;
    }
    bytes
}

fn shorts<const N: usize>(pixel: &Pixel, write: impl Fn(f32) -> u16) -> [u8; N] {
    join(pixel.iter().map(|&value| write(value).to_le_bytes()))
}

fn words<const N: usize>(pixel: &Pixel, write: impl Fn(f32) -> u32) -> [u8; N] {
    join(pixel.iter().map(|&value| write(value).to_le_bytes()))
}

fn round(value: f32) -> i32 {
    value.round_ties_even() as i32
}

/// 8 bits, rounded.
fn byte(value: f32) -> u8 {
    (saturate(value + BYTE_BIAS) * 255.0) as u8
}

fn unorm_16(value: f32) -> u16 {
    (saturate(value) * 65535.0 + 0.5) as u16
}

fn half(value: f32) -> u16 {
    float_to_half(limit_number(value, -LARGEST_HALF, LARGEST_HALF))
}

/// Writes a channel into some bits of a number the way DirectXMath does: it is moved there first, by its scale, and
/// then cut to its bits. So only the lowest channel is rounded properly.
fn place(channel: f32, scale: f32, bits: u32) -> u32 {
    round(channel * scale) as u32 & bits
}

fn pack_10(channels: [u32; 4]) -> [u8; 4] {
    (channels[0] | (channels[1] << 10) | (channels[2] << 20) | (channels[3] << 30)).to_le_bytes()
}

fn unorm_10(pixel: &Pixel) -> [u32; 4] {
    let [red, green, blue, alpha] = pixel.map(saturate);
    [red * 1023.0, green * 1023.0, blue * 1023.0, alpha * 3.0].map(|value| value as u32)
}

fn swap_red_blue(&[red, green, blue, alpha]: &Pixel) -> Pixel {
    [blue, green, red, alpha]
}

fn float_to_unsigned(value: f32) -> u32 {
    let value = max(value, 0.0);
    if value > 4_294_967_040.0 {
        u32::MAX
    } else {
        value as u32
    }
}

fn float_to_signed(value: f32) -> u32 {
    if value.is_nan() {
        0x8000_0000
    } else {
        value as i32 as u32
    }
}

/// Writes a row. `threshold` is the alpha above which the one bit of alpha of a format is set. The same formats can be
/// written as read.
pub(crate) fn store_row(format: DxgiFormat, row: &[Pixel], out: &mut [u8], threshold: f32) -> Result<()> {
    match format.0 {
        dxgi::R32G32B32A32_FLOAT => each::<16>(row, out, |pixel| words(pixel, f32::to_bits)),
        dxgi::R32G32B32_FLOAT => each::<12>(row, out, |pixel| words(pixel, f32::to_bits)),
        dxgi::R32G32_FLOAT => each::<8>(row, out, |pixel| words(pixel, f32::to_bits)),
        dxgi::R32_FLOAT | dxgi::D32_FLOAT => each::<4>(row, out, |pixel| words(pixel, f32::to_bits)),
        dxgi::R32G32B32A32_UINT => each::<16>(row, out, |pixel| words(pixel, float_to_unsigned)),
        dxgi::R32G32B32_UINT => each::<12>(row, out, |pixel| words(pixel, float_to_unsigned)),
        dxgi::R32G32_UINT => each::<8>(row, out, |pixel| words(pixel, float_to_unsigned)),
        dxgi::R32_UINT => each::<4>(row, out, |pixel| words(pixel, float_to_unsigned)),
        dxgi::R32G32B32A32_SINT => each::<16>(row, out, |pixel| words(pixel, float_to_signed)),
        dxgi::R32G32B32_SINT => each::<12>(row, out, |pixel| words(pixel, float_to_signed)),
        dxgi::R32G32_SINT => each::<8>(row, out, |pixel| words(pixel, float_to_signed)),
        dxgi::R32_SINT => each::<4>(row, out, |pixel| words(pixel, float_to_signed)),

        dxgi::R16G16B16A16_FLOAT => each::<8>(row, out, |pixel| shorts(pixel, half)),
        dxgi::R16G16_FLOAT => each::<4>(row, out, |pixel| shorts(pixel, half)),
        dxgi::R16_FLOAT => each::<2>(row, out, |pixel| shorts(pixel, half)),
        dxgi::R16G16B16A16_UNORM => each::<8>(row, out, |pixel| shorts(pixel, unorm_16)),
        dxgi::R16G16_UNORM => each::<4>(row, out, |pixel| shorts(pixel, unorm_16)),
        dxgi::R16_UNORM | dxgi::D16_UNORM => each::<2>(row, out, |pixel| shorts(pixel, unorm_16)),
        dxgi::R16G16B16A16_UINT => each::<8>(row, out, |pixel| shorts(pixel, |v| round(limit(v, 0.0, 65535.0)) as u16)),
        dxgi::R16G16_UINT => each::<4>(row, out, |pixel| shorts(pixel, |v| round(limit(v, 0.0, 65535.0)) as u16)),
        dxgi::R16G16B16A16_SNORM => {
            each::<8>(row, out, |pixel| shorts(pixel, |v| round(limit(v, -1.0, 1.0) * 32767.0) as u16));
        }
        dxgi::R16G16_SNORM => {
            each::<4>(row, out, |pixel| shorts(pixel, |v| round(limit(v, -1.0, 1.0) * 32767.0) as u16));
        }
        dxgi::R16G16B16A16_SINT => {
            each::<8>(row, out, |pixel| shorts(pixel, |v| round(limit(v, -32767.0, 32767.0)) as u16));
        }
        dxgi::R16G16_SINT => each::<4>(row, out, |pixel| shorts(pixel, |v| round(limit(v, -32767.0, 32767.0)) as u16)),
        // A single channel is rounded otherwise than several: whole numbers are cut, signed ones rounded away from 0.
        dxgi::R16_UINT => each::<2>(row, out, |pixel| shorts(pixel, |v| v as u16)),
        dxgi::R16_SNORM => {
            each::<2>(row, out, |pixel| shorts(pixel, |v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16))
        }
        dxgi::R16_SINT => each::<2>(row, out, |pixel| shorts(pixel, |v| v.clamp(-32767.0, 32767.0) as i16 as u16)),

        dxgi::R8G8B8A8_UNORM | dxgi::R8G8B8A8_UNORM_SRGB => each(row, out, |pixel| pixel.map(byte)),
        dxgi::B8G8R8A8_UNORM | dxgi::B8G8R8A8_UNORM_SRGB => each(row, out, |pixel| swap_red_blue(pixel).map(byte)),
        dxgi::B8G8R8X8_UNORM | dxgi::B8G8R8X8_UNORM_SRGB => {
            each(row, out, |&[red, green, blue, _]| [byte(blue), byte(green), byte(red), 255]);
        }
        dxgi::R8G8B8A8_UINT => each(row, out, |pixel| {
            // The second and fourth channel are moved one bit less and doubled, to keep the number positive.
            let [red, green, blue, alpha] = pixel.map(|value| limit(value, 0.0, 255.0));
            let doubled = place(green, 128.0, 0x7F80) | place(alpha, 8_388_608.0, 0x7F80_0000);
            (place(red, 1.0, 0xFF) | place(blue, 65536.0, 0xFF_0000) | (doubled << 1)).to_le_bytes()
        }),
        dxgi::R8G8B8A8_SNORM => each(row, out, |pixel| {
            let scales = [127.0, 127.0 * 256.0, 127.0 * 65536.0, 127.0 * 16_777_216.0];
            let mut bytes = [0; 4];
            for i in 0..4 {
                bytes[i] = (((limit(pixel[i], -1.0, 1.0) * scales[i]) as i32) >> (8 * i)) as u8;
            }
            bytes
        }),
        dxgi::R8G8B8A8_SINT => each(row, out, |pixel| {
            let [red, green, blue, alpha] = pixel.map(|value| limit(value, -127.0, 127.0));
            let low = place(red, 1.0, 0xFF) | place(green, 256.0, 0xFF00);
            (low | place(blue, 65536.0, 0xFF_0000) | place(alpha, 16_777_216.0, 0xFF00_0000)).to_le_bytes()
        }),
        dxgi::R8G8_UNORM => {
            each(row, out, |&[red, green, ..]| [red, green].map(|value| (saturate(value) * 255.0 + 0.5) as u8));
        }
        dxgi::R8G8_UINT => {
            each(row, out, |&[red, green, ..]| [red, green].map(|value| round(limit(value, 0.0, 255.0)) as u8));
        }
        dxgi::R8G8_SNORM => {
            each(row, out, |&[red, green, ..]| [red, green].map(|value| round(limit(value, -1.0, 1.0) * 127.0) as u8));
        }
        dxgi::R8G8_SINT => {
            each(row, out, |&[red, green, ..]| [red, green].map(|value| round(limit(value, -127.0, 127.0)) as u8));
        }
        // Not rounded, unlike two or four channels of 8 bits.
        dxgi::R8_UNORM => each(row, out, |pixel| [(saturate(pixel[0]) * 255.0) as u8]),
        dxgi::A8_UNORM => each(row, out, |pixel| [(saturate(pixel[3]) * 255.0) as u8]),
        dxgi::R8_UINT => each(row, out, |pixel| [pixel[0] as u8]),
        dxgi::R8_SNORM => each(row, out, |pixel| [(pixel[0].clamp(-1.0, 1.0) * 127.0).round() as i8 as u8]),
        dxgi::R8_SINT => each(row, out, |pixel| [pixel[0].clamp(-127.0, 127.0) as i8 as u8]),
        dxgi::R1_UNORM => {
            for (pixels, bits) in row.chunks(8).zip(out) {
                *bits = (pixels.iter().enumerate())
                    .fold(0, |bits, (i, pixel)| bits | (u8::from(pixel[0] > 0.25) << (7 - i)));
            }
        }

        dxgi::D32_FLOAT_S8X24_UINT => each(row, out, |pixel| {
            let [a, b, c, d] = pixel[0].to_le_bytes();
            [a, b, c, d, pixel[1] as u8, 0, 0, 0]
        }),
        dxgi::D24_UNORM_S8_UINT => each(row, out, |pixel| {
            let [a, b, c, _] = ((limit_number(pixel[0], 0.0, 1.0) * 16_777_215.0) as u32).to_le_bytes();
            [a, b, c, pixel[1] as u8]
        }),

        dxgi::R10G10B10A2_UNORM => each(row, out, |pixel| pack_10(unorm_10(pixel))),
        dxgi::R10G10B10_XR_BIAS_A2_UNORM => each(row, out, |&[red, green, blue, alpha]| {
            let color = |value: f32| limit(value * 510.0 + 384.0, 0.0, 1023.0) as u32;
            pack_10([color(red), color(green), color(blue), limit(alpha * 3.0, 0.0, 3.0) as u32])
        }),
        dxgi::R10G10B10A2_UINT => each(row, out, |&[red, green, blue, alpha]| {
            let color = |value: f32| limit(value, 0.0, 1023.0) as u32;
            pack_10([color(red), color(green), color(blue), limit(alpha, 0.0, 3.0) as u32])
        }),
        dxgi::R10G10B10_SNORM_A2_UNORM => each(row, out, |&[red, green, blue, alpha]| {
            let color = |value: f32| limit(value, -1.0, 1.0);
            let low = place(color(red), 511.0, 0x3FF) | place(color(green), 511.0 * 1024.0, 0xF_FC00);
            // Alpha is moved one bit less and doubled, to keep the number positive.
            let alpha = place(saturate(alpha), 3.0 * 536_870_912.0, 0x6000_0000) << 1;
            (low | place(color(blue), 511.0 * 1_048_576.0, 0x3FF0_0000) | alpha).to_le_bytes()
        }),
        dxgi::R10G10B10_7E3_A2_FLOAT => each(row, out, |pixel| xbox_float(pixel, 7, 31.875)),
        dxgi::R10G10B10_6E4_A2_FLOAT => each(row, out, |pixel| xbox_float(pixel, 6, 508.0)),
        dxgi::R11G11B10_FLOAT => each(row, out, |pixel| pack_float3(pixel).to_le_bytes()),
        dxgi::R9G9B9E5_SHAREDEXP => each(row, out, |pixel| pack_shared_exponent(pixel).to_le_bytes()),

        dxgi::B5G6R5_UNORM => each(row, out, |&[red, green, blue, _]| {
            let bits = |value: f32, largest: f32| round(limit(value * largest, 0.0, largest)) as u16;
            ((bits(red, 31.0) << 11) | (bits(green, 63.0) << 5) | bits(blue, 31.0)).to_le_bytes()
        }),
        dxgi::B5G5R5A1_UNORM => each(row, out, |&[red, green, blue, alpha]| {
            let bits = |value: f32| round(limit(value * 31.0, 0.0, 31.0)) as u16;
            let alpha = u16::from(alpha > threshold) << 15;
            (alpha | (bits(red) << 10) | (bits(green) << 5) | bits(blue)).to_le_bytes()
        }),
        dxgi::B4G4R4A4_UNORM => each(row, out, |pixel| pack_4(swap_red_blue(pixel))),
        dxgi::A4B4G4R4_UNORM => each(row, out, |&[red, green, blue, alpha]| pack_4([alpha, blue, green, red])),
        dxgi::R4G4_UNORM => each(row, out, |&[red, green, ..]| [pack_4([red, green, 0.0, 0.0])[0]]),

        dxgi::R8G8_B8G8_UNORM => pairs(row, out, |&[red, green, blue, _], next| {
            [red, green, blue, next.map_or(0.0, |next| next[1])].map(byte)
        }),
        dxgi::G8R8_G8B8_UNORM => pairs(row, out, |&[red, green, blue, _], next| {
            [green, red, next.map_or(0.0, |next| next[1]), blue].map(byte)
        }),

        dxgi::AYUV => each(row, out, |pixel| {
            let [red, green, blue, alpha] = cut_8(pixel);
            let [y, u, v] = YUV_8.encode([red, green, blue]);
            [v, u, y, alpha].map(|value| value.clamp(0, 255) as u8)
        }),
        dxgi::Y410 => each(row, out, |pixel| {
            let [red, green, blue, alpha] = unorm_10(pixel);
            let [y, u, v] = YUV_10.encode([red, green, blue].map(i64::from)).map(|value| value.clamp(0, 1023) as u32);
            pack_10([u, y, v, alpha])
        }),
        dxgi::Y416 => each::<8>(row, out, |pixel| {
            let [red, green, blue, alpha] = pixel.map(|value| i64::from(unorm_16(value)));
            let [y, u, v] = YUV_16.encode([red, green, blue]);
            join([u, y, v, alpha].map(|value| (value.clamp(0, 65535) as u16).to_le_bytes()))
        }),
        dxgi::YUY2 => pairs(row, out, |pixel, next| yuv_pair(&YUV_8, pixel, next, cut_8).map(|value| value as u8)),
        dxgi::Y210 => pairs::<8>(row, out, |pixel, next| {
            let channels = yuv_pair(&YUV_10, pixel, next, |pixel| unorm_10(pixel).map(i64::from));
            join(channels.map(|value| ((value as u16) << 6).to_le_bytes()))
        }),
        dxgi::Y216 => pairs::<8>(row, out, |pixel, next| {
            let channels = yuv_pair(&YUV_16, pixel, next, |pixel| pixel.map(|value| i64::from(unorm_16(value))));
            join(channels.map(|value| (value as u16).to_le_bytes()))
        }),
        _ => return Err(CodecError::NOT_SUPPORTED),
    }
    Ok(())
}

/// 8 bits that aren't rounded, for the formats that are calculated from them.
fn cut_8(pixel: &Pixel) -> [i64; 4] {
    pixel.map(|value| (saturate(value) * 255.0) as i64)
}

fn pack_4(channels: [f32; 4]) -> [u8; 2] {
    let [a, b, c, d] = channels.map(|value| round(limit(value * 15.0, 0.0, 15.0)) as u8);
    [a | (b << 4), c | (d << 4)]
}

fn xbox_float(&[red, green, blue, alpha]: &Pixel, mantissa_bits: u32, largest: f32) -> [u8; 4] {
    let color = |value: f32| pack_xbox_float(limit_number(value, 0.0, largest), mantissa_bits);
    pack_10([color(red), color(green), color(blue), limit_number(alpha * 3.0, 0.0, 3.0) as u32])
}

/// Two pixels as the brightness of the first, the shared u, the brightness of the second and the shared v. A missing
/// pixel is black.
fn yuv_pair(yuv: &Yuv, first: &Pixel, second: Option<&Pixel>, cut: impl Fn(&Pixel) -> [i64; 4]) -> [i64; 4] {
    let convert = |pixel: &Pixel| {
        let [red, green, blue, _] = cut(pixel);
        yuv.encode([red, green, blue])
    };
    let [y, u, v] = convert(first);
    let [next, next_u, next_v] = convert(second.unwrap_or(&[0.0; 4]));
    [y, (u + next_u) >> 1, next, (v + next_v) >> 1].map(|value| value.clamp(0, yuv.largest))
}
