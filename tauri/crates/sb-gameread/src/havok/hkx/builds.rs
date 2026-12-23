use super::{types_2015, types_2016, types_2018, types_2019};

/// The Havok build inside a game, as far as it decides which files the game takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HkxHavok {
    /// Dark Souls II, the original release: 32-bit files, which Smithbox doesn't write
    V2012,
    /// Dark Souls III and Scholar of the First Sin
    V2014,
    /// Dark Souls Remastered
    V2015,
    /// Sekiro
    V2016,
    /// Elden Ring and Nightreign
    V2018,
    /// Armored Core VI
    V2019,
}

/// What the files of a build are like.
pub(crate) struct HavokBuild {
    /// The version the game's own files carry (SDKV)
    pub version: &'static str,
    /// The sections known inside TYPE
    pub type_sections: &'static [[u8; 4]],
    /// The types behind each compendium ID of the game's own binders
    compendiums: &'static [(u64, &'static Compendium)],
    /// The type hashes the game's own files carry (THSH), for types without template parameters. In the order of the names
    hashes: &'static [(&'static str, u32)],
    /// Versions a few of the game's own files still have, though their hashes can't match
    pub older_versions: &'static [&'static str],
    /// Whether fields with flag 0x80 carry one more number
    pub field_extras: bool,
    /// The older in-place loader: it skips the type bodies, takes a section twice, and keeps the pointer table at the size it
    /// has
    pub streamed: bool,
    /// The older file format (`packfile.rs`), without sections of types. What is only about tagfiles is empty then
    pub packfile: bool,
    /// A curve of a degree the game has no function for is left out, where the later games crash
    pub skips_bad_degree: bool,
    /// Size of hkReferencedObject, which every class starts with
    pub base_size: i32,
    /// The rules don't know this build, so its files are not checked
    pub unread: bool,
}

/// The types in the game's own compendiums, by their number. Files that use one hold the numbers alone.
pub(crate) struct Compendium {
    pub names: &'static [&'static str],
    /// Bytes in one, or -1 when that isn't known
    pub sizes: &'static [i32],
}

const PACKFILE: HavokBuild = HavokBuild {
    version: "",
    type_sections: &[],
    compendiums: &[],
    hashes: &[],
    older_versions: &[],
    field_extras: false,
    streamed: false,
    packfile: true,
    skips_bad_degree: false,
    base_size: 0x18,
    unread: false,
};

const TAGFILE: HavokBuild = HavokBuild { packfile: false, ..PACKFILE };

static V2012: HavokBuild = HavokBuild { version: "hk_2012.1.0-r1", unread: true, ..PACKFILE };

/// Version text 142A660B0
static V2014: HavokBuild =
    HavokBuild { version: "hk_2014.1.0-r1", skips_bad_degree: true, base_size: 0x10, ..PACKFILE };

/// Sections 1408F9900. It has none of the later names TNA1, TBDY and ASTR, and refuses them.
static V2015: HavokBuild = HavokBuild {
    version: "20150100",
    type_sections: &[*b"TPTR", *b"TSTR", *b"TNAM", *b"FSTR", *b"TBOD", *b"THSH", *b"TPAD", *b"TSEQ"],
    hashes: types_2015::HASHES,
    streamed: true,
    base_size: 0x10,
    ..TAGFILE
};

/// Sections 14167C070, bodies skipped at 14167C19F
static V2016: HavokBuild = HavokBuild {
    version: "20160200",
    type_sections: &[
        *b"TPTR", *b"TSTR", *b"FSTR", *b"ASTR", *b"TNA1", *b"TBDY", *b"THSH", *b"TPAD", *b"TSEQ", *b"TNAM", *b"TBOD",
    ],
    compendiums: types_2016::COMPENDIUMS,
    hashes: types_2016::HASHES,
    older_versions: &["20150100"],
    streamed: true,
    ..TAGFILE
};

/// Section table 142DBC790
static V2018: HavokBuild = HavokBuild {
    version: "20180100",
    type_sections: &[
        *b"TPTR", *b"TSTR", *b"FSTR", *b"ASTR", *b"TNA1", *b"TBDY", *b"TSHA", *b"THSH", *b"TPRO", *b"TPHS", *b"TPAD",
        *b"TSEQ", *b"TNAM", *b"TBOD",
    ],
    compendiums: types_2018::COMPENDIUMS,
    hashes: types_2018::HASHES,
    ..TAGFILE
};

