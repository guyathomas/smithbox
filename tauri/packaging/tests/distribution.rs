//! Exercise the same download, checks and extraction used by the desktop
//! application. The test source serves ZIPs in memory, without a network.
use sb_contract::{AppError, Result};
use sb_release::{
    catalog::{archive_name, platform, Release},
    download::Source,
    install::install,
    layout::{Layout, Manifest, MANIFEST},
    PRODUCT,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, ZipWriter};

#[path = "fixtures/native.rs"]
mod native;

const FUTURE: &str = "9001.2.3";

fn staging(parent: &Path) -> Option<PathBuf> {
    fs::read_dir(parent)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with(".smithbox-install-"))
}

#[cfg(unix)]
#[test]
fn moving_and_recreating_the_chosen_folder_during_download_aborts_the_install() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("selected");
    let moved = temp.path().join("moved");
    fs::create_dir(&folder).unwrap();
    let source = archive("", &platform(), "");
    let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
    let result = install(&source, &offer, &folder, |progress| {
        if progress == 0.0 {
            fs::rename(&folder, &moved)?;
            fs::create_dir(&folder)?;
        }
        Ok(())
    });
    assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Conflict);
    for path in [folder, moved] {
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    }
}

#[test]
fn a_replaced_staging_folder_is_neither_published_nor_deleted() {
    let source = archive("", &platform(), "");
    let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
    for cancel in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let result = install(&source, &offer, temp.path(), |progress| {
            if progress == 1.0 {
                let folder = staging(temp.path()).unwrap();
                fs::rename(&folder, temp.path().join("moved"))?;
                fs::create_dir(&folder)?;
                fs::write(folder.join("mine"), "unrelated")?;
                if cancel {
                    return Err(AppError::cancelled());
                }
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(staging(temp.path()).unwrap().join("mine")).unwrap(), b"unrelated");
        assert!(!temp.path().join(format!("{PRODUCT}-{FUTURE}")).exists());
    }
}

#[test]
fn changed_members_are_neither_installed_nor_removed_on_cancellation() {
    let source = archive("", &platform(), "");
    let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
    for cancel in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let result = install(&source, &offer, temp.path(), |progress| {
            if progress == 1.0 {
                let file = staging(temp.path()).unwrap().join("LICENSE");
                fs::write(file, "new contents")?;
                if cancel {
                    return Err(AppError::cancelled());
                }
            }
            Ok(())
        });
        assert!(result.is_err());
        let folder = staging(temp.path()).unwrap();
        assert_eq!(fs::read(folder.join("LICENSE")).unwrap(), b"new contents");
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
    }
}

#[cfg(unix)]
#[test]
fn replacing_a_child_folder_by_a_link_cannot_redirect_later_writes_or_cleanup() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let other = temp.path().join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("THIRD-PARTY-NOTICES.txt"), "unrelated").unwrap();
    let source = archive("", &platform(), "");
    let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
    let moved = temp.path().join("moved");
    let result = install(&source, &offer, temp.path(), |_| {
        if let Some(stage) = staging(temp.path()) {
            let licenses = stage.join("Licenses");
            if licenses.exists() && !moved.exists() {
                fs::rename(&licenses, &moved)?;
                symlink(&other, &licenses)?;
            }
        }
        Ok(())
    });
    assert!(moved.is_dir());
    assert!(result.is_err());
    assert_eq!(fs::read(other.join("THIRD-PARTY-NOTICES.txt")).unwrap(), b"unrelated");
    assert_eq!(fs::read_dir(other).unwrap().count(), 1);
}

#[test]
fn a_racing_empty_destination_survives_publication() {
    let temp = tempfile::tempdir().unwrap();
    let destination = temp.path().join(format!("{PRODUCT}-{FUTURE}"));
    let source = archive("", &platform(), "");
    let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
    let result = install(&source, &offer, temp.path(), |progress| {
        if progress == 1.0 {
            fs::create_dir(&destination)?;
        }
        Ok(())
    });
    assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Conflict);
    assert_eq!(fs::read_dir(destination).unwrap().count(), 0);
    assert!(staging(temp.path()).is_none());
}

