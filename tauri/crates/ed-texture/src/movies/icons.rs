//! The pages of item icons in a movie (`ItemIconPages.cs`): sprites with a thousand frames, on whose frame f is the icon
//! page * 1000 + f. An icon that a movie doesn't have is put on its frame, and the one after it shows what it showed before.

use std::collections::{BTreeMap, HashSet};

use sb_gfx::{DefineExternalImage2, PlaceObject, RemoveObject2, Tag, TagBody, TagCode};

use super::edit::MovieChange;
use super::movie::{Movie, ROOT};

pub const PREFIX: &str = "MENU_ItemIcon_";
pub const PAGE_SIZE: i32 = 1000;

/// The name of an icon's cell, without an extension.
pub fn icon_name(id: i32) -> String {
    format!("{PREFIX}{id:05}")
}

fn file_name(id: i32) -> String {
    format!("{}.tga", icon_name(id))
}

/// The number of an icon by the name of its image or cell, and whether that is only a placeholder for its page.
pub fn parse(name: &str) -> Option<(i32, bool)> {
    let start = name.get(..PREFIX.len()).filter(|start| start.eq_ignore_ascii_case(PREFIX))?;
    let (rest, extension) = name[start.len()..].split_once('.')?;
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    if extension.is_empty() || !extension.chars().all(is_word) {
        return None;
    }
    let number = rest.strip_suffix(['d', 'D']);
    let is_placeholder = number.is_some();
    let number = number.unwrap_or(rest);
    let is_number = !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit());
    Some((number.parse().ok().filter(|_| is_number)?, is_placeholder))
}

/// A sprite with the icons of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// The number of its tag.
    pub sprite: u32,
    pub page: i32,
}

fn icon(movie: &Movie, character: u16) -> Option<(i32, bool)> {
    match &movie.character(character.into())?.1.body {
        TagBody::DefineExternalImage2(image) => parse(&image.file_name),
        _ => None,
    }
}

/// The pages of a movie: sprites of a thousand frames that don't change what is placed, and whose icons are all of one page.
pub fn pages(movie: &Movie) -> Vec<Page> {
    let page = |sprite: &u32| {
        if i32::from(movie.sprite(*sprite)?.frame_count) != PAGE_SIZE {
            return None;
        }
        let (mut frame, mut page) = (0, None);
        for number in movie.timeline(*sprite) {
            let tag = movie.tag(*number);
            let place = match &tag.body {
                _ if tag.code == TagCode::SHOW_FRAME => {
                    frame += 1;
                    continue;
                }
                _ if tag.code == TagCode::REMOVE_OBJECT => return None,
                TagBody::PlaceObject(place) if place.r#move => return None,
                TagBody::PlaceObject(place) => place,
                _ => continue,
            };
            let Some((icon, is_placeholder)) = place.character_id.and_then(|id| icon(movie, id)) else { continue };
            // An icon on another frame says nothing about the page
            if icon % PAGE_SIZE != if is_placeholder { 0 } else { frame } {
                continue;
            }
            if *page.get_or_insert(icon / PAGE_SIZE) != icon / PAGE_SIZE {
                return None;
            }
        }
        Some(Page { sprite: *sprite, page: page.filter(|_| frame >= PAGE_SIZE)? })
    };
    movie.timeline(ROOT).iter().filter_map(page).collect()
}

/// The placement at each depth.
type State = BTreeMap<u16, u32>;

/// What a sprite shows on the frame before one, on it and on the next, and which of its tags are those of the last two.
struct Frames {
    before: State,
    state: State,
    tags: std::ops::Range<usize>,
    next: Option<(State, std::ops::Range<usize>)>,
}

impl Frames {
    /// `None` when the sprite has no such frame.
    fn new(movie: &Movie, sprite: u32, frame: usize) -> Option<Self> {
        let (mut state, mut start, mut shown) = (State::new(), 0, 0);
        let mut before = State::new();
        let mut found: Option<Self> = None;
        for (index, number) in movie.timeline(sprite).iter().enumerate() {
            let tag = movie.tag(*number);
            match &tag.body {
                TagBody::RemoveObject2(remove) => {
                    state.remove(&remove.depth);
                }
                TagBody::PlaceObject(place) if !place.r#move => {
                    state.insert(place.depth, *number);
                }
                _ if tag.code == TagCode::SHOW_FRAME => {
                    if let Some(mut found) = found {
                        found.next = Some((state, start..index));
                        return Some(found);
                    }
                    if shown + 1 == frame {
                        before.clone_from(&state);
                    }
                    if shown == frame {
                        let before = std::mem::take(&mut before);
                        found = Some(Self { before, state: state.clone(), tags: start..index, next: None });
                    }
                    shown += 1;
                    start = index + 1;
                }
                _ => {}
            }
        }
        found
    }
}

