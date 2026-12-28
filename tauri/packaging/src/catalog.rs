//! GitHub's release index contains both the original program and the port.
use super::{PRODUCT, VERSION};
use sb_contract::{AppError, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const MAX_DOWNLOAD: u64 = 2 * 1024 * 1024 * 1024;

pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

// ProgramUpdater.cs in existing C# installations picks the first .zip, regardless
// of platform or product. Reserve that extension for its single legacy asset.
pub const PACKAGE_SUFFIX: &str = ".sbpackage";

pub fn archive_name(platform: &str) -> String {
    format!("{PRODUCT}-{platform}{PACKAGE_SUFFIX}")
}

// ProgramUpdater.TryParseVersion accepts a single number and two to four
// nonnegative 32-bit components. System.Version uses -1 for missing fields.
pub(crate) fn version(tag: &str) -> Option<[i32; 4]> {
    let mut result = [0, 0, -1, -1];
    for (i, number) in tag.trim().trim_start_matches(['v', 'V']).split('.').enumerate() {
        *result.get_mut(i)? = number.trim().parse::<i32>().ok().filter(|n| *n >= 0)?;
    }
    Some(result)
}

#[derive(Deserialize)]
pub struct Release {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
pub(crate) struct Asset {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub digest: Option<String>,
}

impl Asset {
    pub(crate) fn sha256(&self) -> Option<String> {
        let digest = self.digest.as_ref()?.to_ascii_lowercase();
        let hex = digest.strip_prefix("sha256:")?;
        (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.into())
    }
}

#[derive(Serialize, TS, Debug, PartialEq)]
pub enum Status {
    Current,
    Unavailable,
    NoChecksum,
    Available,
}

#[derive(Deserialize, Serialize, TS, Debug, PartialEq)]
pub struct Offer {
    pub tag: String,
    pub asset: String,
    pub checksum: String,
}

#[derive(Serialize, TS, Debug)]
pub struct Check {
    pub current: String,
    pub latest: String,
    pub file: String,
    pub status: Status,
    pub bytes: u32,
    pub offer: Option<Offer>,
}

impl Release {
    pub fn check(&self) -> Result<Check> {
        self.compare(VERSION, &platform())
    }

    fn compare(&self, current: &str, target: &str) -> Result<Check> {
        if self.draft || self.prerelease {
            return Err(AppError::invalid("The latest release is not a stable release."));
        }
        let parse =
            |s: &str| version(s).ok_or_else(|| AppError::invalid("Unrecognized release version.").with_details(s));
        let newer = parse(&self.tag_name)? > parse(current)?;
        let mut result = Check {
            current: current.into(),
            latest: self.tag_name.clone(),
            file: archive_name(target),
            status: Status::Current,
            bytes: 0,
            offer: None,
        };
        if !newer {
            return Ok(result);
        }
        let mut matching = self.assets.iter().filter(|a| a.name == result.file);
        let Some(asset) = matching.next() else {
            result.status = Status::Unavailable;
            return Ok(result);
        };
        if matching.next().is_some() || !(1..=MAX_DOWNLOAD).contains(&asset.size) || asset.id == 0 {
            return Err(AppError::invalid("The release has an ambiguous or invalid package."));
        }
        result.bytes = asset.size as u32;
        if let Some(checksum) = asset.sha256() {
            result.status = Status::Available;
            result.offer = Some(Offer { tag: self.tag_name.clone(), asset: asset.id.to_string(), checksum });
        } else {
            result.status = Status::NoChecksum;
        }
        Ok(result)
    }

    /// Resolve the offer again when the user confirms. A page can never supply a
    /// download address, archive path or trusted digest of its own.
    pub(crate) fn resolve(&self, offer: &Offer) -> Result<&Asset> {
        if self.check()?.offer.as_ref() != Some(offer) {
            return Err(AppError::conflict("The published package changed. Check for updates again."));
        }
        self.assets
            .iter()
            .find(|a| a.id.to_string() == offer.asset && a.name == archive_name(&platform()))
            .ok_or_else(|| AppError::conflict("The release is no longer available."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_as_program_updater() {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Case {
            tag: String,
            numbers: Option<[i32; 4]>,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!("../tests/fixtures/versions.json")).unwrap();
        assert_eq!(cases.len(), 24);
        for case in cases {
            assert_eq!(version(&case.tag), case.numbers, "{}", case.tag);
        }
    }

    fn release() -> Release {
        serde_json::from_value(json!({
            "tag_name":"v3.1.0",
            "assets":[
                {"name":"Smithbox.zip","id":1,"size":12},
                {"name":archive_name(&platform()),"id":2,"size":13,"digest":format!("SHA256:{}","AB".repeat(32))}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn compares_numeric_components_and_skips_unknown_tags() {
        assert_eq!(version("  V3 "), version("3.0"));
        assert!(version("v3.10.0") > version("3.9.100.9"));
        assert!(version("V3.0.0.0") > version("3.0.0"));
        for tag in ["", "v", "v3..0", "3.1.0-rc", "3.0.0.1.2", "../4.0", "1.2147483648"] {
            assert_eq!(version(tag), None, "{tag}");
        }
        let mut r = release();
        assert_eq!(r.compare("3.10.0", &platform()).unwrap().status, Status::Current);
        r.prerelease = true;
        assert!(r.check().is_err());
    }

    #[test]
    fn the_legacy_updater_can_only_choose_the_csharp_build() {
        let mut assets = ["macos-aarch64", "windows-x86_64", "linux-x86_64"].map(archive_name).to_vec();
        assets.push("Smithbox-v3.2.1.zip".into());
        let legacy = assets.iter().filter(|name| name.to_ascii_lowercase().ends_with(".zip")).collect::<Vec<_>>();
        assert_eq!(legacy, ["Smithbox-v3.2.1.zip"]);
        let mut index = release();
        index.assets[1].name = format!("{PRODUCT}-{}.zip", platform());
        assert_eq!(index.check().unwrap().status, Status::Unavailable);
    }

    #[test]
    fn offers_only_the_verified_native_zip_and_rechecks_its_identity() {
        let mut r = release();
        let offer = r.check().unwrap().offer.unwrap();
        assert_eq!(r.resolve(&offer).unwrap().id, 2);
        assert_eq!(offer.checksum, "ab".repeat(32));
        assert_eq!(r.compare("3.0.0", "other-platform").unwrap().status, Status::Unavailable);
        r.assets[1].id += 1;
        assert!(r.resolve(&offer).is_err());
        r.assets[1].digest = Some("sha256:abc".into());
        assert_eq!(r.check().unwrap().status, Status::NoChecksum);
        r.assets[1].digest = None;
        assert!(r.check().unwrap().offer.is_none());
        r.assets[0].name = archive_name(&platform());
        assert!(r.check().is_err());
    }
}
