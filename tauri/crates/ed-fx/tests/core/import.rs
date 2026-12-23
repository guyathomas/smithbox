//! Files that a user picks as textures, models and animations.

use crate::world::*;
use ed_fx::core::*;
use indexmap::IndexMap;
use sb_assets::tpf::{Dds, DxgiFormat, Tpf};
use sb_containers::{DcxType, ReadOptions};
use sb_contract::*;
use sb_io::SoulsFile;
use serde::Deserialize;
use std::fs;
use std::sync::{Arc, Mutex};

pub const BC3: DxgiFormat = DxgiFormat(77);
const BC7: DxgiFormat = DxgiFormat(98);

/// A codec that gives this file for every image, and notes what it was asked for.
#[derive(Default)]
pub struct Codec {
    encoded: Option<Vec<u8>>,
    asked: Mutex<Vec<(usize, String, DxgiFormat)>>,
}

impl TextureCodec for Codec {
    fn encode(&self, file: &[u8], extension: &str, format: DxgiFormat) -> Result<Vec<u8>> {
        self.asked.lock().unwrap().push((file.len(), extension.to_owned(), format));
        self.encoded.clone().ok_or_else(|| AppError::unsupported("This isn't an image"))
    }

    /// As in the Texture Editor, for the formats in the fixtures.
    fn format_byte(&self, _game: ProjectType, format: DxgiFormat) -> u8 {
        match format.0 {
            71 => 0,
            77 => 5,
            _ => 102,
        }
    }