fn place(movie: &Movie, number: u32) -> Option<&PlaceObject> {
    match &movie.tag(number).body {
        TagBody::PlaceObject(place) => Some(place),
        _ => None,
    }
}

/// Whether the movie has the page of an icon, and whether all of them show it.
pub fn describe(movie: &Movie, pages: &[Page], id: i32) -> (bool, bool) {
    let mut pages = pages.iter().filter(|page| page.page == id / PAGE_SIZE).peekable();
    let has_page = pages.peek().is_some();
    let file = file_name(id);
    let is_it = |number: &u32| {
        let character = place(movie, *number).and_then(|place| place.character_id);
        let character = character.and_then(|character| movie.character(character.into()));
        character.is_some_and(|(_, tag)| {
            matches!(&tag.body, TagBody::DefineExternalImage2(image) if image.file_name.eq_ignore_ascii_case(&file))
        })
    };
    let shows = |page: &Page| {
        let frames = Frames::new(movie, page.sprite, (id % PAGE_SIZE) as usize);
        frames.is_some_and(|frames| frames.state.values().any(is_it))
    };
    (has_page, has_page && pages.all(shows))
}

/// Tags that a movie gets, with the numbers they will have.
struct NewTags<'a> {
    movie: &'a Movie,
    tags: Vec<Tag>,
}

impl NewTags<'_> {
    fn add(&mut self, tag: Tag) -> u32 {
        self.tags.push(tag);
        self.movie.next_number() + self.tags.len() as u32 - 1
    }
}

/// Shows an icon in every page of the movie for it. `None` when the movie shows it already. The error is for the user.
pub fn inject(movie: &Movie, id: i32) -> Result<Option<MovieChange>, String> {
    let (page, frame) = (id / PAGE_SIZE, (id % PAGE_SIZE) as usize);
    let pages: Vec<_> = pages(movie).into_iter().filter(|found| found.page == page).collect();
    if pages.is_empty() {
        return Err(format!("no page {page}"));
    }

    let file = file_name(id);
    let image_of = |id: i32| match &movie.character(id)?.1.body {
        TagBody::DefineExternalImage2(image) => Some(&**image),
        _ => None,
    };
    let mut images = movie.characters().filter_map(|(id, _)| Some((id, image_of(id)?)));
    let mut image = images.find(|(_, image)| image.file_name.eq_ignore_ascii_case(&file)).map(|(id, _)| id);
    let mut new = NewTags { movie, tags: Vec::new() };
    let mut added = None;
    let mut timelines = Vec::new();
    for found in &pages {
        let frames =
            Frames::new(movie, found.sprite, frame).ok_or_else(|| format!("page {page} has no frame {frame}"))?;
        let has_icon = |number: &u32| {
            place(movie, *number).and_then(|place| place.character_id).is_some_and(|id| icon(movie, id).is_some())
        };
        // Some frames have a background below the icon. One without an icon gets it where the others have theirs
        let tags = movie.timeline(found.sprite);
        let current =
            frames.state.values().find(|number| has_icon(number)).or(tags.iter().find(|number| has_icon(number)));
        let current = *current.ok_or_else(|| format!("page {page} has no icon placement"))?;
        let like = place(movie, current).ok_or("no icon placement")?;
        let (depth, character) = (like.depth, like.character_id.map_or(-1, i32::from));
        if image == Some(character) {
            continue;
        }
        let icon = match image {
            Some(image) => image,
            None => {
                let (number, template) = movie.character(character).ok_or("no image to copy")?;
                debug_assert!(movie.find(number).is_some());
                let old = image_of(character).ok_or("no image to copy")?;
                let next = next_character(movie);
                let next = u16::try_from(next).map_err(|_| "no free character id")?;
                let body = DefineExternalImage2 {
                    id: next.into(),
                    export_name: icon_name(id),
                    file_name: file.clone(),
                    extra: Vec::new(),
                    ..old.clone()
                };
                let tag = Tag { body: TagBody::DefineExternalImage2(Box::new(body)), ..template.clone() };
                added = Some(new.add(tag));
                *image.insert(next.into())
            }
        };

        let mut placed = movie.tag(current).clone();
        if let TagBody::PlaceObject(place) = &mut placed.body {
            place.character_id = u16::try_from(icon).ok();
        }
        let is_remove = |number: &&u32| matches!(movie.tag(**number).body, TagBody::RemoveObject2(_));
        let remove = Tag {
            code: TagCode::REMOVE_OBJECT2,
            long_header: tags.iter().find(is_remove).is_some_and(|number| movie.tag(*number).long_header),
            body: TagBody::RemoveObject2(RemoveObject2 { depth }),
        };
        let mut tags = tags.to_vec();
        // The next frame first, so that the places of this one's tags stay right
        if let Some((state, range)) = &frames.next {
            let to = state.get(&depth).copied();
            rewrite(&mut new, &mut tags, range, &remove, Some(&placed), to.map(To::Kept));
        }
        let before = frames.before.get(&depth).map(|number| movie.tag(*number));
        rewrite(&mut new, &mut tags, &frames.tags, &remove, before, Some(To::New(&placed)));
        timelines.push((found.sprite, tags));
    }
    if timelines.is_empty() {
        return Ok(None);
    }
    if let Some(added) = added {
        // Before the first page that places it
        let mut root = movie.timeline(ROOT).to_vec();
        let sprites: HashSet<_> = pages.iter().map(|page| page.sprite).collect();
        let at = root.iter().position(|number| sprites.contains(number)).unwrap_or(root.len());
        root.insert(at, added);
        timelines.push((ROOT, root));
    }
    Ok(Some(MovieChange::Timelines { timelines, first: movie.next_number(), new: new.tags }))
}

