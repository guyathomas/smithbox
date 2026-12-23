mod common;

use common::*;
use sb_containers::{
    binder::{binder_timestamp, FileFlags, Format},
    compress, is_file, read_file, read_file_with, write_file, Binder, BinderFile, BinderFileHeader, Bnd3, Bnd3Reader,
    Bnd4, Bnd4Reader, Bxf3, Bxf3Reader, Bxf4, Bxf4Reader, DcxType, Game, ReadOptions,
};
use sb_io::{Reader, Result, SoulsFile};
use serde_json::Value;

/// Lets the four kinds go through the same tests.
trait Kind: Binder + Sized + PartialEq + std::fmt::Debug {
    const NAME: &'static str;
    fn from_json(value: &Value) -> Self;
    /// The second part is empty for the kinds without it.
    fn write_parts(&self) -> Result<(Vec<u8>, Vec<u8>)>;
    fn read_parts(bhd: &[u8], bdt: &[u8], options: &ReadOptions) -> Result<Self>;
    /// The headers and contents that the reader for one file at a time gives.
    fn read_lazily(bhd: &[u8], bdt: &[u8]) -> Result<Vec<(BinderFileHeader, Vec<u8>)>>;
}

fn format(value: &Value) -> Format {
    Format::from_bits_retain(get(&value["Format"]))
}

fn files(value: &Value) -> Vec<BinderFile> {
    let file = |f: &Value| BinderFile {
        flags: FileFlags::from_bits_retain(get(&f["Flags"])),
        id: get(&f["ID"]),
        name: get(&f["Name"]),
        bytes: hex(&f["Bytes"]),
        compression_type: get(&f["Compression"]),
    };
    value["Files"].as_array().unwrap().iter().map(file).collect()
}

macro_rules! read_all {
    ($reader:expr) => {{
        let reader = $reader;
        reader.files.iter().map(|f| Ok((f.clone(), reader.read_file(f)?.into_owned()))).collect()
    }};
}

impl Kind for Bnd3 {
    const NAME: &'static str = "BND3";

    fn from_json(value: &Value) -> Self {
        Self {
            files: files(value),
            version: get(&value["Version"]),
            format: format(value),
            big_endian: get(&value["BigEndian"]),
            bit_big_endian: get(&value["BitBigEndian"]),
            unk18: get(&value["Unk18"]),
        }
    }

    fn write_parts(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        Ok((self.to_bytes()?, Vec::new()))
    }

    fn read_parts(bhd: &[u8], _: &[u8], options: &ReadOptions) -> Result<Self> {
        Ok(read_file_with(bhd, options)?.0)
    }

    fn read_lazily(bhd: &[u8], _: &[u8]) -> Result<Vec<(BinderFileHeader, Vec<u8>)>> {
        read_all!(Bnd3Reader::new(bhd.to_vec(), &ReadOptions::default())?)
    }
}

impl Kind for Bnd4 {
    const NAME: &'static str = "BND4";

    fn from_json(value: &Value) -> Self {
        Self {
            files: files(value),
            version: get(&value["Version"]),
            format: format(value),
            unk04: get(&value["Unk04"]),
            unk05: get(&value["Unk05"]),
            big_endian: get(&value["BigEndian"]),
            bit_big_endian: get(&value["BitBigEndian"]),
            unicode: get(&value["Unicode"]),
            extended: get(&value["Extended"]),
        }
    }

    fn write_parts(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        Ok((self.to_bytes()?, Vec::new()))
    }

    fn read_parts(bhd: &[u8], _: &[u8], options: &ReadOptions) -> Result<Self> {
        Ok(read_file_with(bhd, options)?.0)
    }

    fn read_lazily(bhd: &[u8], _: &[u8]) -> Result<Vec<(BinderFileHeader, Vec<u8>)>> {
        read_all!(Bnd4Reader::new(bhd.to_vec(), &ReadOptions::default())?)
    }
}

impl Kind for Bxf3 {
    const NAME: &'static str = "BXF3";

    fn from_json(value: &Value) -> Self {
        Self {
            files: files(value),
            version: get(&value["Version"]),
            format: format(value),
            big_endian: get(&value["BigEndian"]),
            bit_big_endian: get(&value["BitBigEndian"]),
        }
    }

    fn write_parts(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        self.write()
    }

    fn read_parts(bhd: &[u8], bdt: &[u8], options: &ReadOptions) -> Result<Self> {
        Self::read_with(bhd, bdt, options)
    }

    fn read_lazily(bhd: &[u8], bdt: &[u8]) -> Result<Vec<(BinderFileHeader, Vec<u8>)>> {
        read_all!(Bxf3Reader::new(bhd, bdt.to_vec(), &ReadOptions::default())?)
    }
}

