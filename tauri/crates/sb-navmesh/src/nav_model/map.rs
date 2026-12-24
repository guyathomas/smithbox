use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_havok::{HavokDocument, ObjectId};
use sb_hkgeom::nav::{self, NavMesh};
use sb_io::{Matrix4x4, Quaternion, Result, Vector3};
use sb_nav::nva::{Connector, Navmesh, NodeBank, Section};
use sb_nav::{Nva, Nvc};

use super::profile::{self, NavGameProfile};
use super::{tree, FileChange};

/// The two navmesh sets of a map. A model has a mesh in each: an `n` file and an `o` file, listed in the first and second
/// half of the NVA's navmeshes. O meshes are coarser, for large characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavmeshSet {
    N,
    O,
}

/// A navmesh HKX file of a map's binder.
#[derive(Debug, Clone)]
pub struct NavmeshFile {
    /// The file name without extension, e.g. n10_01_00_00_001000.
    pub name: String,
    /// Replaced as a whole by an edit, so that undo can keep the old one.
    pub document: Arc<HavokDocument>,
    /// The first navmesh of the document, which is the only one in the game's files.
    pub mesh: Option<NavMesh>,
    pub mesh_id: Option<ObjectId>,
    /// Whether the file has a face tree, through which the game finds faces.
    pub has_mediator: bool,
    /// The file's ID in the binder, which tells the game its set and quarter ([`BinderKind`](super::BinderKind)). `None`
    /// for a file that an edit added, until a save gives it one.
    pub binder_id: Option<i32>,
}

impl NavmeshFile {
    pub fn new(name: impl Into<String>, document: Arc<HavokDocument>) -> Result<Self> {
        let objects = &document.objects;
        let mesh_id = tree::meshes(objects).next();
        let mut has_mediator = !nav::query_mediators(objects).is_empty();
        for mesh in tree::meshes(objects) {
            has_mediator |=
                nav::cached_face_tree(objects, mesh)?.is_some() || !tree::trees_of(&document, mesh)?.is_empty();
        }
        Ok(Self {
            name: name.into(),
            mesh: mesh_id.map(|id| NavMesh::read(objects, id)).transpose()?,
            mesh_id,
            has_mediator,
            binder_id: None,
            document,
        })
    }

    pub fn face_count(&self) -> usize {
        self.mesh.as_ref().map_or(0, |mesh| mesh.faces.len())
    }
}

/// One navmesh model of a map: its entries in the NVA's list, by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavmeshModel {
    pub model_id: i32,
    pub n_entry: usize,
    pub o_entry: Option<usize>,
    /// The entries of the quarters its n mesh is split into (open world only), in the order of the quarters. When a model
    /// has them, its n file is empty.
    pub quarters: Vec<usize>,
}

impl NavmeshModel {
    pub fn entry(&self, set: NavmeshSet) -> Option<usize> {
        match set {
            NavmeshSet::N => Some(self.n_entry),
            NavmeshSet::O => self.o_entry,
        }
    }
}

/// An NVC file that names a map, on either side.
#[derive(Debug, Clone, PartialEq)]
pub struct NvcFile {
    /// The file name without extension: the two map names, e.g. m60_33_41_00_m60_33_42_00.
    pub name: String,
    pub nvc: Nvc,
}

impl NvcFile {
    /// The first map of the name, whose navmeshes are the connectors' main ones.
    pub fn map_a(&self) -> &str {
        self.name.get(..12).unwrap_or_default()
    }

    /// The second map of the name, whose navmeshes are the connectors' targets.
    pub fn map_b(&self) -> &str {
        self.name.get(13..25).unwrap_or_default()
    }

    /// The map on the other side from the given one.
    pub fn opposite(&self, map_id: &str) -> &str {
        if map_id == self.map_a() {
            self.map_b()
        } else {
            self.map_a()
        }
    }
}

