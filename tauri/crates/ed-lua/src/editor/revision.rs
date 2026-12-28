//! A Lua save rebuilds the list of scripts and globals. Check that those entries
//! still belong to the version read by the editor before replacing them.

use std::collections::HashMap;

use sb_containers::binder::FileFlags;
use sb_containers::BinderFile;
use sb_io::encoding::to_lower_invariant;
use sha2::{Digest, Sha256};

use super::loading::{entry_name, has_extension};

#[derive(Debug, PartialEq, Eq)]
struct Member {
    path: String,
    id: i32,
    flags: FileFlags,
    bytes: [u8; 32],
}

type Members = HashMap<String, Member>;

/// Script actions address a filename, so a repeated filename is ambiguous
/// even when the binder stores it under two different directories.
fn members(entries: &[BinderFile]) -> Option<Members> {
    let mut files = Members::new();
    for entry in entries {
        if ![".lua", ".luagnl", ".luainfo"].iter().any(|ext| has_extension(entry, ext)) {
            continue;
        }
        let member = Member {
            path: entry.name.clone()?,
            id: entry.id,
            flags: entry.flags,
            bytes: Sha256::digest(&entry.bytes).into(),
        };
        if files.insert(to_lower_invariant(entry_name(entry)), member).is_some() {
            return None;
        }
    }
    Some(files)
}

#[derive(Debug)]
pub(super) struct Revision {
    whole: [u8; 32],
    scripts: Option<Members>,
}

impl Revision {
    pub fn new(data: &[u8], entries: &[BinderFile]) -> Self {
        Self { whole: Sha256::digest(data).into(), scripts: members(entries) }
    }

    pub fn matches(&self, data: &[u8]) -> bool {
        self.whole == <[u8; 32]>::from(Sha256::digest(data))
    }

    pub fn contains(&self, name: &str) -> bool {
        self.scripts.as_ref().is_some_and(|files| files.contains_key(&to_lower_invariant(name)))
    }

    /// A script restored by undo can have saved text while its name was
    /// most recently used to save another script.
    pub fn matches_script(&self, name: &str, bytes: &[u8]) -> bool {
        let saved = self.scripts.as_ref().and_then(|files| files.get(&to_lower_invariant(name)));
        saved.is_some_and(|member| member.bytes == <[u8; 32]>::from(Sha256::digest(bytes)))
    }

    /// A separate recovery copy can supersede newer bytes at the same slot.
    /// Keep any external additions that don't compete with a local insertion.
    pub fn accepts(&self, entries: &[BinderFile], recovering: bool, adding: impl Fn(&str) -> bool) -> bool {
        let (Some(before), Some(now)) = (&self.scripts, members(entries)) else { return false };
        if !recovering {
            return before == &now;
        }
        before.iter().all(|(name, old)| {
            now.get(name).is_some_and(|new| (old.id, old.flags, &old.path) == (new.id, new.flags, &new.path))
        }) && now.keys().all(|name| before.contains_key(name) || name.ends_with(".lua") && !adding(name))
    }
}