/// Section table 143CC8C00. TST1 and FST1 are read like TSTR and FSTR (141E5A6A0).
static V2019: HavokBuild = HavokBuild {
    version: "20190100",
    type_sections: &[
        *b"TPTR", *b"TST1", *b"FST1", *b"AST1", *b"TSTR", *b"FSTR", *b"ASTR", *b"TNA1", *b"TBDY", *b"TSHA", *b"THSH",
        *b"TPRO", *b"TPHS", *b"TPAD",
    ],
    compendiums: types_2019::COMPENDIUMS,
    hashes: types_2019::HASHES,
    older_versions: &["20160200"],
    field_extras: true,
    ..TAGFILE
};

impl HkxHavok {
    pub(crate) fn build(self) -> &'static HavokBuild {
        match self {
            Self::V2012 => &V2012,
            Self::V2014 => &V2014,
            Self::V2015 => &V2015,
            Self::V2016 => &V2016,
            Self::V2018 => &V2018,
            Self::V2019 => &V2019,
        }
    }
}

impl HavokBuild {
    pub fn compendium(&self, id: u64) -> Option<&'static Compendium> {
        self.compendiums.iter().find(|(known, _)| *known == id).map(|(_, compendium)| *compendium)
    }

    pub fn hash(&self, name: &[u8]) -> Option<u32> {
        let at = self.hashes.binary_search_by_key(&name, |(known, _)| known.as_bytes()).ok()?;
        Some(self.hashes[at].1)
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::super::classes_2014::CLASSES;
    use super::*;

    /// The tables of one build in C#.
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Tables {
        version: String,
        type_sections: String,
        older_versions: String,
        flags: String,
        base_size: i32,
        /// ID and digest of the names and sizes
        compendiums: Vec<String>,
        hashes: String,
        classes: String,
    }

    /// The number of lines and FNV-1a over them.
    fn digest(lines: impl Iterator<Item = String>) -> String {
        let (count, hash) = lines.fold((0, 0xCBF2_9CE4_8422_2325), |(count, hash), line| {
            let bytes = line.bytes().chain(*b"\n");
            (count + 1, bytes.fold(hash, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)))
        });
        format!("{count} {hash:X}")
    }

    #[test]
    fn tables_are_those_of_csharp() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hkx/tables.json");
        let all: Vec<Tables> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        use HkxHavok::*;
        let builds = [V2012, V2014, V2015, V2016, V2018, V2019];
        assert_eq!(all.len(), builds.len());
        for (kind, expected) in builds.into_iter().zip(all) {
            let build = kind.build();
            let sections: Vec<_> = build.type_sections.iter().map(|id| std::str::from_utf8(id).unwrap()).collect();
            let mut compendiums = build.compendiums.to_vec();
            compendiums.sort_unstable_by_key(|(id, _)| *id);
            let compendiums: Vec<_> = (compendiums.iter())
                .map(|(id, types)| {
                    assert_eq!(types.names.len(), types.sizes.len());
                    let lines = types.names.iter().zip(types.sizes).map(|(name, size)| format!("{name} {size}"));
                    format!("{id:X} {}", digest(lines))
                })
                .collect();
            assert_eq!(build.version, expected.version);
            assert_eq!(sections.join(" "), expected.type_sections, "{kind:?}");
            assert_eq!(build.older_versions.join(" "), expected.older_versions, "{kind:?}");
            let flags = [
                ("FieldExtras", build.field_extras),
                ("Streamed", build.streamed),
                ("Packfile", build.packfile),
                ("SkipsBadDegree", build.skips_bad_degree),
                ("Unread", build.unread),
            ];
            let flags: Vec<_> = flags.iter().filter(|(_, is_set)| *is_set).map(|(name, _)| *name).collect();
            assert_eq!(flags.join(" "), expected.flags, "{kind:?}");
            assert_eq!(build.base_size, expected.base_size, "{kind:?}");
            assert_eq!(compendiums, expected.compendiums, "{kind:?}");
            let hashes = digest(build.hashes.iter().map(|(name, hash)| format!("{name} {hash:08X}")));
            assert_eq!(hashes, expected.hashes, "{kind:?}");
            assert!(build.hashes.is_sorted_by(|a, b| a.0 < b.0), "{kind:?}");
            assert_eq!(digest(CLASSES.iter().map(|name| name.to_string())), expected.classes);
        }
        assert!(CLASSES.is_sorted_by(|a, b| a < b));
    }
}