/// What a depth shall have on a frame.
enum To<'a> {
    New(&'a Tag),
    /// A placement of the sprite.
    Kept(u32),
}

/// Replaces what a frame does at a depth, so that the depth goes from what the frame before showed to something else. The new
/// tags come where the old ones were, or else at the end of the frame.
fn rewrite(
    new: &mut NewTags,
    tags: &mut Vec<u32>,
    range: &std::ops::Range<usize>,
    remove: &Tag,
    from: Option<&Tag>,
    to: Option<To>,
) {
    let TagBody::RemoveObject2(RemoveObject2 { depth }) = remove.body else { return };
    let movie = new.movie;
    let (mut at, mut removed) = (range.end, Vec::new());
    for index in range.clone().rev() {
        let is_there = match &movie.tag(tags[index]).body {
            TagBody::PlaceObject(place) => place.depth == depth,
            TagBody::RemoveObject2(remove) => remove.depth == depth,
            _ => false,
        };
        if is_there {
            removed.push(tags.remove(index));
            at = index;
        }
    }

    let body = to.as_ref().map(|to| match to {
        To::New(tag) => &tag.body,
        To::Kept(number) => &movie.tag(*number).body,
    });
    if body.is_some() && body == from.map(|from| &from.body) {
        return;
    }
    let mut ops = Vec::new();
    if from.is_some() {
        ops.push(new.add(remove.clone()));
    }
    ops.extend(to.map(|to| match to {
        To::New(tag) => new.add(tag.clone()),
        To::Kept(number) if removed.contains(&number) => number,
        // One from an earlier frame is there as well
        To::Kept(number) => new.add(movie.tag(number).clone()),
    }));
    tags.splice(at..at, ops);
}

/// One more than every id of a character that the movie uses: defined, placed, imported, or with a class.
fn next_character(movie: &Movie) -> i32 {
    let id_at = |data: &[u8], at: usize| data.get(at..at + 2).map(|id| i32::from(u16::from_le_bytes([id[0], id[1]])));
    // A list of ids, each with a name after it
    let largest = |data: &[u8], mut at: usize| {
        let (count, mut largest) = (id_at(data, at).unwrap_or_default(), 0);
        at += 2;
        for _ in 0..count {
            let Some(id) = id_at(data, at) else { break };
            largest = largest.max(id);
            let Some(end) = data[at + 2..].iter().position(|byte| *byte == 0) else { break };
            at += end + 3;
        }
        largest
    };
    let id = |number: u32| {
        let tag = movie.tag(number);
        let defined = tag.defined_character_id().unwrap_or_default();
        let used = match &tag.body {
            TagBody::PlaceObject(place) => place.character_id.map_or(0, i32::from),
            TagBody::Raw(data) if tag.code == TagCode::SYMBOL_CLASS => largest(data, 0),
            TagBody::Raw(data) if tag.code == TagCode::IMPORT_ASSETS2 => {
                // After the address of the other movie and two more bytes
                data.iter().position(|byte| *byte == 0).map_or(0, |end| largest(data, end + 3))
            }
            _ => 0,
        };
        defined.max(used)
    };
    movie.all_tags().into_iter().map(id).max().unwrap_or_default() + 1
}

/// Whether a file can have item icons, to read only those.
pub fn mentions_icons(data: &[u8]) -> bool {
    data.windows(PREFIX.len()).any(|part| part == PREFIX.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn names_of_icons() {
        assert_eq!(parse("MENU_ItemIcon_01234.tga"), Some((1234, false)));
        assert_eq!(parse("menu_itemicon_01000D.tif"), Some((1000, true)));
        for name in ["MENU_ItemIcon_01000dd.tif", "MENU_ItemIcon_.tif", "MENU_ItemIcon_1", "XMENU_ItemIcon_1.tga"] {
            assert_eq!(parse(name), None, "{name}");
        }
        assert_eq!(parse("MENU_ItemIcon_1.tif.tga"), None);
        assert_eq!(parse("MENU_ItemIcon_99999999999.tga"), None);
    }
}
