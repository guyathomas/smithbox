//! A starter cut: another cut with nothing but the player, the one camera, and what they are under. It plays at once, while
//! an empty cut can hold neither actors nor cameras, because these need Havok files.
//!
//! The Havok files are whole. The clips of the other actors are still in them, but nothing uses them.

use std::collections::HashSet;
use std::sync::Arc;

use super::content::{Content, Cut, Link, Resource, Timeline};
use super::cuts::CutClip;
use super::paths::cut_folder;
use super::resource_types::{ANIMATION, CAMERA, MODEL, OFFSET};

const PLAYER: &str = "c0000_0000";

/// A cut that a starter can be made of.
#[derive(Debug, Clone, PartialEq)]
pub struct StarterSource {
    pub cutscene: String,
    pub cut: String,
    pub duration: i32,
    pub framerate: f32,
    /// How many actors it has beside the player.
    pub other_actors: usize,
}

pub fn is_player(resource: &Resource) -> bool {
    resource.kind() == MODEL && resource.data.name.eq_ignore_ascii_case(PLAYER)
}

/// The player and the camera of the events, when there is just one of each.
fn stars(shown: &[&Arc<Resource>]) -> Option<[u32; 2]> {
    let only = |is_it: &dyn Fn(&Resource) -> bool| {
        let mut found = shown.iter().filter(|resource| is_it(resource));
        found.next().filter(|_| found.next().is_none()).map(|resource| resource.id)
    };
    Some([only(&is_player)?, only(&|resource| resource.kind() == CAMERA)?])
}

/// The resources that a cut has events of.
fn shown<'a>(resources: &'a [Arc<Resource>], cut: &Cut) -> Vec<&'a Arc<Resource>> {
    let ids: HashSet<_> = cut.events().filter_map(|event| event.resource.id()).collect();
    resources.iter().filter(|resource| ids.contains(&resource.id)).collect()
}

/// The number of actors beside the player when a cut can be a starter: it shows the player and one camera, which are both
/// moved by an animation.
pub fn describe(content: &Content, cut: &Cut) -> Option<usize> {
    let shown = shown(&content.resources, cut);
    let is_moved = |id: u32| {
        let above = content.chain(Link::To(id));
        above.iter().skip(1).any(|resource| resource.kind() == ANIMATION)
    };
    if !stars(&shown)?.into_iter().all(is_moved) {
        return None;
    }
    Some(shown.iter().filter(|resource| resource.kind() == MODEL).count() - 1)
}

/// The cuts of a cutscene that can be starters.
pub fn sources<'a>(cutscene: &'a str, content: &'a Content) -> impl Iterator<Item = StarterSource> + 'a {
    content.cuts.iter().filter_map(move |cut| {
        Some(StarterSource {
            cutscene: cutscene.to_owned(),
            cut: cut.name.clone(),
            duration: cut.duration,
            framerate: content.framerate(),
            other_actors: describe(content, cut)?,
        })
    })
}

/// The ones with the fewest other actors first, then the shortest.
pub fn sort_sources(sources: &mut [StarterSource]) {
    let key = |source: &StarterSource| {
        let names = [&source.cutscene, &source.cut].map(|name| name.to_ascii_uppercase());
        (source.other_actors, source.duration, names)
    };
    sources.sort_by_cached_key(key);
}

/// Makes a starter of a copied cut. `None` when it hasn't the player and just one camera.
pub fn strip(clip: &CutClip) -> Option<CutClip> {
    let stars = stars(&shown(&clip.resources, &clip.cut))?;
    let resource = |id: u32| clip.resources.iter().find(|resource| resource.id == id);
    let mut kept = HashSet::new();
    for star in stars {
        let mut next = Some(star);
        while let Some(resource) = next.and_then(resource).filter(|resource| kept.insert(resource.id)) {
            next = resource.parent.id();
        }
    }
    let is_kept = |link: Link, kept: &HashSet<u32>| link.id().is_some_and(|id| kept.contains(&id));

    let mut kept_timelines = HashSet::new();
    for timeline in &clip.cut.timelines {
        if timeline.events.iter().any(|event| is_kept(event.resource, &kept)) {
            let mut next = Some(timeline);
            while let Some(timeline) = next.filter(|timeline| kept_timelines.insert(timeline.id)) {
                next = clip.cut.parent_of(timeline);
            }
        }
    }
    // Only the timelines tell which `offset.sib` an animation has
    for timeline in clip.cut.timelines.iter().filter(|timeline| kept_timelines.contains(&timeline.id)) {
        let resources = timeline.events.iter().filter_map(|event| resource(event.resource.id()?));
        kept.extend(resources.filter(|resource| resource.kind() == OFFSET).map(|resource| resource.id));
    }

    let timelines =
        clip.cut.timelines.iter().filter(|timeline| kept_timelines.contains(&timeline.id)).map(|timeline| {
            Arc::new(Timeline {
                id: timeline.id,
                parent: timeline.parent.id().map_or(Link::NONE, Link::To),
                parameters: timeline.parameters.clone(),
                events: timeline.events.iter().filter(|event| is_kept(event.resource, &kept)).cloned().collect(),
            })
        });
    let cut = Arc::new(Cut { timelines: timelines.collect(), ..Cut::clone(&clip.cut) });
    let resources: Vec<_> = clip.resources.iter().filter(|resource| kept.contains(&resource.id)).cloned().collect();
    let animations = resources.iter().filter(|resource| resource.kind() == ANIMATION);
    let folders: HashSet<_> = animations.filter_map(|resource| cut_folder(resource.data.path.as_deref()?)).collect();
    let mut stripped = CutClip { cut, resources, ..clip.clone() };
    stripped.folders.retain(|folder, _| folders.contains(folder));
    Some(stripped)
}