#[test]
fn failed_extraction_and_final_validation_keep_unrelated_contents() {
    for extra in ["Assets/../bad", ""] {
        let temp = tempfile::tempdir().unwrap();
        let source = archive(extra, &platform(), "");
        let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
        let result = install(&source, &offer, temp.path(), |_| {
            if let Some(folder) = staging(temp.path()) {
                let data = folder.join("Assets");
                if data.is_dir() && !data.join("mine").exists() {
                    fs::write(data.join("mine"), "unrelated")?;
                }
            }
            Ok(())
        });
        assert!(result.is_err());
        let folder = staging(temp.path()).unwrap();
        assert_eq!(fs::read(folder.join("Assets/mine")).unwrap(), b"unrelated");
        assert!(!folder.join("LICENSE").exists());
        assert!(!temp.path().join(format!("{PRODUCT}-{FUTURE}")).exists());
    }
}

#[cfg(unix)]
#[test]
fn replacing_a_chosen_symlink_aborts_the_install() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("selected");
    let other = temp.path().join("another");
    let first = temp.path().join("original");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&other).unwrap();
    symlink(&first, &folder).unwrap();
    let source = archive("", &platform(), "");
    let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
    let result = install(&source, &offer, &folder, |progress| {
        if progress == 1.0 {
            fs::rename(&folder, temp.path().join("old-link"))?;
            symlink(&other, &folder)?;
        }
        Ok(())
    });
    assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Conflict);
    for path in [first, other] {
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    }
}
struct Memory {
    data: Vec<u8>,
    published: Vec<u8>,
}

impl Source for Memory {
    fn latest(&self) -> Result<Release> {
        use std::fmt::Write;
        let mut hash = String::new();
        for b in Sha256::digest(&self.published) {
            write!(&mut hash, "{b:02x}").unwrap()
        }
        Ok(serde_json::from_value(serde_json::json!({
            "tag_name":format!("v{FUTURE}"),
            "assets":[{"name":archive_name(&platform()),"id":5,"size":self.published.len(),"digest":format!("sha256:{hash}")}]
        })).unwrap())
    }

    fn asset(&self, id: u64) -> Result<Box<dyn Read>> {
        assert_eq!(id, 5);
        Ok(Box::new(Cursor::new(self.data.clone())))
    }
}

fn archive(extra: &str, manifest_target: &str, missing: &str) -> Memory {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default();
    let layout = Layout::for_platform(&platform()).unwrap();
    for file in [
        layout.program,
        layout.bridge,
        layout.decoder,
        "LICENSE",
        "Licenses/THIRD-PARTY-NOTICES.txt",
        "Licenses/vgmstream/COPYING.txt",
        "Assets/Localization/English/strings.json",
        "Assets/PARAM/row",
        "Assets/TAE/def",
        "Assets/SOUND/bank",
        "Assets/Tauri/theme",
    ]
    .into_iter()
    .chain(layout.decoder_libraries().iter().chain(sb_release::layout::DECODER_NOTICES).copied())
    {
        if file != missing {
            zip.start_file(format!("{PRODUCT}/{file}"), opt).unwrap();
            if layout.executable(file) || file.ends_with(".dll") {
                zip.write_all(&native::image(&platform(), file.ends_with(".dll"))).unwrap();
            } else {
                zip.write_all(b"payload").unwrap();
            }
        }
    }
    if !extra.is_empty() {
        if extra == "link" {
            zip.add_symlink(format!("{PRODUCT}/Assets/link"), "../outside", opt).unwrap()
        } else {
            zip.start_file(format!("{PRODUCT}/{extra}"), opt).unwrap();
            zip.write_all(b"bad").unwrap();
        }
    }
    zip.start_file(format!("{PRODUCT}/{MANIFEST}"), opt).unwrap();
    let mut manifest = Manifest::new(manifest_target);
    manifest.version = FUTURE.to_owned();
    serde_json::to_writer(&mut zip, &manifest).unwrap();
    let data = zip.finish().unwrap().into_inner();
    Memory { published: data.clone(), data }
}

