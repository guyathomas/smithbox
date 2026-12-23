//! What is made of the textures of the games without a graphics card, compared with what the C# program puts on one
//! (parity-app/Generators/RendererTextures.cs)

#[path = "common/textures.rs"]
mod files;

use std::collections::BTreeMap;

use files::{cube, dx10, noise, read};
use sb_assets::tpf::{Dds, DxgiFormat, HeaderDxt10, PixelFormat, Platform, TexHeader, TexType, Texture};
use sb_render::textures::*;
use wgpu::TextureFormat;

/// FNV-1a, folded to 32 bits
fn hash(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("{:08x}", (hash ^ hash >> 32) as u32)
}

/// Vulkan's name of a format, as the C# has it
fn vulkan_name(format: TextureFormat) -> &'static str {
    match format {
        TextureFormat::Rgba8Unorm => "R8G8B8A8Unorm",
        TextureFormat::Rgba8UnormSrgb => "R8G8B8A8Srgb",
        TextureFormat::Bgra8Unorm => "B8G8R8A8Unorm",
        TextureFormat::Bgra8UnormSrgb => "B8G8R8A8Srgb",
        TextureFormat::Rgba16Float => "R16G16B16A16Sfloat",
        TextureFormat::Bc1RgbaUnorm => "Bc1RgbaUnormBlock",
        TextureFormat::Bc1RgbaUnormSrgb => "Bc1RgbaSrgbBlock",
        TextureFormat::Bc2RgbaUnorm => "Bc2UnormBlock",
        TextureFormat::Bc2RgbaUnormSrgb => "Bc2SrgbBlock",
        TextureFormat::Bc3RgbaUnorm => "Bc3UnormBlock",
        TextureFormat::Bc3RgbaUnormSrgb => "Bc3SrgbBlock",
        TextureFormat::Bc4RUnorm => "Bc4UnormBlock",
        TextureFormat::Bc4RSnorm => "Bc4SnormBlock",
        TextureFormat::Bc5RgUnorm => "Bc5UnormBlock",
        TextureFormat::Bc5RgSnorm => "Bc5SnormBlock",
        TextureFormat::Bc6hRgbUfloat => "Bc6hUfloatBlock",
        TextureFormat::Bc6hRgbFloat => "Bc6hSfloatBlock",
        TextureFormat::Bc7RgbaUnorm => "Bc7UnormBlock",
        TextureFormat::Bc7RgbaUnormSrgb => "Bc7SrgbBlock",
        other => panic!("{other:?}"),
    }
}

/// A line of the fixture: what a texture is made of, and what the C# made of it
struct Case<'a> {
    texture: Texture,
    sizes: Sizes,
    expected: Vec<&'a str>,
}

impl<'a> Case<'a> {
    fn new(line: &'a str, data: &[u8]) -> Self {
        let (input, expected) = line.split_once(" | ").unwrap();
        let words: Vec<&str> = input.split(' ').collect();
        let number = |index: usize| words[index].parse::<i64>().unwrap() as u32;
        let platform = match words[0] {
            "PC" => Platform::Pc,
            "PS3" => Platform::Ps3,
            "PS4" => Platform::Ps4,
            "NintendoSwitch2" => Platform::NintendoSwitch2,
            "Xbox360" => Platform::Xbox360,
            "Xbone" => Platform::Xbone,
            "PS5" => Platform::Ps5,
            other => panic!("{other}"),
        };
        let [format, kind, width, height, count, mips, dxgi_format, flags] = [1, 2, 3, 4, 5, 6, 7, 8].map(number);
        let four_cc = u32::from_str_radix(words[9], 16).unwrap();
        let four_cc: String = four_cc.to_be_bytes().map(char::from).iter().collect();
        let [bits, red, alpha, caps2, dimension] = [10, 11, 12, 13, 14].map(number);
        let name = words[15];

        let mut bytes = data[..number(17) as usize].to_vec();
        if platform == Platform::Pc {
            let dxgi_format = DxgiFormat(dxgi_format);
            let header10 = HeaderDxt10 { dxgi_format, resource_dimension: dimension, ..Default::default() };
            let dds = Dds {
                dw_width: width as i32,
                dw_height: height as i32,
                dw_depth: count as i32,
                dw_mip_map_count: mips as i32,
                dw_caps2: caps2,
                header10: (four_cc == "DX10").then_some(header10),
                ddspf: PixelFormat {
                    dw_flags: flags,
                    dw_four_cc: four_cc,
                    dw_rgb_bit_count: bits as i32,
                    dw_r_bit_mask: red,
                    dw_a_bit_mask: alpha,
                    ..Default::default()
                },
                ..Default::default()
            };
            bytes = dds.write(&bytes).unwrap();
        }
        let header = TexHeader {
            width: width as i16,
            height: height as i16,
            texture_count: count as i32,
            dxgi_format: dxgi_format as i32,
            ..Default::default()
        };
        let texture = Texture {
            name: if name == "-" { String::new() } else { name.to_owned() },
            platform,
            format: format as u8,
            r#type: TexType::try_from(kind as u8).unwrap(),
            mipmaps: mips as u8,
            bytes: bytes.into(),
            header: Some(header),
            ..Default::default()
        };
        let sizes = if number(16) == 1 { Sizes::WholeBlocks } else { Sizes::Any };
        Self { texture, sizes, expected: expected.split(' ').collect() }
    }
}

