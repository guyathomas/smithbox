//! Binder membership, versions and resource identities on one side of the merge.
//! Keep the small effects. Fingerprint textures and models as each binder is opened,
//! so reviewing an entire SFX folder does not retain all of its uncompressed data.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::{DocId, Result};
use sb_project::vfs::VfsPath;
use sha2::{Digest, Sha256};

use crate::core::{
    binders::{classify, EffectTable, FileKind, SfxReader},
    GameFormat, ResourceKind,
};

#[derive(Clone)]
pub(super) struct Version {
    pub local: Option<(DocId, u32)>,
    pub bytes: Arc<[u8]>,
    pub list: Option<Arc<[u8]>>,
    pub binders: BTreeSet<String>,
}

impl Version {
    pub fn loose(bytes: Vec<u8>) -> Self {
        Self { local: None, bytes: bytes.into(), list: None, binders: BTreeSet::new() }
    }
}

impl Version {
    pub fn description(&self) -> String {
        let mut result = format!("{} bytes", self.bytes.len());
        for name in &self.binders {
            result.push('\n');
            result.push_str(name.rsplit('/').next().unwrap_or(name));
        }
        result
    }
}

#[derive(Clone)]
pub(super) struct Resource {
    pub name: String,
    pub kind: ResourceKind,
    pub binder: String,
    pub internal: String,
    pub digest: [u8; 32],
    pub size: usize,
}

pub(super) fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(super) type ResourceKey = (u8, String, String);

impl Resource {
    pub fn new(kind: ResourceKind, name: String, binder: &str, internal: &str, bytes: &[u8]) -> Self {
        Self {
            name,
            kind,
            binder: binder.to_owned(),
            internal: internal.to_owned(),
            digest: digest(bytes),
            size: bytes.len(),
        }
    }

    pub fn key(&self) -> ResourceKey {
        (
            match self.kind {
                ResourceKind::Animation => 0,
                ResourceKind::Model => 1,
                ResourceKind::Texture => 2,
            },
            self.name.to_ascii_lowercase(),
            self.binder.clone(),
        )
    }
}

#[derive(Default)]
pub(super) struct Side {
    pub effects: BTreeMap<i32, Vec<Version>>,
    pub binders: BTreeMap<String, VfsPath>,
    pub resources: BTreeMap<ResourceKey, Resource>,
    pub tables: BTreeMap<(String, String), EffectTable>,
    pub warnings: Vec<String>,
}

impl Side {
    pub fn add(&mut self, id: i32, version: Version) {
        let versions = self.effects.entry(id).or_default();
        if let Some(known) = versions.iter_mut().find(|v| v.bytes == version.bytes && v.local == version.local) {
            known.binders.extend(version.binders);
            if known.list.is_none() {
                known.list = version.list;
            }
        } else {
            versions.push(version);
        }
    }

    pub fn copies(&self, id: i32) -> &[Version] {
        self.effects.get(&id).map(Vec::as_slice).unwrap_or_default()
    }

    /// Don't count a binder as evidence for removals unless every effect entry was read.
    pub fn read(
        &mut self,
        key: &str,
        path: &VfsPath,
        data: Vec<u8>,
        format: &GameFormat,
        options: &ReadOptions,
        resources_only: bool,
    ) -> Result<()> {
        let reader = SfxReader::open(data, format.is_ffx(), options)?;
        let mut lists = BTreeMap::new();
        let mut effects = Vec::new();
        let mut resources = Vec::new();
        let mut tables = Vec::new();
        for file in reader.files() {
            let name = file.name.as_deref().unwrap_or_default();
            let resource =
                |kind, stem| -> Result<Resource> { Ok(Resource::new(kind, stem, key, name, &reader.read(file)?)) };
            match classify(name, format.extension()) {
                FileKind::Texture(stem) => resources.push(resource(ResourceKind::Texture, stem)?),
                FileKind::Model(stem) => resources.push(resource(ResourceKind::Model, stem)?),
                FileKind::Animation(stem) => resources.push(resource(ResourceKind::Animation, stem)?),
                _ if resources_only => (),
                FileKind::Effect(id) => {
                    let stem =
                        name.rsplit(['/', '\\']).next().unwrap_or(name).rsplit_once('.').map_or(name, |(stem, _)| stem);
                    effects.push((id, stem.to_ascii_lowercase(), reader.read(file)?.into_owned()));
                }
                FileKind::ResourceList(stem) => {
                    lists.entry(stem.to_ascii_lowercase()).or_insert(file);
                }
                FileKind::EffectTable => {
                    if let Some(table) = EffectTable::read(&reader.read(file)?) {
                        tables.push((name.to_ascii_lowercase(), table));
                    } else {
                        self.warnings.push(format!("Unreadable_Table: {key}/{name}"));
                    }
                }
                FileKind::Other => (),
            }
        }
        let mut versions = Vec::with_capacity(effects.len());
        for (id, stem, bytes) in effects {
            let mut v = Version::loose(bytes);
            v.binders.insert(key.to_owned());
            if let Some(file) = lists.get(&stem) {
                v.list = Some(reader.read(file)?.as_ref().into())
            }
            versions.push((id, v));
        }
        for (id, v) in versions {
            self.add(id, v);
        }
        for r in resources {
            self.resources.entry(r.key()).or_insert(r);
        }
        for (name, table) in tables {
            self.tables.insert((key.to_owned(), name), table);
        }
        self.binders.insert(key.to_owned(), path.clone());
        Ok(())
    }
}

pub(super) fn binder_key(path: &VfsPath) -> String {
    let key = path.key().trim_start_matches('/');
    key.strip_suffix(".dcx").unwrap_or(key).to_owned()
}