/// The navigation data of one map.
#[derive(Debug, Clone)]
pub struct NavigationMap {
    pub map_id: String,
    pub nva: Nva,
    /// The navmesh files of the binder, by name.
    pub files: IndexMap<String, NavmeshFile>,
    /// The NVC files that name this map.
    pub nvcs: Vec<NvcFile>,
    /// The map name the navmesh files and NameIDs carry. Usually the map itself; some open world tiles ending in _10 are
    /// versions of the _00 tile and use its names (m60_44_36_10 has q60_44_36_00_443600_0), others their own.
    pub name_base: String,
    pub profile: &'static NavGameProfile,
    /// The binder IDs of the files as they were read, so that a file that comes back gets its own.
    binder_ids: HashMap<String, i32>,
}

impl NavigationMap {
    pub fn new(
        map_id: impl Into<String>,
        nva: Nva,
        files: IndexMap<String, NavmeshFile>,
        nvcs: Vec<NvcFile>,
        profile: &'static NavGameProfile,
    ) -> Self {
        let map_id = map_id.into();
        let name_base = detect_name_base(&map_id, files.keys().map(String::as_str));
        let binder_ids = files.iter().filter_map(|(name, file)| Some((name.clone(), file.binder_id?))).collect();
        Self { map_id, nva, files, nvcs, name_base, profile, binder_ids }
    }

    pub fn navmeshes(&self) -> &[Navmesh] {
        self.nva.navmeshes.as_ref().map_or(&[], |section| &section.entries)
    }

    /// Without navmeshes in the file, changes to the list are lost.
    pub(crate) fn navmeshes_mut(&mut self) -> &mut [Navmesh] {
        self.nva.navmeshes.as_mut().map_or(&mut [], |section| &mut section.entries)
    }

    pub fn connectors(&self) -> &[Connector] {
        entries(&self.nva.connectors)
    }

    pub fn node_banks(&self) -> &[NodeBank] {
        entries(&self.nva.node_banks)
    }

    /// The navmesh models, in the order of their n entries in the NVA.
    pub fn models(&self) -> Vec<NavmeshModel> {
        let entries = self.navmeshes();
        let of_set = |set| {
            move |&(_, entry): &(usize, &Navmesh)| {
                set_of(entry, self.profile) == set && quarter_of(entry, self.profile).is_none()
            }
        };
        let model = |(n_entry, n): (usize, &Navmesh)| {
            // The o entry repeats the n entry's NameID with the game's offset added
            let mirror = self.profile.mirror_of(n.name_id as u32);
            let is_o = of_set(NavmeshSet::O);
            let o_entry = (entries.iter().position(|e| e.name_id as u32 == mirror))
                .or_else(|| entries.iter().enumerate().find(|e| is_o(e) && e.1.model_id == n.model_id).map(|(i, _)| i));

            let mut quarters: Vec<_> = (entries.iter().enumerate())
                .filter(|(_, e)| e.model_id == n.model_id && set_of(e, self.profile) == NavmeshSet::N)
                .filter_map(|(i, e)| Some((quarter_of(e, self.profile)?, i)))
                .collect();
            quarters.sort_by_key(|&(quarter, _)| quarter);
            let quarters = quarters.into_iter().map(|(_, i)| i).collect();
            NavmeshModel { model_id: n.model_id, n_entry, o_entry, quarters }
        };
        entries.iter().enumerate().filter(of_set(NavmeshSet::N)).map(model).collect()
    }

    /// Whether a model has no faces in either set. The game's files mostly mark such placeholders with `unk4c` = 1.
    pub fn is_placeholder(&self, model: &NavmeshModel) -> bool {
        let is_empty = |entry: Option<usize>| entry.is_none_or(|i| self.navmeshes()[i].face_count == 0);
        is_empty(Some(model.n_entry)) && is_empty(model.o_entry) && model.quarters.is_empty()
    }

    /// The position of the navmesh entry with a NameID.
    pub fn find_navmesh(&self, name_id: i32) -> Option<usize> {
        self.navmeshes().iter().position(|entry| entry.name_id == name_id)
    }

    /// The file an entry's faces are in: its q file for a quarter, else its n or o file.
    pub fn file_of(&self, entry: &Navmesh) -> Option<&NavmeshFile> {
        self.files.get(&self.file_name_of(entry))
    }

    /// The mesh with an entry's faces.
    pub fn mesh_of(&self, entry: &Navmesh) -> Option<&NavMesh> {
        self.file_of(entry)?.mesh.as_ref()
    }