/// What the C# has in all layers of a level. It copies the six faces of a cube at once, as if those of a level were next to
/// each other. But a face has all of its levels first, so with several levels only the first face is right.
fn csharp_level(data: &TextureData, level: u32) -> Vec<u8> {
    let all: Vec<u8> = (0..data.layers()).flat_map(|layer| chain(data, layer)).collect();
    let start: usize = (0..level).map(|level| data.level(0, level).len()).sum();
    all[start..start + data.level(0, level).len() * data.layers() as usize].to_vec()
}

fn chain(data: &TextureData, layer: u32) -> Vec<u8> {
    (0..data.levels).flat_map(|level| data.level(layer, level)).copied().collect()
}

/// The bytes in the format of the C#, B5G5R5A1, for which there is none in wgpu
fn to_bgr5a1(rgba: &[u8]) -> Vec<u8> {
    let pack = |&[r, g, b, a]: &[u8; 4]| {
        let [r, g, b, a] = [r >> 3, g >> 3, b >> 3, a >> 7].map(u16::from);
        (a << 15 | r << 10 | g << 5 | b).to_le_bytes()
    };
    rgba.as_chunks().0.iter().flat_map(pack).collect()
}

/// As the fixture describes a texture that was uploaded
fn describe(data: &TextureData, is_bgr5a1: bool) -> Vec<String> {
    let kind = match data.kind {
        TextureKind::D2 => "2D",
        TextureKind::Cube => "Cube",
        TextureKind::Volume => "Volume",
    };
    let size = data.size();
    // The table, then the shape of the texture
    let mut words = vec![kind.to_owned(); 2];
    words.extend([size.width, size.height, size.depth_or_array_layers].map(|side| side.to_string()));
    words.push(if is_bgr5a1 { "B5G5R5A1UnormPack16" } else { vulkan_name(data.format) }.to_owned());
    words.push(u32::from(data.legacy_srgb_bc1).to_string());
    words.extend((0..data.levels).map(|level| {
        let bytes = csharp_level(data, level);
        hash(&if is_bgr5a1 { to_bgr5a1(&bytes) } else { bytes })
    }));
    words
}

/// The words that can be compared. Of a texture that isn't in whole blocks, the C# shows levels whose data doesn't fit them.
fn comparable(texture: &Texture, actual: &[String], expected: &[&str]) -> usize {
    let dds = Dds::from_bytes(&texture.bytes);
    let is_cut = dds.is_ok_and(|dds| (dds.dw_width | dds.dw_height) % 4 != 0) && actual[5].starts_with("Bc");
    if is_cut {
        actual.len().min(expected.len())
    } else {
        expected.len()
    }
}

