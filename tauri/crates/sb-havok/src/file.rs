//! One way in for the Havok files of every supported game. The file decides the format and SDK; the game picks the
//! registry overlay (NR, DB_NT, BB, DeS 5.1...).

use crate::info::HavokFileInfo;
use crate::packfile::{self, PackfileSource};
use crate::profile::{self, HavokContainer, HavokProfile, HavokSdk};
use crate::reflection::Type;
use crate::tagfile::{self, HavokCompendium, TagfileDialect, TagfileSource};
use crate::value::{ObjectGraph, ObjectId, Record};
use sb_io::{Error, Result};
use std::sync::Arc;

/// A Havok file held in memory: its objects, the format it was read from, and the profile and compendium used to read
/// it, so it can be written back in the same form.
#[derive(Debug, Clone)]
pub struct HavokDocument {
    pub profile: &'static HavokProfile,
    /// The header of the file this was read from.
    pub info: HavokFileInfo,
    /// Every object the file held: in the order of the items for tagfiles, and of the data section for packfiles.
    pub objects: ObjectGraph,
    /// Normally an hkRootLevelContainer. Only what it leads to is written.
    pub root: ObjectId,
    /// The compendium the file was read against, if its types live in one. Writes refer to the same compendium.
    pub compendium: Option<Arc<HavokCompendium>>,
    pub source: HavokSource,
}

/// What writing a document takes from the file it was read from, and what its format is.
#[derive(Debug, Clone, PartialEq)]
pub enum HavokSource {
    /// Without a source, a 64-bit little-endian hk_2014 packfile is written.
    Packfile(Option<PackfileSource>),
    /// Without a source, the types are written out from the registry.
    Tagfile(Option<TagfileSource>),
}

impl HavokDocument {
    /// Reads a packfile or tagfile of a game. The compendium is needed for tagfiles whose types live in their binder's
    /// compendium; it is ignored for files that don't refer to one, and for files of another SDK.
    pub fn read(data: &[u8], game: &'static HavokProfile, compendium: Option<&Arc<HavokCompendium>>) -> Result<Self> {
        let info = HavokFileInfo::read(data);
        let profile = profile_for(game, &info)?;
        match info.container {
            HavokContainer::Packfile => {
                let file = packfile::read(data, profile.registry())?;
                let source = HavokSource::Packfile(Some(file.source));
                Ok(Self { profile, info, objects: file.objects, root: file.root, compendium: None, source })
            }
            HavokContainer::Tagfile => {
                let used = compendium.filter(|c| info.uses_compendium && c.sdk == profile.sdk).cloned();
                let file = tagfile::read(data, profile.registry(), dialect(profile)?, used.as_deref())?;
                let source = HavokSource::Tagfile(Some(file.source));
                Ok(Self { profile, info, objects: file.objects, root: file.root, compendium: used, source })
            }
            _ => Err(Error::unsupported(format!("{info} can't be read as a document."))),
        }
    }

    /// Writes the document in the form it was read.
    pub fn write(&self) -> Result<Vec<u8>> {
        match &self.source {
            HavokSource::Packfile(source) => packfile::write(&self.objects, self.root, source.as_ref(), true),
            HavokSource::Tagfile(source) => {
                let dialect = dialect(self.profile)?;
                tagfile::write(&self.objects, self.root, dialect, source.as_ref(), self.compendium.as_deref())
            }
        }
    }

    /// The root object. Panics if [`root`](Self::root) was set to an object that doesn't exist.
    pub fn root(&self) -> &Record {
        &self.objects[self.root]
    }
}

/// Reads a type compendium, for the tagfiles of a binder that refer to it.
pub fn read_compendium(data: &[u8], game: &'static HavokProfile) -> Result<HavokCompendium> {
    let profile = profile_for(game, &HavokFileInfo::read(data))?;
    tagfile::read_compendium(data, profile.registry(), dialect(profile)?)
}

/// The profile a file of a game is read with: the game's own, unless the file is of another SDK (ER and AC6 keep a few
/// Sekiro-era 2016 files), in which case the profile of that SDK's own game.
pub fn profile_for(game: &'static HavokProfile, file: &HavokFileInfo) -> Result<&'static HavokProfile> {
    if file.sdk == HavokSdk::Hk5x {
        let own = HavokProfile::for_file(game.game, &file.sdk_version);
        return Ok(own.filter(|p| p.sdk == HavokSdk::Hk5x).unwrap_or(&profile::DES));
    }
    if file.sdk == game.sdk || file.sdk == HavokSdk::Unknown {
        return Ok(game);
    }
    match file.sdk {
        HavokSdk::Hk2010 => Ok(&profile::DS1),
        HavokSdk::Hk2012 => Ok(&profile::DS2),
        HavokSdk::Hk2014 => Ok(&profile::DS3),
        HavokSdk::Hk2015 => Ok(&profile::DS1R),
        HavokSdk::Hk2016 => Ok(&profile::SDT),
        HavokSdk::Hk2018 => Ok(&profile::ER),
        HavokSdk::Hk2019 => Ok(&profile::AC6),
        _ => Err(Error::unsupported(format!("{file} files aren't supported."))),
    }
}

/// Whether a game's registry gives a type a field, by its Havok name (`additiveType`) or its C# one
/// (`m_additiveType`). Games of one SDK differ: NR and DB_NT have fields ER doesn't.
pub fn has_field(ty: Type, field: &str) -> bool {
    let name = field.strip_prefix("m_").unwrap_or(field);
    ty.fields().iter().any(|f| &*f.name == name)
}

fn dialect(profile: &HavokProfile) -> Result<&'static TagfileDialect> {
    TagfileDialect::for_sdk(profile.sdk)
        .ok_or_else(|| Error::unsupported(format!("{:?} has no tagfile format.", profile.sdk)))
}