fn apply(source: &Memory, parent: &Path) -> Result<std::path::PathBuf> {
    let offer = source.latest()?.check()?.offer.unwrap();
    let mut last = 0.0;
    let installed = install(source, &offer, parent, |at| {
        assert!(at >= last);
        last = at;
        Ok(())
    })?;
    assert_eq!(last, 1.0);
    Ok(installed)
}

#[test]
fn new_folder_keeps_the_old_program_and_will_not_clobber_an_existing_release() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("Smithbox.exe");
    fs::write(&old, b"an existing installation").unwrap();
    let source = archive("", &platform(), "");
    let path = apply(&source, tmp.path()).unwrap();
    assert_eq!(path, tmp.path().join(format!("{PRODUCT}-{FUTURE}")));
    let layout = Layout::for_platform(&platform()).unwrap();
    for name in [layout.program, layout.bridge, layout.decoder] {
        let file = path.join(name);
        assert_eq!(fs::read(&file).unwrap(), native::image(&platform(), false));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o755)
        }
    }
    for name in layout.decoder_libraries() {
        assert_eq!(fs::read(path.join(name)).unwrap(), native::image(&platform(), true));
    }
    fs::write(path.join("settings"), b"my own").unwrap();
    assert!(apply(&source, tmp.path()).is_err());
    assert_eq!(fs::read(path.join("settings")).unwrap(), b"my own");
    assert_eq!(fs::read(old).unwrap(), b"an existing installation");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
}

#[test]
fn refuses_ambiguous_names_traversal_symlinks_mixed_editions_and_missing_data() {
    let tmp = tempfile::tempdir().unwrap();
    let parent = tmp.path().join("selected");
    fs::create_dir(&parent).unwrap();
    for bad in [
        "Assets/../../outside",
        "Assets/sub/../outside",
        "Assets/..\\outside",
        "Assets/D:/bad",
        "Assets/a:b",
        "Assets/nul.txt",
        "Assets/COM1.json",
        "Assets/foo. ",
        "Assets/TAE/DEF",
        "link",
        "Smithbox.dll",
    ] {
        let result = apply(&archive(bad, &platform(), ""), &parent);
        assert!(result.is_err(), "{bad}: {result:?}");
    }
    assert!(apply(&archive("", "wrong-platform", ""), &parent).is_err());
    assert!(apply(&archive("", &platform(), "Assets/TAE/def"), &parent).is_err());
    for notice in sb_release::layout::DECODER_NOTICES {
        assert!(apply(&archive("", &platform(), notice), &parent).is_err(), "{notice}");
    }
    assert!(!tmp.path().join("outside").exists());
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
}

#[test]
fn rejects_damaged_native_files_and_incomplete_decoder_installations() {
    let tmp = tempfile::tempdir().unwrap();
    let target = platform();
    let layout = Layout::for_platform(&target).unwrap();
    for name in
        [layout.program, layout.bridge, layout.decoder].into_iter().chain(layout.decoder_libraries().iter().copied())
    {
        // Replace the valid image with a nonempty payload, recomputing the download digest.
        assert!(apply(&archive(name, &target, name), tmp.path()).is_err(), "{name}");
        assert!(apply(&archive("", &target, name), tmp.path()).is_err(), "{name}");
    }
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn damage_size_changes_and_cancellation_do_not_publish_files() {
    let tmp = tempfile::tempdir().unwrap();
    let mut source = archive("", &platform(), "");
    let offer = source.latest().unwrap().check().unwrap().offer.unwrap();
    for limit in [0.0, 0.5, 0.85, 1.0] {
        let result =
            install(&source, &offer, tmp.path(), |at| if at >= limit { Err(AppError::cancelled()) } else { Ok(()) });
        assert_eq!(result.unwrap_err().code, sb_contract::ErrorCode::Cancelled)
    }
    source.data[5] ^= 1;
    assert!(apply(&source, tmp.path()).is_err());
    source.data.push(0);
    assert!(apply(&source, tmp.path()).is_err());
    source.data.truncate(18);
    assert!(apply(&source, tmp.path()).is_err());
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}