/// What the C# has, and whether it is the same here
fn compare(line: &str, data: &[u8]) -> Result<&'static str, String> {
    let Case { texture, sizes, expected } = Case::new(line, data);
    let differs = |actual: String| Err(format!("{line}\n    {actual}"));
    let data = match (TextureData::from_tpf(&texture, sizes), &expected[..]) {
        (Err(TextureError::NotShown(_)), ["silent"]) => return Ok("silent"),
        // It has the first slice in the table of volumes, which can't hold it
        (Err(TextureError::NotShown(NotShown::Ps4Volume)), ["Volume", "2D", ..]) => return Ok("volume of the PS4"),
        (Err(TextureError::NotShown(reason)), _) => return differs(reason.to_string()),
        (Err(_), ["logged" | "error"]) => return Ok("error"),
        (Err(error), _) => return differs(error.to_string()),
        // Formats whose blocks it doesn't know, and pixels that it can't untile. Another test looks at what they become.
        (Ok(_), ["error"])
            if texture.platform == Platform::Ps4 && matches!(texture.format, 24 | 33 | 38 | 105 | 112 | 113) =>
        {
            return Ok("only here");
        }
        (Ok(data), _) => data,
    };
    let actual = describe(&data, expected.get(5) == Some(&"B5G5R5A1UnormPack16"));
    let count = comparable(&texture, &actual, &expected);
    if actual.len() < count || actual[..count] != expected[..count] {
        return differs(actual.join(" "));
    }
    Ok(match data.kind {
        TextureKind::D2 => "2D",
        TextureKind::Cube => "cube",
        TextureKind::Volume => "volume",
    })
}

