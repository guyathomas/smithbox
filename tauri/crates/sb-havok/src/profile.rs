//! Which SDK, layout defaults and type registry each game uses.

use crate::reflection::TypeRegistry;
use std::fmt;
use std::sync::OnceLock;

/// The container format of a Havok file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HavokContainer {
    #[default]
    Unknown,
    /// Magic 0x57E0E057, three sections with fixups. DeS to DS3.
    Packfile,
    /// A TAG0 root section. DS1R, SDT, ER, NR, AC6, DB.
    Tagfile,
    /// A TCM0 root section, holding the types that tagfiles refer to by id.
    Compendium,
    /// Old binary tagfile (magic 0xCAB00D1E or 0xD011FACE): DS3/SDT behbnd .hkt files. Not supported.
    LegacyTagfile,
    /// Havok XML (2018 only).
    Xml,
}

/// A Havok SDK version, as far as the file layout is concerned.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HavokSdk {
    #[default]
    Unknown,
    /// Havok 4.5 (some DeS animations). Nothing reads it.
    Hk4x,
    /// Havok 5.1 / 5.5 (DeS). 32-bit, big-endian.
    Hk5x,
    /// hk_2010.2.0 (DS1). 32-bit.
    Hk2010,
    /// hk_2012.1.0 (DS2). 32-bit. Also DS2's few hk_2011.3.0 files, which share its layouts.
    Hk2012,
    /// hk_2014.1.0 (DS2S, BB, DS3, some SDT).
    Hk2014,
    /// 20150100 tagfiles (DS1R).
    Hk2015,
    /// 20160200 tagfiles (SDT, a few ER/AC6 files).
    Hk2016,
    /// 20180100 tagfiles (ER, NR, DB_NT, DB).
    Hk2018,
    /// 20190100 tagfiles (AC6).
    Hk2019,
}

impl HavokSdk {
    /// The SDK of a packfile's contents version ("hk_2014.1.0-r1", "Havok-5.5.0-r1") or a tagfile's SDKV ("20180100").
    pub fn from_version_string(version: &str) -> Self {
        let versions = [
            ("Havok-4.", Self::Hk4x),
            ("Havok-5.", Self::Hk5x),
            ("hk_2010", Self::Hk2010),
            // DS2 holds 9 hk_2011.3.0 files (character binders) beside its hk_2012 ones: the same packfile version and
            // classes, read with the 2012 registry
            ("hk_2011", Self::Hk2012),
            ("hk_2012", Self::Hk2012),
            ("hk_2014", Self::Hk2014),
            ("2015", Self::Hk2015),
            ("2016", Self::Hk2016),
            ("2018", Self::Hk2018),
            ("2019", Self::Hk2019),
        ];
        versions.into_iter().find(|(prefix, _)| version.starts_with(prefix)).map_or(Self::Unknown, |(_, sdk)| sdk)
    }

    /// Whether files of this SDK can be read.
    pub fn is_in_scope(self) -> bool {
        !matches!(self, Self::Unknown | Self::Hk4x)
    }
}

/// How one game stores its Havok files: the SDK, the layout defaults of a new file, and the type registry plus overlays
/// that describe its classes. The format of an existing file always comes from the file itself
/// ([`HavokFileInfo`](crate::HavokFileInfo)); the profile only chooses the registry and the defaults.
#[derive(Debug)]
pub struct HavokProfile {
    /// Smithbox's short game name.
    pub game: &'static str,
    pub sdk: HavokSdk,
    pub default_container: HavokContainer,
    pub pointer_size: u8,
    pub big_endian: bool,
    registry: &'static RegistrySource,
}

/// A registry's XML files, and the registry once something has asked for it. Profiles with the same files share one.
#[derive(Debug)]
struct RegistrySource {
    file: (&'static str, &'static [u8]),
    overlays: &'static [(&'static str, &'static [u8])],
    loaded: OnceLock<TypeRegistry>,
}

macro_rules! resource {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../../../src/Havok/Havok.Core/Res/", $name)) as &[u8])
    };
}

macro_rules! registries {
    ($($name:ident: $file:literal $(+ $overlay:literal)*;)*) => {
        $(static $name: RegistrySource = RegistrySource {
            file: resource!($file),
            overlays: &[$(resource!($overlay)),*],
            loaded: OnceLock::new(),
        };)*
    };
}

registries! {
    REGISTRY_5_5: "HavokTypeRegistry05050000.xml";
    REGISTRY_5_1: "HavokTypeRegistry05050000.xml" + "HavokTypeRegistry05050000_DES_51.xml";
    REGISTRY_2010: "HavokTypeRegistry20100200.xml";
    REGISTRY_2012: "HavokTypeRegistry20120100.xml";
    REGISTRY_2014: "HavokTypeRegistry20140100.xml";
    REGISTRY_2014_BB: "HavokTypeRegistry20140100.xml" + "HavokTypeRegistry20140100_BB.xml";
    REGISTRY_2015: "HavokTypeRegistry20150100.xml";
    REGISTRY_2016: "HavokTypeRegistry20160200.xml";
    REGISTRY_2018: "HavokTypeRegistry20180100.xml";
    REGISTRY_2018_NR: "HavokTypeRegistry20180100.xml" + "HavokTypeRegistry20180100_NR.xml";
    REGISTRY_2018_DB_NT: "HavokTypeRegistry20180100.xml" + "HavokTypeRegistry20180100_DB_NT.xml";
    REGISTRY_2019: "HavokTypeRegistry20190100.xml";
}