impl Kind for Bxf4 {
    const NAME: &'static str = "BXF4";

    fn from_json(value: &Value) -> Self {
        Self {
            files: files(value),
            version: get(&value["Version"]),
            format: format(value),
            unk04: get(&value["Unk04"]),
            unk05: get(&value["Unk05"]),
            big_endian: get(&value["BigEndian"]),
            bit_big_endian: get(&value["BitBigEndian"]),
            unicode: get(&value["Unicode"]),
            extended: get(&value["Extended"]),
            pad_header_end: get(&value["PadHeaderEnd"]),
        }
    }

    fn write_parts(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        self.write()
    }

    fn read_parts(bhd: &[u8], bdt: &[u8], options: &ReadOptions) -> Result<Self> {
        Self::read_with(bhd, bdt, options)
    }

    fn read_lazily(bhd: &[u8], bdt: &[u8]) -> Result<Vec<(BinderFileHeader, Vec<u8>)>> {
        read_all!(Bxf4Reader::new(bhd, bdt.to_vec(), &ReadOptions::default())?)
    }
}

fn check_cases<K: Kind>() {
    let blob = bytes(&format!("binder/{}.bin", K::NAME));
    let parts = |value: &Value| {
        let [offset, bhd, bdt]: [usize; 3] = [get(&value["Offset"]), get(&value["Bhd"]), get(&value["Bdt"])];
        (blob[offset..offset + bhd].to_vec(), blob[offset + bhd..offset + bhd + bdt].to_vec())
    };

    let json = json(&format!("binder/{}.json", K::NAME));
    let mut read_back = 0;
    for (i, case) in cases(&json).iter().enumerate() {
        let name = format!("{} case {i}", K::NAME);
        let written = K::from_json(&case["Source"]).write_parts();
        if case["Written"].is_null() {
            assert!(case["WriteError"].is_string());
            assert!(written.is_err(), "{name}");
            continue;
        }
        let (bhd, bdt) = parts(&case["Written"]);
        assert!(written.unwrap() == (bhd.clone(), bdt.clone()), "{name}: written");

        let read = K::read_parts(&bhd, &bdt, &ReadOptions::default());
        if case["Read"].is_null() {
            assert!(read.is_err(), "{name}");
            assert!(K::read_lazily(&bhd, &bdt).is_err(), "{name}");
            continue;
        }
        if read.as_ref().is_err_and(is_refused_on_purpose) {
            // Written so that the format is read back as another one, and the offsets from the wrong place
            let (big_endian, bit_big_endian) = (&case["Source"]["BigEndian"], &case["Source"]["BitBigEndian"]);
            assert!(big_endian != bit_big_endian || format(&case["Source"]).contains(Format::FLAG7), "{name}");
            continue;
        }
        read_back += 1;
        let read = read.unwrap();
        assert_eq!(read, K::from_json(&case["Read"]), "{name}");

        let headers = K::read_lazily(&bhd, &bdt).unwrap();
        assert_eq!(positions(&headers), get::<Vec<[i64; 3]>>(&case["Headers"]), "{name}");
        assert_eq!(headers.len(), read.files().len());
        for ((header, contents), file) in headers.iter().zip(read.files()) {
            assert_eq!((header.flags, header.id, &header.name), (file.flags, file.id, &file.name), "{name}");
            assert_eq!(*contents, file.bytes, "{name}");
        }

        let expected = if case["RewrittenSame"] == true { (bhd, bdt) } else { parts(&case["Rewritten"]) };
        assert!(read.write_parts().unwrap() == expected, "{name}: rewritten");
    }
    assert!(read_back >= 20);
}

fn check_compressed<K: Kind>() {
    let bhd = bytes(&format!("binder/{}_compressed.bhd", K::NAME));
    let bdt = if K::NAME.starts_with("BXF") { bytes(&format!("binder/{}_compressed.bdt", K::NAME)) } else { vec![] };
    let json = json(&format!("binder/{}_compressed.json", K::NAME));
    let expected = K::from_json(&json["Read"]);
    let read = K::read_parts(&bhd, &bdt, &ReadOptions::default()).unwrap();
    assert_eq!(read, expected);
    let files = K::read_lazily(&bhd, &bdt).unwrap();
    assert_eq!(positions(&files), get::<Vec<[i64; 3]>>(&json["Headers"]));
    let contents: Vec<_> = files.into_iter().map(|(_, contents)| contents).collect();
    assert_eq!(contents, expected.files().iter().map(|f| f.bytes.clone()).collect::<Vec<_>>());

    let (bhd, bdt) = read.write_parts().unwrap();
    assert_eq!(K::read_parts(&bhd, &bdt, &ReadOptions::default()).unwrap(), expected);
    let data = if bdt.is_empty() { &bhd } else { &bdt };
    for (header, contents) in K::read_lazily(&bhd, &bdt).unwrap() {
        assert_eq!(header.uncompressed_size, contents.len() as i64);
        // Exactly the compressed data: a zlib stream ends with the checksum of its contents
        let stored = header.stored_bytes(data).unwrap();
        if header.flags.is_compressed() {
            assert!(stored.ends_with(&compress(&contents, DcxType::Zlib).unwrap()[..].last_chunk::<4>().unwrap()[..]));
            assert!(stored.len() < contents.len() || contents.is_empty());
        } else {
            assert_eq!(stored, contents);
        }
    }
}

