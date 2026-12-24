//! Decoding and encoding whole files, and what is said about the textures of a TPF file.

use crate::common::{assert_bytes, Case, Topic, BYTES, BYTES_SRGB};
use sb_assets::tpf::{DxgiFormat, Platform, Texture, Tpf};
use sb_texture::dds::{self, HeaderStyle, Metadata};
use sb_texture::{
    decode_dds, decode_image_file, encode, encode_image, format_label, get_dds_bytes, get_info, is_editable, is_srgb,
    suggest_format_byte, with_game_four_cc, EncodeRequest, Image, TextureInfo, CHOICES,
};

#[test]
fn textures_decode_to_the_same_pixels() {
    let topic = Topic::open("decode");
    for case in topic.cases() {
        let name = case.name();
        match (decode_dds(case.blob(0)), case.error) {
            (Err(error), Some(wanted)) => assert_eq!(error.0, wanted, "{name}"),
            (Ok(image), None) => {
                assert_eq!((image.width(), image.height()), (case.number(1), case.number(2)), "{name}");
                assert_bytes(image.pixels(), case.blob(3), &name);
                let srgb = is_srgb(Metadata::read_dds(case.blob(0)).unwrap().format);
                assert_eq!(image.format(), if srgb { BYTES_SRGB } else { BYTES }, "{name}");
            }
            (result, wanted) => panic!("{name}: {:?} instead of {wanted:?}", result.map(|image| image.format())),
        }
    }
}

pub fn request(case: &Case) -> EncodeRequest {
    EncodeRequest {
        format: case.format(2),
        header: if case.flag(3) { HeaderStyle::Dx10 } else { HeaderStyle::Legacy },
        four_cc: Some(case.words[4]).filter(|name| *name != "-").map(str::to_owned),
        mip_levels: case.number(5),
        size: Some((case.number(6), case.number(7))),
    }
}

#[test]
fn encoded_textures_match() {
    let topic = Topic::open("encode");
    for case in topic.cases() {
        let name = case.name();
        let request = request(&case);
        match (encode(case.blob(0), case.words[1], &request), case.error) {
            (Err(error), Some(wanted)) => assert_eq!(error.0, wanted, "{name}"),
            (Ok(texture), None) => {
                assert_bytes(&texture.dds, case.blob(12), &name);
                let facts = (texture.width, texture.height, texture.mip_levels, texture.passed_through);
                assert_eq!(facts, (case.number(8), case.number(9), case.number(10), case.flag(11)), "{name}");
                assert_eq!(texture.format, request.format);
                if case.words[1] == ".png" {
                    let image = decode_image_file(case.blob(0)).unwrap();
                    assert_eq!(encode_image(image, &request), Ok(texture), "{name}");
                }
            }
            (result, wanted) => panic!("{name}: {:?} instead of {wanted:?}", result.map(|texture| texture.format)),
        }
    }
}

#[test]
fn only_rgba_images_can_be_encoded() {
    let image = Image::zeroed(DxgiFormat(71), 4, 4).unwrap();
    let error = encode_image(image, &EncodeRequest { format: BYTES, ..Default::default() }).unwrap_err();
    assert_eq!(error.0, "Failed to encode an image of DXGI format 71 (0x80070057)");
}

#[test]
fn bc5_is_called_as_the_games_call_it() {
    let file = |name: &[u8]| [&[7; 0x54], name, &[7; 9]].concat();
    assert_eq!(with_game_four_cc(file(b"BC5U")), file(b"ATI2"));
    assert_eq!(with_game_four_cc(file(b"BC4U")), file(b"BC4U"));
    assert_eq!(with_game_four_cc(vec![1; 0x57]), [1; 0x57]);
}

fn tpf(platform: Platform, textures: Vec<Texture>) -> Tpf {
    Tpf { textures, platform, encoding: 0, flag2: 0, layout: None }
}

