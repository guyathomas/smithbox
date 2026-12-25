//! What a movie shows at a frame (`MovieScene.cs`): the instances on the display list of the movie, and those of every sprite on
//! it at its own frame. A sprite shows the same frame wherever it is used.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use sb_gfx::{TagBody, TagCode, TWIPS_PER_PIXEL};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::movie::{Movie, ROOT};

/// Sprites in sprites are shown down to here.
const MAX_NESTING: usize = 32;
/// Sprites that show each other often enough would make a scene that no memory holds. The movies of the games have some thousand.
const MOST_NODES: usize = 200_000;

/// In the order of a row-vector `Matrix3x2`: x' = x * m[0] + y * m[2] + m[4], y' = x * m[1] + y * m[3] + m[5].
pub type Matrix = [f32; 6];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Which frames are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
pub struct MovieFrames {
    /// Of the movie.
    pub root: u32,
    /// Of sprites by their id. The others show their first one.
    pub sprites: BTreeMap<i32, u32>,
}

/// An instance on the display list. Its places are in pixels.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MovieNode")]
pub struct Node {
    /// The index of the instance that this one is in. That one comes before it.
    pub parent: Option<u32>,
    /// The placement that made the instance. Those from the outermost instance to this one say which one it is.
    pub origin: u32,
    /// The placement that says where it is at this frame.
    #[serde(skip)]
    #[ts(skip)]
    pub matrix_source: Option<u32>,
    /// The placement that says which colors it has.
    #[serde(skip)]
    #[ts(skip)]
    pub color_source: Option<u32>,
    /// The number of the sprite whose timeline has it.
    #[serde(skip)]
    #[ts(skip)]
    pub timeline: u32,
    pub depth: u16,
    pub character: i32,
    pub name: Option<String>,
    /// It is a mask for the depths up to this one.
    pub clip_depth: Option<u16>,
    pub hidden: bool,
    /// How many placements move it, over all frames.
    pub keyframes: u32,
    /// It or its placement has filters, which aren't drawn.
    pub filters: bool,
    /// In the instance that this one is in.
    pub local: Matrix,
    pub world: Matrix,
    /// A color is multiplied with this, and then the other is added, both from 0 to 1.
    pub mult: [f32; 4],
    pub add: [f32; 4],
    /// Left, top, right and bottom of what it shows, before `world`. Sprites have none.
    pub bounds: Option<[f32; 4]>,
    /// The same on the stage, with everything in it.
    pub world_bounds: Option<[f32; 4]>,
    /// Not hidden, a mask, transparent, or in one that is.
    pub drawn: bool,
    /// It or something in it shows something.
    pub shows: bool,
}

/// `a`, then `b`.
fn multiply(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// A direction from the stage into the space of a matrix. `None` for one that makes everything flat.
pub fn unproject([a, b, c, d, ..]: Matrix, (x, y): (f32, f32)) -> Option<(f32, f32)> {
    let determinant = a * d - c * b;
    if determinant.abs() < f32::from_bits(1) || determinant.is_nan() {
        return None;
    }
    let inverse = 1.0 / determinant;
    Some((x * (d * inverse) + y * (-c * inverse), x * (-b * inverse) + y * (a * inverse)))
}

fn corners([left, top, right, bottom]: [f32; 4], m: Matrix) -> [(f32, f32); 4] {
    let at = |x: f32, y: f32| (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]);
    [at(left, top), at(right, top), at(right, bottom), at(left, bottom)]
}

fn join(a: Option<[f32; 4]>, b: Option<[f32; 4]>) -> Option<[f32; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    }
}

/// What is at a depth of a timeline.
#[derive(Debug, Clone, Default)]
struct Slot {
    origin: u32,
    matrix: Option<u32>,
    color: Option<u32>,
    character: u16,
    name: Option<u32>,
    clip_depth: Option<u16>,
    hidden: bool,
}