/// Compressed and uncompressed size and offset of each file.
fn positions(files: &[(BinderFileHeader, Vec<u8>)]) -> Vec<[i64; 3]> {
    files.iter().map(|(h, _)| [h.compressed_size, h.uncompressed_size, h.data_offset]).collect()
}

/// The setting for a DCX with an unknown header, for one inside a binder.
fn check_odd_dcx<K: Kind>() {
    let json = json(&format!("binder/{}_odd_dcx.json", K::NAME));
    let (bhd, bdt) = (hex(&json["Bhd"]), if json["Bdt"].is_null() { vec![] } else { hex(&json["Bdt"]) });
    for case in cases(&json["Results"]) {
        let game: Option<Game> = get(&case["Project"]);
        let options = ReadOptions { ignore_asserts: true, dcx_fallback: game.and_then(DcxType::fallback_for) };
        let read = K::read_parts(&bhd, &bdt, &options);
        if case["Read"].is_null() {
            assert!(read.is_err(), "{} {game:?}", K::NAME);
        } else {
            assert_eq!(read.unwrap(), K::from_json(&case["Read"]), "{} {game:?}", K::NAME);
        }
    }
}

fn check_all_damaged<K: Kind>() {
    for case in cases(&json(&format!("binder/{}_damaged.json", K::NAME))) {
        let options = ReadOptions { ignore_asserts: get(&case["IgnoreAsserts"]), dcx_fallback: None };
        let name = format!("{} (big-endian: {}) {options:?}", K::NAME, case["BigEndian"]);
        let bhd = hex(&case["Bhd"]);
        let bdt = if case["Bdt"].is_null() { vec![] } else { hex(&case["Bdt"]) };
        let rewrite = |bhd: &[u8], bdt: &[u8]| {
            let (bhd, bdt) = K::read_parts(bhd, bdt, &options)?.write_parts()?;
            Ok([bhd, bdt].concat())
        };
        check_damaged(&name, &bhd, &case["BhdResults"], |bhd| rewrite(bhd, &bdt));
        if !bdt.is_empty() {
            check_damaged(&format!("{name} BDT"), &bdt, &case["BdtResults"], |bdt| rewrite(&bhd, bdt));
        }
    }
}

#[test]
fn bnd3_matches_dotnet() {
    check_cases::<Bnd3>();
    check_compressed::<Bnd3>();
}

#[test]
fn bnd4_matches_dotnet() {
    check_cases::<Bnd4>();
    check_compressed::<Bnd4>();
}

#[test]
fn bxf3_matches_dotnet() {
    check_cases::<Bxf3>();
    check_compressed::<Bxf3>();
}

#[test]
fn bxf4_matches_dotnet() {
    check_cases::<Bxf4>();
    check_compressed::<Bxf4>();
}

#[test]
fn the_dcx_fallback_is_for_files_in_binders_too() {
    check_odd_dcx::<Bnd3>();
    check_odd_dcx::<Bnd4>();
    check_odd_dcx::<Bxf3>();
    check_odd_dcx::<Bxf4>();

    // Only during the read it was given for
    let file = hex(&json("binder/BND4_odd_dcx.json")["Bhd"]);
    let options = ReadOptions { ignore_asserts: true, dcx_fallback: DcxType::fallback_for(Game::Sdt) };
    assert!(read_file_with::<Bnd4>(&file, &options).is_ok());
    let mut br = Reader::new(false, &file);
    br.ignore_asserts = true;
    assert!(Bnd4::read_from(&mut br).is_err());
}

#[test]
fn damaged_binders_are_read_as_dotnet_does() {
    check_all_damaged::<Bnd3>();
    check_all_damaged::<Bnd4>();
    check_all_damaged::<Bxf3>();
    check_all_damaged::<Bxf4>();
}

#[test]
fn hash_tables_match_dotnet() {
    for name in ["6_6", "13_13", "14_1", "40_1", "400_5", "700_700", "1000_90"] {
        let file = bytes(&format!("binder/hash_table_{name}.bnd"));
        assert!(Bnd4::from_bytes(&file).unwrap().to_bytes().unwrap() == file, "{name}");
    }
}