    /// The name of the file an entry's faces are in.
    pub fn file_name_of(&self, entry: &Navmesh) -> String {
        file_name(&self.name_base, entry, self.profile)
    }

    /// Puts in the files that an edit changed, or takes out those it removed.
    pub fn replace_files(&mut self, changes: &[FileChange]) -> Result<()> {
        for change in changes {
            let Some(document) = &change.after else {
                self.files.shift_remove(&change.name);
                continue;
            };
            let mut file = NavmeshFile::new(&change.name, document.clone())?;
            file.binder_id = self.binder_ids.get(&change.name).copied();
            self.files.insert(change.name.clone(), file);
        }
        self.name_base = detect_name_base(&self.map_id, self.files.keys().map(String::as_str));
        Ok(())
    }

    /// The positions of a set's entries: for the n set, the n entries and the quarters, whose n file is empty.
    pub fn entries_of(&self, set: NavmeshSet) -> impl Iterator<Item = (usize, &Navmesh)> {
        self.navmeshes().iter().enumerate().filter(move |(_, entry)| set_of(entry, self.profile) == set)
    }
}

pub(crate) fn entries<T>(section: &Option<Section<T>>) -> &[T] {
    section.as_ref().map_or(&[], |section| &section.entries)
}

/// The entries of a section to change. Those of a section the file doesn't have are lost.
pub(crate) fn entries_mut<T>(section: &mut Option<Section<T>>) -> &mut [T] {
    section.as_mut().map_or(&mut [], |section| &mut section.entries)
}

/// The map name a map's navmesh files carry: the map itself, or for an open world version tile (_10, and in NR also _20
/// and on) the _00 tile when the files are named after it.
fn detect_name_base<'a>(map_id: &str, file_names: impl Iterator<Item = &'a str> + Clone) -> String {
    // After the letter of their set
    let is_named_after = |map: &str| {
        let map = map.get(1..).unwrap_or_default();
        file_names.clone().any(|name| name.get(1..).is_some_and(|rest| rest.starts_with(map)))
    };
    if profile::is_open_world(map_id) && !map_id.ends_with("_00") && !is_named_after(map_id) {
        let base = map_id.get(..map_id.len().saturating_sub(3)).map(|tile| format!("{tile}_00"));
        if let Some(base) = base.filter(|base| is_named_after(base)) {
            return base;
        }
    }
    map_id.to_owned()
}

/// The set an entry belongs to, from bit 1 of its NameID's prefix, as Elden Ring's code tests it. Always n in a game without
/// an o set, where placeholders with NameID -1 would otherwise read as o.
pub fn set_of(entry: &Navmesh, profile: &NavGameProfile) -> NavmeshSet {
    if profile.has_o_set && (entry.name_id as u32 / 1_000_000_000) & 2 != 0 {
        NavmeshSet::O
    } else {
        NavmeshSet::N
    }
}

/// The quarter of a q file an entry's faces are in, from the high byte of `unk50`, which is 0xFF when it has none. The
/// game's files use 0xFF01 for most entries, and 0x0001 to 0x0301 for the quarters.
pub fn quarter_of(entry: &Navmesh, profile: &NavGameProfile) -> Option<u8> {
    let quarter = (entry.unk50 >> 8) as u8;
    (profile.has_quarters && quarter != 0xFF).then_some(quarter)
}

/// How an entry's rotation and scale turn its mesh into the frame its gate nodes are in: scale, then the rotation in radians
/// as Y * Z * X, then the position. `None` for an entry with neither, which only moves its mesh by its position. ER's few
/// rotations are below 1e-6 and count as none.
pub fn entry_placement(entry: &Navmesh) -> Option<Matrix4x4> {
    let r = entry.rotation;
    if r.length() < 1e-4 && entry.scale.distance(Vector3::ONE) < 1e-4 {
        return None;
    }
    let rotation = Quaternion::from_axis_angle(Vector3::UNIT_Y, r.y)
        * Quaternion::from_axis_angle(Vector3::UNIT_Z, r.z)
        * Quaternion::from_axis_angle(Vector3::UNIT_X, r.x);
    Some(
        Matrix4x4::from_scale(entry.scale)
            * Matrix4x4::from_quaternion(rotation)
            * Matrix4x4::from_translation(entry.position),
    )
}

