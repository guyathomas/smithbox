//! Oodle can't be distributed, so a library with the same functions stands in for it, here and in the C# generator.
//! A single test, because the folder is a setting of the whole process.

mod common;

use common::*;
use sb_containers::{compress, decompress, oodle, DcxType};
use sb_io::Error;
use std::{path::Path, process::Command};

fn compile_stand_in(folder: &Path, version: u32) {
    let mut rustc = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    rustc.args(["--edition=2021", "--crate-type=cdylib", "--crate-name=fake_oodle", "-Adead_code"]);
    if version == 6 {
        rustc.arg("--cfg=oodle6");
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_oodle/lib.rs");
    let status = rustc.arg("-o").arg(folder.join(oodle::library_file_name(version))).arg(source).status();
    assert!(status.unwrap().success());
}

#[test]
fn oodle_is_loaded_at_run_time_and_matches_dotnet() {
    std::env::set_var("FAKE_OODLE_CHECKS_OPTIONS", "1");
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let data = payload("text", 1001);
    let files = [DcxType::DcxKrak, DcxType::DcxKrakMax]
        .map(|dcx_type| (dcx_type, bytes(&format!("dcx/{}_text_1001.dcx", get_name(dcx_type)))));

    // Without the library
    let empty = folder.join("no_oodle");
    std::fs::create_dir_all(&empty).unwrap();
    oodle::set_folder(Some(empty));
    assert!(!oodle::is_available());
    for (dcx_type, file) in &files {
        for result in [decompress(file).map(drop), compress(&data, *dcx_type).map(drop)] {
            match result {
                Err(Error::Unsupported(message)) => {
                    assert!(message.contains(&oodle::library_file_name(6)), "{message}")
                }
                other => panic!("{other:?}"),
            }
        }
    }

    // With a file that isn't a library
    let broken = folder.join("broken_oodle");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join(oodle::library_file_name(8)), b"not a library").unwrap();
    oodle::set_folder(Some(broken));
    assert!(matches!(oodle::compress(&data), Err(Error::Unsupported(m)) if m.contains("could not be loaded")));

    for version in [6, 8, 9] {
        let folder = folder.join(format!("oodle{version}"));
        std::fs::create_dir_all(&folder).unwrap();
        compile_stand_in(&folder, version);
        oodle::set_folder(Some(folder));
        assert!(oodle::is_available());

        for (dcx_type, file) in &files {
            assert!(decompress(file).unwrap() == (data.clone(), *dcx_type), "{dcx_type:?} with {version}");
            assert!(compress(&data, *dcx_type).unwrap() == *file, "{dcx_type:?} with {version}");
        }
        if version != 6 {
            assert_eq!(oodle::compress(&data).unwrap(), bytes(&format!("dcx/oodle{version}.bin")));
        }

        // Nothing to compress, and data the library refuses
        let empty = compress(&[], DcxType::DcxKrak).unwrap();
        assert_eq!(decompress(&empty).unwrap(), (vec![], DcxType::DcxKrak));
        assert!(matches!(oodle::decompress(&[1; 20], 100), Err(Error::InvalidData(_))));
        assert!(matches!(oodle::decompress(&[1; 20], usize::MAX), Err(Error::InvalidData(_))));
    }
}

fn get_name(dcx_type: DcxType) -> String {
    serde_json::to_value(dcx_type).unwrap().as_str().unwrap().to_owned()
}