    fn with_game_names(&self, dds: Vec<u8>) -> Vec<u8> {
        dds
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ImportCase {
    game: String,
    kind: String,
    file: String,
    bytes: String,
    samples: Vec<String>,
    sample_compression: String,
    result: Option<String>,
    compression: String,
    is_wrong: bool,
}

fn compression(name: &str) -> DcxType {
    match name {
        "None" => DcxType::None,
        "DCX_DFLT_10000_44_9" => DcxType::DcxDflt10000_44_9,
        other => panic!("{other}"),
    }
}

/// What the game has: these files, of which the first is the sample.
fn sample_from(kind: ResourceKind, files: &[Vec<u8>], compression: DcxType) -> Option<ResourceSample> {
    let bytes = files.first()?.clone();
    let mut sample = ResourceSample { bytes, compression, file_id: 0, tpf: None, formats: IndexMap::new() };
    if kind == ResourceKind::Texture {
        for file in files {
            let tpf = Tpf::from_bytes(file).unwrap();
            let format = Dds::from_bytes(&tpf.textures[0].headerize().unwrap()).unwrap().dxgi_format();
            sample.formats.entry(format.0).or_insert(tpf.textures[0].format);
            sample.tpf.get_or_insert(tpf);
        }
    }
    Some(sample)
}

fn build(
    kind: ResourceKind,
    file: &[u8],
    extension: &str,
    sample: Option<&ResourceSample>,
    game: ProjectType,
    codec: &Codec,
) -> Result<Vec<u8>, ImportError> {
    let options = ReadOptions::default();
    match kind {
        ResourceKind::Texture => texture_from(file, extension, "s00077_a", sample, game, codec, &options),
        ResourceKind::Model => model_from(file, sample, &options),
        ResourceKind::Animation => animation_from(file, sample, &options),
    }
}

/// `.dds` of `a.dds`, `.tpf` of `a.TPF.dcx`
fn extension(file: &str) -> String {
    let name = file.trim_end_matches(".dcx").to_lowercase();
    name[name.rfind('.').unwrap()..].to_owned()
}

#[test]
fn files_become_what_the_game_has() {
    let cases: Vec<ImportCase> = fixture("imports");
    assert_eq!(cases.len(), 23);
    for (index, case) in cases.iter().enumerate() {
        let game = ProjectType::GAMES.into_iter().find(|game| game.folder() == case.game).unwrap();
        let kind = ResourceKind::from_schema(&case.kind).unwrap();
        let samples: Vec<_> = case.samples.iter().map(|file| from_base64(file)).collect();
        let sample = sample_from(kind, &samples, compression(&case.sample_compression));
        let codec = Codec::default();
        let bytes = from_base64(&case.bytes);
        let result = build(kind, &bytes, &extension(&case.file), sample.as_ref(), game, &codec);
        assert!(codec.asked.lock().unwrap().is_empty(), "{index}: C# can't encode here");
        assert_eq!(result.is_err(), case.is_wrong, "{index}: {result:?}");
        let Ok(result) = result else { continue };
        let (plain, found) = sb_containers::unwrap_dcx(&result, &ReadOptions::default()).unwrap();
        assert_eq!(found, compression(&case.compression), "{index}");
        assert!(*plain == from_base64(case.result.as_deref().unwrap()), "{index}: {} {}", case.game, case.file);
    }
}

/// The first texture of a fixture with this format, as a DDS file, and its TPF.
pub fn texture(format: DxgiFormat) -> (Vec<u8>, Vec<u8>) {
    let cases: Vec<ImportCase> = fixture("imports");
    let files = cases.iter().filter(|case| case.kind == "texture").flat_map(|case| &case.samples);
    let read = |file: Vec<u8>| {
        let dds = Tpf::from_bytes(&file).unwrap().textures[0].headerize().unwrap();
        (dds.to_vec(), file)
    };
    let mut textures = files.map(|file| read(from_base64(file)));
    textures.find(|(dds, _)| Dds::from_bytes(dds).unwrap().dxgi_format() == format).unwrap()
}

#[test]
fn textures_in_other_formats_are_encoded_again() {
    const BC1: DxgiFormat = DxgiFormat(71);
    let cases: Vec<ImportCase> = fixture("imports");
    let case = |game: &str| cases.iter().find(|case| case.game == game && case.kind == "texture").unwrap();
    let encoded = texture(BC3).0;
    let sample = |formats: &[DxgiFormat]| {
        let files: Vec<_> = formats.iter().map(|format| texture(*format).1).collect();
        sample_from(ResourceKind::Texture, &files, DcxType::None)
    };
    let check = |file: &[u8], extension: &str, sample: Option<&ResourceSample>, expected: Option<DxgiFormat>| {
        let codec = Codec { encoded: Some(encoded.clone()), asked: Mutex::default() };
        let result = build(ResourceKind::Texture, file, extension, sample, ProjectType::ER, &codec).unwrap();
        let asked = codec.asked.into_inner().unwrap();
        // It may be asked twice for an image, when what comes of that isn't one of the game's formats
        assert_eq!(asked.first().map(|(_, _, format)| *format), expected);
        let extensions: Vec<_> = asked.iter().map(|(_, extension, _)| extension.as_str()).collect();
        assert_eq!(extensions.first().copied(), expected.map(|_| extension));
        let tpf = Tpf::from_bytes(&result).unwrap();
        assert_eq!((tpf.textures.len(), &*tpf.textures[0].name), (1, "s00077_a"));
        tpf.textures[0].format
    };
    assert_eq!(check(b"image", ".png", None, Some(BC7)), 5);
    assert_eq!(check(b"image", ".png", sample(&[BC7, BC3]).as_ref(), Some(BC7)), 5);
    assert_eq!(check(b"image", ".jpeg", sample(&[BC3]).as_ref(), Some(BC3)), 5);
    // Uncompressed
    let dds = from_base64(&case("DS3").bytes);
    let rgba = Dds::from_bytes(&dds).unwrap().dxgi_format();
    assert_eq!(check(&dds, ".dds", sample(&[BC3]).as_ref(), Some(BC3)), 5);
    assert_eq!(check(&texture(BC1).0, ".dds", sample(&[BC7, BC3]).as_ref(), Some(BC7)), 5);
    assert_eq!(check(&dds, ".dds", None, None), 102, "without a sample every format will do");
    // The formats of the game are known, but a console has uncompressed ones in another way
    let mut console = sample(&[BC3]).unwrap();
    console.formats.insert(rgba.0, 9);
    assert_eq!(check(&dds, ".dds", Some(&console), None), 9);
    console.tpf = Some(Tpf::from_bytes(&from_base64(&case("DES").samples[0])).unwrap());
    assert_eq!(check(&dds, ".dds", Some(&console), Some(BC3)), 5);

    console.formats.clear();
    assert_eq!(check(b"image", ".png", Some(&console), Some(BC3)), 5, "consoles have no other");

    let codec = Codec::default();
    let error = build(ResourceKind::Texture, b"x", ".png", None, ProjectType::ER, &codec).unwrap_err();
    assert_eq!(error, ImportError::Other(AppError::unsupported("This isn't an image")));
}

#[test]
fn a_texture_has_the_header_of_the_games() {
    let cases: Vec<ImportCase> = fixture("imports");
    let options = ReadOptions::default();
    for game in ["DES", "BB"] {
        let case = cases.iter().find(|case| case.game == game && case.kind == "texture").unwrap();
        let samples: Vec<_> = case.samples.iter().map(|file| from_base64(file)).collect();
        let mut sample = sample_from(ResourceKind::Texture, &samples, DcxType::None).unwrap();
        let file = from_base64(&case.bytes);
        let mut build = |mipmaps| {
            let like = &mut sample.tpf.as_mut().unwrap().textures[0];
            like.mipmaps = mipmaps;
            let header = like.header.as_mut().unwrap();
            (header.unk1, header.unk2) = (1, 9);
            let codec = Codec::default();
            let tpf = texture_from(&file, ".dds", "s1", Some(&sample), ProjectType::DES, &codec, &options).unwrap();
            Tpf::from_bytes(&tpf).unwrap().textures.remove(0)
        };
        let texture = build(5);
        let header = texture.header.unwrap();
        assert_eq!(texture.mipmaps, 1, "{game}");
        // Each platform stores one of them
        assert_eq!(if game == "DES" { (header.unk1, 9) } else { (1, header.unk2) }, (1, 9), "{game}");
        assert_eq!(build(0).mipmaps, 0, "{game}");
    }
}

#[test]
fn damaged_files_are_refused() {
    let cases: Vec<ImportCase> = fixture("imports");
    let mut random = 3u32;
    let mut next = |limit: usize| {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (random >> 8) as usize % limit
    };
    let codec = Codec { encoded: Some(texture(BC3).0), asked: Mutex::default() };
    let mut count = 0;
    for case in cases.iter().filter(|case| case.result.is_some()) {
        let kind = ResourceKind::from_schema(&case.kind).unwrap();
        let samples: Vec<_> = case.samples.iter().map(|file| from_base64(file)).collect();
        let sample = sample_from(kind, &samples, compression(&case.sample_compression));
        let good = from_base64(&case.bytes);
        for _ in 0..300 {
            let mut file = good.clone();
            for _ in 0..=next(3) {
                file[next(good.len().min(200))] = [0, 1, 0x7F, 0x80, 0xFF, next(256) as u8][next(6)];
            }
            if next(5) == 0 {
                file.truncate(next(good.len()));
            }
            let result = build(kind, &file, &extension(&case.file), sample.as_ref(), ProjectType::ER, &codec);
            count += usize::from(result.is_err());
        }
    }
    assert!(count > 1000, "{count}");
}

#[test]
fn each_reason_has_a_text() {
    let cases: Vec<ImportCase> = fixture("imports");
    let of = |game: &str, kind: &str| cases.iter().find(|case| case.game == game && case.kind == kind).unwrap();
    let model = from_base64(&of("ER", "model").samples[0]);
    let files: [(i32, &str, &[u8]); 2] =
        [(0, "f000000300.fxr", &sample("small_ER.fxr")), (200_000, "s1.flver", &model)];
    let common = "game/sfx/sfxbnd_commoneffects.ffxbnd.dcx".to_owned();
    let world = World::new(ProjectType::ER, &[(common, bnd4(&files))].into());
    let main = world.main(300);
    let import = |kind, bytes: &[u8], id, name: &str| {
        let path = world.folder.join(name);
        fs::write(&path, bytes).unwrap();
        let new = NewImport { doc: main, kind, id, texture_type: None, path };
        import_resource(&world.cx(), &new, &Codec::default()).unwrap_err()
    };
    let empty = cases.iter().find(|case| case.is_wrong && case.file == "a.tpf").unwrap();
    let des = of("DES", "model");
    let error = import(ResourceKind::Texture, &from_base64(&empty.bytes), 5, "a.tpf");
    assert_eq!(error.message, "The TPF has no textures.");
    let error = import(ResourceKind::Model, b"x", 5, "a.flver");
    assert_eq!(error.message, "The file is not a FLVER model.");
    let error = import(ResourceKind::Model, &from_base64(&des.bytes), 5, "a.flver");
    assert_eq!(error.message, "The file is a FLVER0 model, but this game's sfx models are FLVER2.");
    let error = import(ResourceKind::Animation, b"x", 5, "a.anibnd");
    assert!(error.message.starts_with("The file is not an anibnd"), "{error:?}");
    let error = import(ResourceKind::Texture, b"x", 0, "a.png");
    assert_eq!((error.code, error.message.as_str()), (ErrorCode::Invalid, "Enter an ID above 0."));
    let error = import(ResourceKind::Texture, b"x", 5, "a.png");
    assert_eq!(error.code, ErrorCode::Unsupported);
    let path = world.folder.join("not there.tpf");
    let new = NewImport { doc: main, kind: ResourceKind::Texture, id: 5, texture_type: None, path };
    let error = import_resource(&world.cx(), &new, &Codec::default()).unwrap_err();
    assert!(format!("{error:?}").contains("not there.tpf"), "{error:?}");
    assert!(world.unsaved().is_empty());

    for (kind, count, last) in [(ResourceKind::Texture, 11, "dcx"), (ResourceKind::Model, 3, "dcx")] {
        assert_eq!((extensions(kind).len(), extensions(kind).last().copied()), (count, Some(last)));
    }
    assert_eq!(extensions(ResourceKind::Animation), ["anibnd", "dcx"]);
}

#[test]
fn an_import_goes_where_the_effects_resources_are() {
    let world = World::of("des_resources");
    let common = "/sfx/ds_sfxbnd_commonresources.ffxbnd.dcx";
    let main = world.main(65);
    let cases: Vec<ImportCase> = fixture("imports");
    let case = |kind: &str, file: &str| {
        let is_wanted = |case: &&ImportCase| case.game == "DES" && case.kind == kind && case.file == file;
        cases.iter().find(is_wanted).map(|case| from_base64(&case.bytes)).unwrap()
    };
    let import = |kind, bytes: Vec<u8>, id, name: &str| {
        let path = world.folder.join(name);
        fs::write(&path, bytes).unwrap();
        let new = NewImport { doc: main, kind, id, texture_type: Some("n".to_owned()), path };
        import_resource(&world.cx(), &new, &Codec::default()).unwrap()
    };
    let texture = import(ResourceKind::Texture, case("texture", "a.dds"), 77, "a.DDS");
    assert_eq!((texture.file_name.as_str(), texture.id, texture.is_replacing), ("s0077.tpf", Some(77), false));
    assert_eq!(texture.binders().map(|binder| binder.path.to_string()).collect::<Vec<_>>(), [common]);
    // The sample was kept, so the game's binder isn't read again
    fs::write(world.folder.join(format!("game{common}")), b"").unwrap();
    let again = import(ResourceKind::Texture, case("texture", "a.dds"), 77, "a.dds");
    assert_eq!(again.bytes, texture.bytes);
    assert_eq!(world.read(|bank| bank.pending_resources().len()), 1);
    // That of the models can't be read any more. The file is then taken as it is
    let model = import(ResourceKind::Model, case("model", "a.flver"), 78, "a.flver");
    assert_eq!(*model.bytes, *case("model", "a.flver"));
    assert_eq!(world.unsaved(), [format!("{common} (s0077.tpf)"), format!("{common} (s0078.flver)")]);
}

#[test]
fn a_damaged_file_of_the_game_is_no_sample() {
    let good = texture(BC3).1;
    let effect = sample("small_ER.fxr");
    let files: [(i32, &str, &[u8]); 4] = [
        (0, "sfx\\effect\\f000000300.fxr", &effect),
        (100_000, "sfx\\tex\\s00001_a.tpf", b"TPF\0 and nothing more"),
        (100_001, "sfx\\tex\\s00002_a.tpf", &good),
        (200_000, "sfx\\model\\s00001.flver", b"FLVER"),
    ];
    let common = "/sfx/sfxbnd_commoneffects.ffxbnd.dcx";
    let world = World::new(ProjectType::ER, &[(format!("game{common}"), bnd4(&files))].into());
    let sample = world.sample_of(ResourceKind::Texture, &world.binder(common)).unwrap();
    assert_eq!(sample.formats.keys().copied().collect::<Vec<_>>(), [BC3.0]);
    assert!(sample.tpf.is_some() && sample.is_banded());
    assert_eq!(sample.bytes, b"TPF\0 and nothing more");
    let model = world.sample_of(ResourceKind::Model, &world.binder(common)).unwrap();
    assert_eq!((model.bytes.as_slice(), model.file_id), (&b"FLVER"[..], 200_000));
    assert!(world.sample_of(ResourceKind::Animation, &world.binder(common)).is_none(), "the game has none");

    let main = world.main(300);
    let new = |doc| NewImport {
        doc,
        kind: ResourceKind::Texture,
        id: 3,
        texture_type: Some("n".to_owned()),
        path: world.folder.join("a.tpf"),
    };
    fs::write(world.folder.join("a.tpf"), &good).unwrap();
    let import: Arc<PendingResource> = import_resource(&world.cx(), &new(main), &Codec::default()).unwrap();
    assert_eq!(import.file_name, "s00003_n.tpf");
    world.save_all();
    assert!(world.names_in(&format!("project{common}")).contains(&"s00003_n.tpf".to_owned()));
    world.presence(&[main], false);
    let error = import_resource(&world.cx(), &new(main), &Codec::default()).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(world.edit(|project| Ok(project.parts.get_mut::<FxBank>()?.pending_resources().len())) == 0);
}