/// The display list after the tags of the frames up to this one.
fn evaluate(movie: &Movie, timeline: u32, frame: u32) -> BTreeMap<u16, Slot> {
    let mut slots: BTreeMap<u16, Slot> = BTreeMap::new();
    let mut shown = 0;
    for &number in movie.timeline(timeline) {
        let tag = movie.tag(number);
        match &tag.body {
            TagBody::PlaceObject(place) => {
                let slot = slots.entry(place.depth);
                let is_there = matches!(slot, std::collections::btree_map::Entry::Occupied(_));
                let slot = slot.or_default();
                if !place.r#move || !is_there {
                    *slot = Slot { origin: number, ..Slot::default() };
                } else if place.character_id.is_some_and(|id| id != slot.character) {
                    // Another symbol at the same depth is another instance
                    slot.origin = number;
                }
                slot.character = place.character_id.unwrap_or(slot.character);
                if place.matrix.is_some() {
                    slot.matrix = Some(number);
                }
                if place.color_transform.is_some() {
                    slot.color = Some(number);
                }
                if place.name.is_some() {
                    slot.name = Some(number);
                }
                slot.clip_depth = place.clip_depth.or(slot.clip_depth);
                slot.hidden = place.visible.map_or(slot.hidden, |visible| visible == 0);
            }
            TagBody::RemoveObject2(remove) => {
                slots.remove(&remove.depth);
            }
            _ if tag.code == TagCode::SHOW_FRAME => {
                if shown == frame {
                    break;
                }
                shown += 1;
            }
            _ => {}
        }
    }
    slots
}

/// The placements of an instance from the one that makes it until it is removed or replaced. SWF has no tweens: what moves has a
/// placement for each frame.
#[derive(Debug, Default)]
pub struct Tracks {
    of: HashMap<u32, usize>,
    /// Only the placements with a matrix.
    keyframes: Vec<Vec<u32>>,
}

impl Tracks {
    pub fn new(movie: &Movie, timeline: u32) -> Self {
        let mut tracks = Self::default();
        // The track that a depth has now, and its character
        let mut open: HashMap<u16, (usize, u16)> = HashMap::new();
        for &number in movie.timeline(timeline) {
            match &movie.tag(number).body {
                TagBody::PlaceObject(place) => {
                    let known = open.get(&place.depth).copied();
                    let continued = known
                        .filter(|(_, character)| place.r#move && place.character_id.is_none_or(|id| id == *character));
                    let (track, _) = continued.unwrap_or_else(|| {
                        tracks.keyframes.push(Vec::new());
                        let character = known.map_or(0, |(_, character)| character);
                        let new = (tracks.keyframes.len() - 1, place.character_id.unwrap_or(character));
                        open.insert(place.depth, new);
                        new
                    });
                    tracks.of.insert(number, track);
                    if place.matrix.is_some() {
                        tracks.keyframes[track].push(number);
                    }
                }
                TagBody::RemoveObject2(remove) => {
                    open.remove(&remove.depth);
                }
                _ => {}
            }
        }
        tracks
    }

    /// The placements that move the instance with this one.
    pub fn keyframes(&self, placement: u32) -> &[u32] {
        self.of.get(&placement).map_or(&[], |track| &self.keyframes[*track])
    }
}

struct Builder<'a> {
    movie: &'a Movie,
    frames: &'a MovieFrames,
    nodes: Vec<Node>,
    tracks: HashMap<u32, Rc<Tracks>>,
    /// The sprites around what is built.
    around: HashSet<i32>,
}

/// The instances at these frames: back to front, and each one before those in it.
pub fn build(movie: &Movie, frames: &MovieFrames) -> Vec<Node> {
    let mut builder = Builder { movie, frames, nodes: Vec::new(), tracks: HashMap::new(), around: HashSet::new() };
    builder.timeline(ROOT, frames.root, None);
    builder.nodes
}