fn texture(format: u32, byte: u8, platform: Platform) -> Texture {
    let image = Image::zeroed(DxgiFormat(format), 16, 8).unwrap();
    let file = dds::Texture::from_levels(vec![image]).unwrap().write_dds(HeaderStyle::Legacy).unwrap();
    Texture::from_dds("texture", byte, 0, file.into(), platform).unwrap()
}

#[test]
fn labels_infos_and_format_bytes_match() {
    let topic = Topic::open("info");
    let mut labels = Vec::new();
    for case in topic.cases() {
        let name = case.name();
        match case.words[0] {
            "label" => {
                let format = case.format(1);
                // SoulsFormats counts these formats on from 115, but DXGI has them at 130 to 132
                if (116..=119).contains(&format.0) {
                    assert_eq!(format_label(format), format!("DXGI {}", format.0));
                } else {
                    assert_eq!(format_label(format), case.words[2..].join(" "));
                }
                labels.push(format_label(format));
            }
            "info" => {
                let mut texture = texture(71, 0, Platform::Pc);
                texture.bytes = case.blob(1).into();
                let info = get_info(&tpf(Platform::Pc, Vec::new()), &texture);
                let wanted = TextureInfo {
                    width: case.number(2),
                    height: case.number(3),
                    mip_levels: case.number(4),
                    format: case.format(5),
                    dx10_header: case.flag(6),
                    kind: texture.r#type,
                    readable: case.flag(7),
                    four_cc: Some(case.words[9]).filter(|name| *name != "-").map(|name| name.replace("\\0", "\0")),
                };
                assert_eq!(info, wanted, "{name}");
                assert_eq!(info.format_name(), case.words[8], "{name}");
            }
            _ => {
                let byte = suggest_format_byte(case.words[1], None, case.format(2), None);
                assert_eq!(byte, case.number::<u8>(3), "{name}");
                let lower = suggest_format_byte(&case.words[1].to_lowercase(), None, case.format(2), None);
                assert_eq!(byte, lower);
            }
        }
    }
    assert_eq!(CHOICES.map(|(format, label)| labels[format.0 as usize] == label), [true; 14]);
}

#[test]
fn the_format_byte_of_the_same_file_comes_first() {
    let mut broken = texture(77, 1, Platform::Pc);
    broken.bytes = broken.bytes[..100].into();
    let textures =
        vec![broken, texture(77, 2, Platform::Pc), texture(71, 3, Platform::Pc), texture(77, 4, Platform::Pc)];
    let tpf = tpf(Platform::Pc, textures);
    let suggest = |format, exclude| suggest_format_byte("ER", Some(&tpf), DxgiFormat(format), exclude);
    assert_eq!(suggest(77, None), 2);
    assert_eq!(suggest(77, Some(1)), 4);
    assert_eq!(suggest(71, Some(1)), 3);
    assert_eq!(suggest(71, Some(2)), 0);
    // The format of the broken one isn't known, which isn't the same as the format called unknown
    assert_eq!(suggest(0, None), 102);
}

#[test]
fn textures_of_consoles_get_a_header() {
    let texture = texture(71, 0, Platform::Ps4);
    let tpf = tpf(Platform::Ps4, vec![texture.clone()]);
    let info = get_info(&tpf, &texture);
    assert_eq!((info.width, info.height, info.format.0, info.readable), (16, 8, 71, true));
    let file = get_dds_bytes(Some(&tpf), &texture).unwrap();
    assert_eq!(file, get_dds_bytes(None, &texture).unwrap());
    assert_eq!((decode_dds(&file).unwrap().width(), &file[..4]), (16, &b"DDS "[..]));
    assert!(!is_editable(Some(&tpf)));
    assert!(!is_editable(None));

    // The platform of the file counts, not that of the texture
    let pc = self::tpf(Platform::Pc, Vec::new());
    assert!(is_editable(Some(&pc)));
    assert_eq!(get_dds_bytes(Some(&pc), &texture).unwrap(), texture.bytes);
    assert!(!get_info(&pc, &texture).readable);
}
