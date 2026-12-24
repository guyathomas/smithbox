//! Adding, renaming, deleting, copying and pasting cuts.
//!
//! A cut is named `cut0010`, and its Havok files are in a folder of that name, which its animation resources name too. The
//! actors, cameras, offsets and animations of a cut, and all that is under them, are its own. Its other resources, such as
//! effects and sounds, may be shared with other cuts.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{DocId, Result};

use super::camera::CameraKeys;
use super::content::{is_in_folder, Content, Cut, Event, HavokFile, Link, NewId, Resource, Timeline};
use super::events::gone;
use super::paths::{cut_folder, cut_number, replace_folder};
use super::resource_types::{self, ANIMATION};

pub const NO_CHANGE: &str = "CUTSCENE_File_No_Change";

/// Why a cut can't have this name. [`NO_CHANGE`] when it is that of the cut to rename.
pub fn name_refusal(content: &Content, name: &str, renaming: Option<u32>) -> Option<&'static str> {
    let old = renaming.and_then(|cut| content.cut(cut)).map(|cut| &*cut.name);
    if old == Some(name) {
        return Some(NO_CHANGE);
    }
    if cut_number(name).is_none() {
        return Some("CUTSCENE_Cut_Name_Shape");
    }
    let is_taken = |cut: &Arc<Cut>| Some(cut.id) != renaming && cut.name.eq_ignore_ascii_case(name);
    // The folder can be that of a cut with another name
    let has_folder = content.has_folder(name) && !old.is_some_and(|old| old.eq_ignore_ascii_case(name));
    (has_folder || content.cuts.iter().any(is_taken)).then_some("CUTSCENE_Cut_Name_Taken")
}

/// A free name for a cut after the one at a place, or for the first one. It is between those of its neighbours if possible.
pub fn suggest_name(content: &Content, after: Option<usize>) -> String {
    let number = |place: usize| content.cuts.get(place).and_then(|cut| cut_number(&cut.name));
    let previous = after.and_then(number).unwrap_or(0);
    let next = number(after.map_or(0, |place| place + 1));
    let is_free = |number: &i32| *number < 10000 && name_refusal(content, &cut_name(*number), None).is_none();
    let between = [10, 5, 1].map(|step| (previous / step + 1) * step);
    let mut between = between.into_iter().filter(|number| next.is_none_or(|next| *number < next));
    let free = between.find(is_free).or_else(|| (10..10000).step_by(10).find(is_free));
    cut_name(free.unwrap_or(0))
}

fn cut_name(number: i32) -> String {
    format!("cut{number:04}")
}

/// Why a cut can't be deleted: a cutscene keeps one.
pub fn delete_refusal(content: &Content) -> Option<&'static str> {
    (content.cuts.len() < 2).then_some("CUTSCENE_Cut_Delete_Last_Refused")
}

/// The folders of the Havok files of some resources, in lower case.
fn folders<'a>(content: &'a Content, resources: &'a HashSet<u32>) -> impl Iterator<Item = String> + 'a {
    let animations =
        content.resources.iter().filter(|resource| resource.kind() == ANIMATION && resources.contains(&resource.id));
    animations.filter_map(|resource| cut_folder(resource.data.path.as_deref()?))
}

/// The resources that all cuts but one use.
fn used_by_others(content: &Content, cut: u32) -> HashSet<u32> {
    content.cuts.iter().filter(|other| other.id != cut).flat_map(|cut| content.used_resources(cut)).collect()
}

/// Puts in an empty cut of five seconds. The answer is its id.
pub fn add_cut(content: &mut Content, place: usize, name: &str, new_id: NewId) -> u32 {
    let duration = (content.framerate() * 5.0) as i32;
    let cut = Cut { id: new_id(), name: name.to_owned(), unk44: 0, duration, timelines: Vec::new() };
    let id = cut.id;
    content.cuts.insert(place.min(content.cuts.len()), Arc::new(cut));
    id
}