const fn packfile(
    game: &'static str,
    sdk: HavokSdk,
    pointer_size: u8,
    big_endian: bool,
    registry: &'static RegistrySource,
) -> HavokProfile {
    HavokProfile { game, sdk, default_container: HavokContainer::Packfile, pointer_size, big_endian, registry }
}

const fn tagfile(game: &'static str, sdk: HavokSdk, registry: &'static RegistrySource) -> HavokProfile {
    HavokProfile { game, sdk, default_container: HavokContainer::Tagfile, pointer_size: 8, big_endian: false, registry }
}

pub static DES: HavokProfile = packfile("DES", HavokSdk::Hk5x, 4, true, &REGISTRY_5_5);
/// DeS's few Havok-5.1 files: the 5.5 registry with the 5.1 overlay.
pub static DES_51: HavokProfile = packfile("DES", HavokSdk::Hk5x, 4, true, &REGISTRY_5_1);
pub static DS1: HavokProfile = packfile("DS1", HavokSdk::Hk2010, 4, false, &REGISTRY_2010);
pub static DS1R: HavokProfile = tagfile("DS1R", HavokSdk::Hk2015, &REGISTRY_2015);
pub static DS2: HavokProfile = packfile("DS2", HavokSdk::Hk2012, 4, false, &REGISTRY_2012);
pub static DS2S: HavokProfile = packfile("DS2S", HavokSdk::Hk2014, 8, false, &REGISTRY_2014);
/// A PS4 (Itanium C++ ABI) build, whose layouts are the DS3 ones recomputed.
pub static BB: HavokProfile = packfile("BB", HavokSdk::Hk2014, 8, false, &REGISTRY_2014_BB);
pub static DS3: HavokProfile = packfile("DS3", HavokSdk::Hk2014, 8, false, &REGISTRY_2014);
pub static SDT: HavokProfile = tagfile("SDT", HavokSdk::Hk2016, &REGISTRY_2016);
pub static ER: HavokProfile = tagfile("ER", HavokSdk::Hk2018, &REGISTRY_2018);
pub static NR: HavokProfile = tagfile("NR", HavokSdk::Hk2018, &REGISTRY_2018_NR);
pub static DB_NT: HavokProfile = tagfile("DB_NT", HavokSdk::Hk2018, &REGISTRY_2018_DB_NT);
/// Uses ER's types; no DB game data was surveyed.
pub static DB: HavokProfile = tagfile("DB", HavokSdk::Hk2018, &REGISTRY_2018);
pub static AC6: HavokProfile = tagfile("AC6", HavokSdk::Hk2019, &REGISTRY_2019);

impl HavokProfile {
    /// One profile per game. DeS's second one ([`DES_51`]) isn't included.
    pub fn all() -> [&'static Self; 13] {
        [&DES, &DS1, &DS1R, &DS2, &DS2S, &BB, &DS3, &SDT, &ER, &NR, &DB_NT, &DB, &AC6]
    }

    /// The profile for a game's short name ("ER", "DS3"...).
    pub fn from_game(game: &str) -> Option<&'static Self> {
        Self::all().into_iter().find(|p| p.game.eq_ignore_ascii_case(game))
    }

    /// The profile for a file of a game: DeS keeps a few Havok-5.1 files beside its 5.5 ones.
    pub fn for_file(game: &str, sdk_version: &str) -> Option<&'static Self> {
        if game.eq_ignore_ascii_case("DES") && sdk_version.starts_with("Havok-5.1") {
            Some(&DES_51)
        } else {
            Self::from_game(game)
        }
    }

    /// The base registry's file name.
    pub fn registry_file(&self) -> &'static str {
        self.registry.file.0
    }

    /// The file names of the overlays applied to the registry, in order.
    pub fn overlay_files(&self) -> impl Iterator<Item = &'static str> {
        self.registry.overlays.iter().map(|(name, _)| *name)
    }

    /// The game's types. Loaded on first use (some milliseconds), then kept.
    pub fn registry(&self) -> &'static TypeRegistry {
        let source = self.registry;
        source.loaded.get_or_init(|| {
            let overlays: Vec<&[u8]> = source.overlays.iter().map(|(_, xml)| *xml).collect();
            // The XML is part of the program, and the tests load every registry
            TypeRegistry::from_xml(source.file.1, &overlays)
                .unwrap_or_else(|e| panic!("the built-in registry {} is broken: {e}", source.file.0))
        })
    }
}

impl PartialEq for HavokProfile {
    fn eq(&self, other: &Self) -> bool {
        self.game == other.game && std::ptr::eq(self.registry, other.registry)
    }
}

impl Eq for HavokProfile {}

impl fmt::Display for HavokProfile {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} ({:?})", self.game, self.sdk)
    }
}