impl Builder<'_> {
    fn timeline(&mut self, timeline: u32, frame: u32, parent: Option<u32>) {
        let movie = self.movie;
        let tracks = self.tracks.entry(timeline).or_insert_with(|| Rc::new(Tracks::new(movie, timeline))).clone();
        for (depth, slot) in evaluate(movie, timeline, frame) {
            if self.nodes.len() >= MOST_NODES {
                return;
            }
            let node = self.node(timeline, parent, depth, &slot, &tracks);
            let (index, character) = (self.nodes.len(), node.character);
            self.nodes.push(node);
            let sprite = movie.character(character).filter(|(number, _)| movie.sprite(*number).is_some());
            if let Some((number, _)) = sprite {
                if self.around.len() < MAX_NESTING && self.around.insert(character) {
                    let frame = self.frames.sprites.get(&character).copied().unwrap_or_default();
                    self.timeline(number, frame, Some(index as u32));
                    self.around.remove(&character);
                }
            }
            // What is in it is complete now
            let node = &self.nodes[index];
            if let Some(parent) = parent {
                let (bounds, shows) = (node.world_bounds, node.shows);
                let parent = &mut self.nodes[parent as usize];
                parent.world_bounds = join(parent.world_bounds, bounds);
                parent.shows |= shows;
            }
        }
    }

    fn node(&self, timeline: u32, parent: Option<u32>, depth: u16, slot: &Slot, tracks: &Tracks) -> Node {
        let movie = self.movie;
        let place = |number: u32| match &movie.tag(number).body {
            TagBody::PlaceObject(place) => &**place,
            _ => unreachable!("only placements are in slots"),
        };
        let has_filters = |number: u32| place(number).filters.as_ref().is_some_and(|filters| !filters.is_empty());
        let parent_node = parent.map(|parent| &self.nodes[parent as usize]);

        let local = slot.matrix.and_then(|number| place(number).matrix).map_or(IDENTITY, |m| m.to_matrix3x2());
        let color = slot.color.and_then(|number| place(number).color_transform);
        let mut mult = color.filter(|color| color.has_mult).map_or([1.0; 4], |color| {
            [color.red_mult, color.green_mult, color.blue_mult, color.alpha_mult].map(|value| value as f32 / 256.0)
        });
        let mut add = color.filter(|color| color.has_add).map_or([0.0; 4], |color| {
            [color.red_add, color.green_add, color.blue_add, color.alpha_add].map(|value| value as f32 / 255.0)
        });
        if let Some(parent) = parent_node {
            // Its own first, then that of what it is in
            for channel in 0..4 {
                mult[channel] *= parent.mult[channel];
                add[channel] = add[channel] * parent.mult[channel] + parent.add[channel];
            }
        }

        let character = i32::from(slot.character);
        let world = parent_node.map_or(local, |parent| multiply(local, parent.world));
        let is_mask = slot.clip_depth.is_some();
        let bounds = movie.character(character).and_then(|(_, tag)| bounds_of(&tag.body));
        let is_drawn = parent_node.is_none_or(|parent| parent.drawn) && !slot.hidden && !is_mask;
        let world_bounds = bounds
            .filter(|_| !is_mask)
            .and_then(|bounds| corners(bounds, world).into_iter().map(|(x, y)| Some([x, y, x, y])).fold(None, join));
        Node {
            parent,
            origin: slot.origin,
            matrix_source: slot.matrix,
            color_source: slot.color,
            timeline,
            depth,
            character,
            name: slot.name.and_then(|number| place(number).name.clone()),
            clip_depth: slot.clip_depth,
            hidden: slot.hidden,
            keyframes: tracks.keyframes(slot.origin).len() as u32,
            filters: slot.matrix.is_some_and(has_filters) || has_filters(slot.origin),
            local,
            world,
            mult,
            add,
            bounds,
            world_bounds,
            drawn: is_drawn && mult[3] + add[3] > 0.001,
            shows: bounds.is_some() && !is_mask,
        }
    }
}

fn bounds_of(body: &TagBody) -> Option<[f32; 4]> {
    let pixels = |rect: &sb_gfx::Rect| {
        [rect.x_min, rect.y_min, rect.x_max, rect.y_max].map(|twips| twips as f32 / TWIPS_PER_PIXEL)
    };
    match body {
        TagBody::DefineExternalImage2(image) => {
            Some([0.0, 0.0, f32::from(image.target_width), f32::from(image.target_height)])
        }
        TagBody::DefineShape(shape) => Some(pixels(&shape.bounds)),
        TagBody::DefineEditText(text) => Some(pixels(&text.bounds)),
        _ => None,
    }
}

/// The instance that these placements lead to, from the outermost one. `None` when it isn't there at this frame.
pub fn find<'a>(nodes: &'a [Node], path: &[u32]) -> Option<&'a Node> {
    let mut found = None;
    for origin in path {
        let is_it = |node: &Node| node.parent == found && node.origin == *origin;
        found = Some(nodes.iter().position(is_it)? as u32);
    }
    found.map(|index| &nodes[index as usize])
}

/// The names of the instances from the outermost one, as the game finds one. Those without a name have their depth.
pub fn name_path(nodes: &[Node], node: &Node) -> String {
    let mut parts = Vec::new();
    let mut next = Some(node);
    while let Some(node) = next {
        let name = node.name.as_ref().filter(|name| !name.is_empty());
        parts.push(name.cloned().unwrap_or_else(|| format!("[{}]", node.depth)));
        next = node.parent.map(|parent| &nodes[parent as usize]);
    }
    parts.reverse();
    parts.join("/")
}