/// Where an entry places its mesh in map space: [`entry_placement`], or its position alone.
pub fn entry_to_map(entry: &Navmesh) -> Matrix4x4 {
    entry_placement(entry).unwrap_or_else(|| Matrix4x4::from_translation(entry.position))
}

fn file_name(name_base: &str, entry: &Navmesh, profile: &NavGameProfile) -> String {
    match quarter_of(entry, profile) {
        Some(quarter) => quarter_name(name_base, entry.model_id, quarter),
        None => mesh_name(name_base, set_of(entry, profile), entry.model_id),
    }
}

/// The name of the file an entry's faces are in, from the entry alone. In ER the name base comes from the NameID's digits:
/// an open world _10 tile whose NameIDs carry DD = 00 names its files after the _00 tile. NR's NameIDs have no DD, so there
/// the binder's file names tell; without them, the map itself is the base.
pub fn file_name_from_entry<'a>(
    map_id: &str,
    entry: &Navmesh,
    profile: &NavGameProfile,
    file_names: impl Iterator<Item = &'a str> + Clone,
) -> String {
    let name_base = if !profile.name_id_names_tile_version {
        Some(detect_name_base(map_id, file_names))
    } else if profile::is_open_world(map_id) {
        // BBCCDD of the map the NameID was given for
        let digits = entry.name_id as u32 / 1_000 % 1_000_000;
        let other = format!("{}_{:02}_{:02}_{:02}", &map_id[..3], digits / 10_000, digits / 100 % 100, digits % 100);
        // Only another version of the same tile, never another tile
        (map_id.get(..9) == other.get(..9)).then_some(other)
    } else {
        None
    };
    file_name(name_base.as_deref().unwrap_or(map_id), entry, profile)
}

/// The entry of an entry's model in a set: the entry itself when it is in that set (a quarter stays a quarter), else its
/// mirror in the other half, or the first whole entry of that set with its ModelID when there is no mirror.
pub fn entry_in_set(navmeshes: &[Navmesh], entry: usize, set: NavmeshSet, profile: &NavGameProfile) -> Option<usize> {
    let own = navmeshes.get(entry)?;
    if set_of(own, profile) == set {
        return Some(entry);
    }
    let name_id = own.name_id as u32;
    let mirror = match set {
        NavmeshSet::N => profile.unmirror_of(name_id),
        NavmeshSet::O => profile.mirror_of(name_id),
    };
    let is_whole = quarter_of(own, profile).is_none();
    let is_mirror = |e: &Navmesh| is_whole && e.name_id as u32 == mirror && e.model_id == own.model_id;
    let is_of_set =
        |e: &Navmesh| e.model_id == own.model_id && set_of(e, profile) == set && quarter_of(e, profile).is_none();
    navmeshes.iter().position(is_mirror).or_else(|| navmeshes.iter().position(is_of_set))
}

/// The map UID of an NVA, which the NVC files repeat.
pub fn map_uid(nva: &Nva) -> Option<u32> {
    entries(&nva.entries11).first().map(|entry| entry.unk00 as u32)
}

/// The name of a navmesh file, e.g. n10_01_00_00_001000, for the map whose names the files carry.
pub fn mesh_name(name_base: &str, set: NavmeshSet, model_id: i32) -> String {
    let letter = match set {
        NavmeshSet::N => 'n',
        NavmeshSet::O => 'o',
    };
    format!("{letter}{}_{}", name_base.get(1..).unwrap_or_default(), six_digits(model_id))
}

/// The name of a quarter of a model's n mesh, e.g. q60_49_37_00_493700_2.
pub fn quarter_name(name_base: &str, model_id: i32, quarter: u8) -> String {
    format!("q{}_{}_{quarter}", name_base.get(1..).unwrap_or_default(), six_digits(model_id))
}

/// As .NET's `D6`, which doesn't count the sign.
fn six_digits(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{:06}", value.unsigned_abs())
}