#[test]
fn textures_become_what_csharp_makes_of_them() {
    let data = noise(1, 0x100000);
    let mut wrong = Vec::new();
    let mut same = BTreeMap::<String, usize>::new();
    for line in include_str!("fixtures/textures/tpf.txt").lines() {
        match compare(line, &data) {
            Ok(what) => *same.entry(format!("{} {what}", line.split(' ').next().unwrap())).or_default() += 1,
            Err(difference) => wrong.push(difference),
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong[..wrong.len().min(20)].join("\n"));
    let same: Vec<_> = same.iter().map(|(what, count)| (what.as_str(), *count)).collect();
    assert_eq!(
        same,
        [
            ("NintendoSwitch2 2D", 42),
            ("NintendoSwitch2 cube", 13),
            ("NintendoSwitch2 silent", 6),
            ("PC 2D", 385),
            ("PC cube", 76),
            ("PC error", 232),
            ("PC silent", 32),
            ("PC volume", 50),
            ("PS3 2D", 156),
            ("PS3 cube", 44),
            ("PS3 error", 28),
            ("PS3 silent", 2),
            ("PS3 volume", 2),
            ("PS4 2D", 400),
            ("PS4 cube", 19),
            ("PS4 error", 15),
            ("PS4 only here", 153),
            ("PS4 silent", 28),
            ("PS4 volume of the PS4", 1),
            ("PS5 silent", 1),
            ("Xbone silent", 1),
            ("Xbox360 silent", 1),
        ]
    );
}

/// The same on PC and on the PS4. The files are made by the C# library's way of writing them (`Texture::from_dds`).
#[test]
fn textures_of_the_ps4_have_the_pixels_they_were_made_of() {
    let pixels = noise(6, 0x300000);
    let same = |dxgi_format, format, size, levels, shape: fn(Texture) -> Texture| {
        let on_pc = shape(dx10(dxgi_format, size, levels, &pixels));
        let on_ps4 = Texture::from_dds("texture", format, 0, on_pc.bytes.clone(), Platform::Ps4).unwrap();
        // Of an array the first texture is shown
        let on_pc = if size[2] > 1 { shape(dx10(dxgi_format, [size[0], size[1], 1], levels, &pixels)) } else { on_pc };
        let what = format!("DXGI {dxgi_format}, {size:?}, {levels} levels");
        let (on_pc, on_ps4) = (read(&on_pc), read(&on_ps4));
        assert_eq!((on_ps4.kind, on_ps4.format, on_ps4.levels), (on_pc.kind, on_pc.format, on_pc.levels), "{what}");
        for (layer, level) in (0..on_pc.layers()).flat_map(|layer| (0..on_pc.levels).map(move |level| (layer, level))) {
            assert!(on_ps4.level(layer, level) == on_pc.level(layer, level), "{what}: layer {layer}, level {level}");
        }
    };
    // With the number of the TPF format, which the C# needs and doesn't know for the last four
    let formats = [(28, 105), (29, 105), (86, 6), (71, 0), (98, 102), (80, 24), (77, 33), (99, 112), (95, 113)];
    for (dxgi_format, format) in formats {
        for ([width, height], levels) in [
            ([64, 64], 7),
            ([64, 64], 1),
            ([256, 64], 9),
            ([64, 256], 9),
            ([256, 4], 1),
            ([256, 4], 9),
            ([16, 256], 1),
            ([100, 60], 1),
            ([680, 676], 1),
            ([1, 1], 1),
            ([1024, 512], 11),
        ] {
            same(dxgi_format, format, [width, height, 1], levels, |texture| texture);
        }
        for (side, levels) in [(64, 1), (64, 3), (128, 8), (4, 3), (100, 1), (200, 1)] {
            same(dxgi_format, format, [side, side, 1], levels, cube);
        }
        same(dxgi_format, format, [64, 64, 3], 1, |texture| texture);
        same(dxgi_format, format, [64, 64, 3], 5, |texture| texture);
    }
    // The smaller levels of blocks in such sizes can't be written
    same(28, 105, [100, 60, 1], 3, |texture| texture);
    same(28, 105, [100, 100, 1], 7, cube);
}

/// Some files of the PS4 are DDS files already
#[test]
fn a_dds_file_on_the_ps4_is_read_as_one() {
    let mut texture = dx10(71, [64, 64, 1], 1, &noise(7, 0x800));
    let on_pc = read(&texture);
    texture.platform = Platform::Ps4;
    texture.mipmaps = 1;
    texture.header = Some(TexHeader { width: 64, height: 64, dxgi_format: 71, unk2: 0xD, ..Default::default() });
    assert!(read(&texture).level(0, 0) == on_pc.level(0, 0));

    texture.bytes = [b"GNF ", &noise(7, 0x800)[..]].concat().into();
    assert!(matches!(TextureData::from_tpf(&texture, Sizes::Any), Err(TextureError::File(_))));
}

/// Each face of a cube is found, whatever else is wrong with it
#[test]
fn faces_start_where_they_do_in_the_file() {
    let faces = |side: i32, levels, face_size: usize, missing: usize| {
        let bytes: Vec<u8> = (0..6).flat_map(|face| vec![face; face_size]).collect();
        let data = read(&cube(dx10(71, [side, side, 1], levels, &bytes[..bytes.len() - missing])));
        for face in 0..6 {
            let mut bytes = (0..data.levels).flat_map(|level| data.level(face, level));
            assert!(bytes.all(|&byte| byte == face as u8), "{side} pixels a side, face {face}");
        }
        data.levels
    };
    assert_eq!(faces(16, 5, 128 + 32 + 3 * 8, 0), 5);
    // Not in whole blocks, so the smaller levels are there but don't fit
    assert_eq!(faces(9, 4, 72 + 3 * 8, 0), 1);
    // The file ends early
    assert_eq!(faces(16, 5, 128 + 32 + 3 * 8, 1), 4);
    assert_eq!(faces(16, 5, 128 + 32 + 3 * 8, 3 * 8 + 1), 1);
    // The header counts levels that the file doesn't have
    assert_eq!(faces(16, 5, 128 + 32 + 2 * 8, 0), 4);
    assert_eq!(faces(16, 5, 128, 0), 1);
    assert_eq!(faces(9, 4, 72 + 8, 0), 1);
}

#[test]
fn sizes_that_are_not_whole_blocks_keep_the_levels_that_fit() {
    let levels = |width, height, depth| read(&dx10(71, [width, height, depth], 7, &noise(8, 0x10000))).levels;
    // 62 is filled up to 64, whose levels are as many blocks wide
    assert_eq!([levels(62, 100, 1), levels(62, 100, 3), levels(65, 65, 1), levels(66, 9, 1)], [7, 7, 1, 1]);
}

#[test]
fn damaged_textures_are_errors() {
    let error = |texture: &Texture| {
        let error = LoadError::from(TextureData::from_tpf(texture, Sizes::Any).err().unwrap());
        // So somebody is told
        assert!(!error.is_expected());
        error.to_string()
    };
    let bytes = noise(1, 0x4000);
    assert!(error(&dx10(28, [4, 4, 1], 1, &bytes[..63])).contains("63 bytes"));
    assert!(error(&dx10(28, [0, 4, 1], 1, &bytes)).contains("0 x 4"));
    assert!(error(&dx10(28, [4, -4, 1], 1, &bytes)).contains("4 x -4"));
    assert!(error(&dx10(71, [i32::MAX, i32::MAX, i32::MAX], 1, &bytes)).contains("size"));
    assert!(error(&cube(dx10(28, [4, 8, 1], 1, &bytes))).contains("4 x 8"));
    assert!(error(&dx10(40, [4, 4, 1], 1, &bytes)).contains("DXGI format 40"));
    let mut file = dx10(28, [4, 4, 1], 1, &bytes);
    file.bytes = file.bytes[..100].into();
    assert!(matches!(TextureData::from_tpf(&file, Sizes::Any), Err(TextureError::File(_))));
    file.platform = Platform::Ps4;
    file.bytes = [1; 100].into();
    assert!(matches!(TextureData::from_tpf(&file, Sizes::Any), Err(TextureError::File(_))));

    let level = |data: &TextureData, layer, level| data.level(layer, level).len();
    let data = read(&dx10(28, [4, 4, 1], 2, &bytes));
    assert_eq!([level(&data, 0, 0), level(&data, 0, 1), level(&data, 0, 2), level(&data, 1, 0)], [64, 16, 0, 0]);
}

/// Whatever is in a file, it is an error or a texture whose levels are all there
#[test]
fn no_header_is_too_strange() {
    // Those of the Switch 2 become PC files, and sb-assets tests what it does with damaged ones
    const PLATFORMS: [Platform; 3] = [Platform::Pc, Platform::Ps3, Platform::Ps4];
    let bytes = noise(2, 0x4000);
    let numbers = noise(3, 6_000 * 64);
    let mut loaded = [0; 3];
    for (index, numbers) in numbers.as_chunks::<64>().0.iter().enumerate() {
        let numbers: Vec<u32> = numbers.as_chunks().0.iter().map(|&word| u32::from_le_bytes(word)).collect();
        // Of any size, but often small, which gets further
        let number = |index: usize| (numbers[index] >> [28, 26, 24, 16, 0][numbers[index] as usize % 5]) as i32;
        let format = [28, 71, 86, 98, numbers[4] % 116][numbers[4] as usize % 5];
        let pixels = &bytes[..numbers[0] as usize % bytes.len()];
        let size = [number(1), number(2), number(3)];
        let mut texture = dx10(format, size, number(5), pixels);
        if numbers[6].is_multiple_of(4) {
            texture = cube(texture);
        }
        texture.platform = PLATFORMS[index % 3];
        texture.header = Some(TexHeader {
            width: size[0] as i16,
            height: size[1] as i16,
            texture_count: number(7) >> 16,
            unk2: number(8) >> 28,
            dxgi_format: format as i32,
            ..Default::default()
        });
        if texture.platform != Platform::Pc {
            texture.bytes = pixels.into();
        }
        texture.format = numbers[9] as u8;
        texture.mipmaps = number(10) as u8;
        texture.r#type = TexType::try_from(numbers[11] as u8 % 4).unwrap();
        if let Ok(data) = TextureData::from_tpf(&texture, Sizes::Any) {
            loaded[index % 3] += 1;
            assert!(data.levels > 0);
            assert!((0..data.layers()).all(|layer| (0..data.levels).all(|level| !data.level(layer, level).is_empty())));
        }
    }
    assert!(loaded.iter().all(|&loaded| loaded > 100), "{loaded:?}");
}