#[test]
fn compression_around_a_binder_is_kept() {
    let options = ReadOptions::default();
    let (plain, compressed) = (bytes("binder/BND4.bnd"), bytes("binder/BND4.bnd.dcx"));
    assert!(
        is_file::<Bnd4>(&plain, &options)
            && is_file::<Bnd4>(&compressed, &options)
            && !is_file::<Bnd3>(&compressed, &options)
    );

    let (binder, compression) = read_file::<Bnd4>(&compressed).unwrap();
    assert_eq!(compression, DcxType::DcxDflt10000_44_9);
    assert_eq!(read_file::<Bnd4>(&plain).unwrap(), (binder.clone(), DcxType::None));
    assert_eq!(write_file(&binder, DcxType::None).unwrap(), plain);
    assert_eq!(read_file(&write_file(&binder, compression).unwrap()).unwrap(), (binder, compression));

    // A reader gives the same, and its file can be saved over while it is open
    let copy = std::env::temp_dir().join(format!("smithbox-reader-{}.bnd", std::process::id()));
    std::fs::write(&copy, &plain).unwrap();
    let from_disk = Bnd4Reader::open(&copy, &options).unwrap();
    std::fs::write(&copy, []).unwrap();
    std::fs::remove_file(&copy).unwrap();
    let from_dcx = Bnd4Reader::open(&path("binder/BND4.bnd.dcx"), &options).unwrap();
    assert_eq!((from_disk.compression(), from_dcx.compression()), (DcxType::None, compression));
    assert_eq!(from_disk.files, from_dcx.files);
    for file in &from_disk.files {
        assert_eq!(from_disk.read_file(file).unwrap(), from_dcx.read_file(file).unwrap());
        assert_eq!(from_disk.stored_bytes(file).unwrap().len() as i64, file.compressed_size);
    }
}

#[test]
fn settings_reach_files_that_are_only_recognized() {
    // An unknown version in the header, which "Ignore asserts" accepts
    let mut compressed = bytes("binder/BND4.bnd.dcx");
    compressed[4..8].copy_from_slice(&0x12000u32.to_be_bytes());
    let options = ReadOptions { ignore_asserts: true, ..Default::default() };
    assert!(!is_file::<Bnd4>(&compressed, &ReadOptions::default()) && is_file::<Bnd4>(&compressed, &options));
    assert!(Bnd4Reader::new(compressed, &options).is_ok());
}

#[test]
fn split_binders_are_read_from_disk() {
    let options = ReadOptions::default();
    let paths = ["bhd", "bdt"].map(|extension| path(&format!("binder/BXF4_compressed.{extension}")));
    let reader = Bxf4Reader::open(&paths[0], &paths[1], &options).unwrap();
    assert_eq!(reader.read_file(&reader.files[0]).unwrap(), payload("text", 1000));
    assert!(
        Bxf4::is_bhd(&bytes("binder/BXF4_compressed.bhd"), &options)
            && Bxf4::is_bdt(&bytes("binder/BXF4_compressed.bdt"), &options)
    );
    assert!(
        Bxf3::is_bhd(&bytes("binder/BXF3_compressed.bhd"), &options)
            && Bxf3::is_bdt(&bytes("binder/BXF3_compressed.bdt"), &options)
    );
    assert!(!Bxf4::is_bhd(&bytes("binder/BXF3_compressed.bhd"), &options) && !Bxf3::is_bdt(b"BD", &options));
    let paths = ["bhd", "bdt"].map(|extension| path(&format!("binder/BXF3_compressed.{extension}")));
    let reader = Bxf3Reader::open(&paths[0], &paths[1], &options).unwrap();
    assert_eq!(reader.read_file(&reader.files[1]).unwrap(), payload("text", 2000));
}

#[test]
fn split_binder_header_sizes_match_dotnet() {
    for case in cases(&json("binder/BXF4_header_sizes.json")) {
        let bdt = hex(&case["Bdt"]);
        assert_eq!(Bxf4::read(&hex(&case["Bhd"]), &bdt).is_ok(), case["IsRead"], "0x{:X}", bdt[0x10]);
    }
}

#[test]
fn versions_match_dotnet() {
    for case in cases(&json("binder/timestamps.json")) {
        let date = chrono::NaiveDate::from_ymd_opt(get(&case["Year"]), get(&case["Month"]), get(&case["Day"])).unwrap();
        let time = date.and_hms_opt(get(&case["Hour"]), get(&case["Minute"]), 0).unwrap();
        assert_eq!(binder_timestamp(time).unwrap(), case["Version"]);
    }
    let new = Bnd4::default();
    assert!((6..=8).contains(&new.version.len()));
    assert_eq!(Bnd4::from_bytes(&new.to_bytes().unwrap()).unwrap(), new);
}