/// Renames a cut with its folder. The folder keeps its name when another cut uses it too.
pub fn rename_cut(content: &mut Content, cut: u32, name: &str) -> Result<()> {
    let source = content.cut(cut).ok_or_else(gone)?.clone();
    let old = &source.name;
    let others = used_by_others(content, cut);
    let used = content.used_resources(&source);
    let is_own = |resource: &&Arc<Resource>| {
        let folder = || cut_folder(resource.data.path.as_deref()?);
        resource.kind() == ANIMATION
            && used.contains(&resource.id)
            && folder().is_some_and(|folder| folder.eq_ignore_ascii_case(old))
    };
    let own: Vec<_> = content.resources.iter().filter(is_own).map(|resource| resource.id).collect();
    let moves = match own.is_empty() {
        false => !own.iter().any(|id| others.contains(id)),
        true => content.has_folder(old) && !folders(content, &others).any(|folder| folder.eq_ignore_ascii_case(old)),
    };
    if moves {
        for id in own {
            let resource = content.resource_mut(id).ok_or_else(gone)?;
            resource.data.path = resource.data.path.as_deref().map(|path| replace_folder(path, old, name));
        }
        let folder = CutFolder::of(content, old);
        remove_folder(content, old);
        folder.put(content, name);
    }
    content.cut_mut(cut).ok_or_else(gone)?.name = name.to_owned();
    Ok(())
}

/// Takes out a cut with the resources and the Havok files that no other cut uses.
pub fn delete_cut(content: &mut Content, cut: u32) -> Result<()> {
    let source = content.cut(cut).ok_or_else(gone)?.clone();
    let others = used_by_others(content, cut);
    let mut unused: HashSet<_> = content.used_resources(&source).difference(&others).copied().collect();
    keep_parents(content, &mut unused);

    let kept: HashSet<_> = folders(content, &others).collect();
    let mut gone_folders: Vec<_> = folders(content, &unused).collect();
    gone_folders.push(source.name.to_ascii_lowercase());
    for folder in gone_folders.iter().filter(|folder| !kept.contains(*folder)) {
        remove_folder(content, folder);
    }
    content.cuts.retain(|other| other.id != cut);
    remove_resources(content, &unused);
    Ok(())
}

/// Leaves out what a resource that stays is under.
pub(super) fn keep_parents(content: &Content, unused: &mut HashSet<u32>) {
    loop {
        let kept = content.resources.iter().filter(|resource| !unused.contains(&resource.id));
        let parents: HashSet<_> = kept.filter_map(|resource| resource.parent.id()).collect();
        let count = unused.len();
        unused.retain(|resource| !parents.contains(resource));
        if unused.len() == count {
            return;
        }
    }
}

/// Takes out resources that nothing points at any more.
pub(super) fn remove_resources(content: &mut Content, unused: &HashSet<u32>) {
    content.resources.retain(|resource| !unused.contains(&resource.id));
    // The others come to other places, so that an index that nothing had could become that of one
    if !unused.is_empty() {
        for resource in &mut content.resources {
            if matches!(resource.parent, Link::Index(index) if index != -1) {
                Arc::make_mut(resource).parent = Link::NONE;
            }
        }
    }
}

fn remove_folder(content: &mut Content, folder: &str) {
    if content.has_folder(folder) {
        Arc::make_mut(&mut content.havok).retain(|key, _| !is_in_folder(key, folder));
    }
    let has_cameras = content.cameras.in_folder(folder).next().is_some();
    if has_cameras || content.cameras.baked.iter().any(|id| is_in_folder(id, folder)) {
        let cameras = Arc::make_mut(&mut content.cameras);
        let gone: Vec<_> = cameras.in_folder(folder).map(|(id, _)| id.to_owned()).collect();
        for id in gone {
            cameras.set(&id, None);
        }
        cameras.baked.retain(|id| !is_in_folder(id, folder));
    }
}

/// The Havok files of a folder and the keys of the cameras in them, by their names in the folder.
#[derive(Debug, Clone, Default)]
pub struct CutFolder {
    files: Vec<(String, HavokFile)>,
    keys: Vec<(String, Arc<CameraKeys>)>,
    baked: Vec<String>,
}

impl CutFolder {
    fn of(content: &Content, folder: &str) -> Self {
        let name = |key: &str| key[folder.len() + 1..].to_owned();
        let files = content.havok.iter().filter(|(key, _)| is_in_folder(key, folder));
        let baked = content.cameras.baked.iter().filter(|id| is_in_folder(id, folder));
        Self {
            files: files.map(|(key, file)| (name(key), file.clone())).collect(),
            keys: content.cameras.in_folder(folder).map(|(id, keys)| (name(id), keys.clone())).collect(),
            baked: baked.map(|id| name(id)).collect(),
        }
    }

    fn put(&self, content: &mut Content, folder: &str) {
        let folder = folder.to_ascii_lowercase();
        let files = Arc::make_mut(&mut content.havok);
        for (name, file) in &self.files {
            files.insert(format!("{folder}/{name}"), HavokFile { has_own_base: true, ..file.clone() });
        }
        if !self.keys.is_empty() || !self.baked.is_empty() {
            let cameras = Arc::make_mut(&mut content.cameras);
            for (name, keys) in &self.keys {
                cameras.set(&format!("{folder}/{name}"), Some(keys.clone()));
            }
            cameras.baked.extend(self.baked.iter().map(|name| format!("{folder}/{name}")));
        }
    }
}

/// A copied cut with all it needs in any cutscene.
#[derive(Debug, Clone)]
pub struct CutClip {
    /// The cutscene it is of. In that one it goes on sharing resources with other cuts.
    pub source: DocId,
    pub source_name: String,
    pub framerate: f32,
    pub cut: Arc<Cut>,
    /// What its events use, in the order of the file.
    pub resources: Vec<Arc<Resource>>,
    /// By the names of the folders.
    pub folders: IndexMap<String, CutFolder>,
}

/// Copies a cut as it is now.
pub fn copy_cut(content: &Content, source: DocId, source_name: &str, cut: u32) -> Result<CutClip> {
    let cut = content.cut(cut).ok_or_else(gone)?.clone();
    let used = content.used_resources(&cut);
    Ok(CutClip {
        source,
        source_name: source_name.to_owned(),
        framerate: content.header.framerate,
        resources: content.resources.iter().filter(|resource| used.contains(&resource.id)).cloned().collect(),
        folders: folders(content, &used).map(|folder| (folder.clone(), CutFolder::of(content, &folder))).collect(),
        cut,
    })
}

/// Pastes a copied cut under a new name, which is also that of its folder. The answer is its id.
///
/// `target` and `target_name` are of the cutscene it goes into.
pub fn paste_cut(
    content: &mut Content,
    (target, target_name): (DocId, &str),
    place: usize,
    name: &str,
    clip: &CutClip,
    new_id: NewId,
) -> u32 {
    // Of the resources that aren't there or are the copied cut's own
    let mut new_ids: HashMap<u32, u32> = HashMap::new();
    let mut added = Vec::new();
    for resource in &clip.resources {
        let is_shared = target == clip.source && content.resource(resource.id).is_some() && {
            let chain = content.chain(Link::To(resource.id));
            !chain.iter().any(|resource| resource_types::is_per_cut(resource.kind()))
        };
        if !is_shared {
            new_ids.insert(resource.id, new_id());
            added.push(resource);
        }
    }
    let is_here = |id: u32| clip.resources.iter().any(|resource| resource.id == id);
    let link = |old: Link| match old {
        Link::To(id) if is_here(id) => Link::To(new_ids.get(&id).copied().unwrap_or(id)),
        _ => Link::NONE,
    };
    let added = added.into_iter().map(|resource| {
        let mut data = resource.data.clone();
        data.path = data.path.map(|path| {
            let folder = cut_folder(&path).filter(|_| resource.kind() == ANIMATION);
            let path = folder.map(|folder| replace_folder(&path, &folder, name)).unwrap_or(path);
            replace_folder(&path, &clip.source_name, target_name)
        });
        Arc::new(Resource { id: new_ids[&resource.id], parent: link(resource.parent), data })
    });
    let added: Vec<_> = added.collect();

    let mut number = content.next_event_number();
    let timeline_ids: HashMap<_, _> = clip.cut.timelines.iter().map(|timeline| (timeline.id, new_id())).collect();
    let mut timelines = Vec::with_capacity(clip.cut.timelines.len());
    for timeline in &clip.cut.timelines {
        let events = timeline.events.iter().map(|event| {
            let mut data = event.data.clone();
            data.id = number;
            number = number.saturating_add(1);
            Arc::new(Event { id: new_id(), resource: link(event.resource), data })
        });
        let events = events.collect();
        let parent = match timeline.parent {
            Link::To(id) => timeline_ids.get(&id).map_or(Link::NONE, |id| Link::To(*id)),
            none => none,
        };
        let parameters = timeline.parameters.clone();
        timelines.push(Arc::new(Timeline { id: timeline_ids[&timeline.id], parent, parameters, events }));
    }
    let cut = Cut { id: new_id(), name: name.to_owned(), timelines, ..Cut::clone(&clip.cut) };
    let id = cut.id;
    content.resources.extend(added);
    content.cuts.insert(place.min(content.cuts.len()), Arc::new(cut));
    for folder in clip.folders.values() {
        folder.put(content, name);
    }
    id
}
