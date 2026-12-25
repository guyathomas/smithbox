//! A movie that can be edited. Every tag has a number for as long as the movie is open, which edits and the page name it by, and
//! which stays when tags are added before it.

use std::collections::BTreeMap;

use sb_contract::{AppError, Result};
use sb_gfx::{DefineSprite, FrameLabel, Gfx, Tag, TagBody, TagCode};

/// The timeline of the movie itself. The others are those of its sprites, by the number of the sprite's tag.
pub const ROOT: u32 = u32::MAX;

#[derive(Debug, Clone)]
pub struct Movie {
    /// Everything but the tags.
    head: Gfx,
    /// By number. Those that an undone step added stay here without being in a timeline. Sprites are without their tags.
    tags: Vec<Tag>,
    timelines: BTreeMap<u32, Vec<u32>>,
    characters: BTreeMap<i32, u32>,
    /// How many placements there are of each sprite.
    uses: BTreeMap<i32, u32>,
}

impl Movie {
    pub fn new(mut movie: Gfx) -> Self {
        let tags = std::mem::take(&mut movie.tags);
        let mut new = Self {
            head: movie,
            tags: Vec::new(),
            timelines: BTreeMap::new(),
            characters: BTreeMap::new(),
            uses: BTreeMap::new(),
        };
        new.add_timeline(ROOT, tags);
        new.count();
        new
    }

    fn add_timeline(&mut self, of: u32, tags: Vec<Tag>) {
        let numbers = tags.into_iter().map(|mut tag| {
            let inner = match &mut tag.body {
                TagBody::DefineSprite(sprite) => Some(std::mem::take(&mut sprite.tags)),
                _ => None,
            };
            let number = self.tags.len() as u32;
            self.tags.push(tag);
            if let Some(inner) = inner {
                self.add_timeline(number, inner);
            }
            number
        });
        let numbers = numbers.collect();
        self.timelines.insert(of, numbers);
    }

    /// What is known of the characters, after a tag came or went.
    fn count(&mut self) {
        let all = self.all_tags();
        let characters = all.iter().filter_map(|number| Some((self.tag(*number).defined_character_id()?, *number)));
        let characters: BTreeMap<_, _> = characters.collect();
        let mut uses = BTreeMap::new();
        for number in &all {
            let TagBody::PlaceObject(place) = &self.tag(*number).body else { continue };
            let Some(id) = place.character_id.map(i32::from) else { continue };
            if characters.get(&id).is_some_and(|character| self.sprite(*character).is_some()) {
                *uses.entry(id).or_default() += 1;
            }
        }
        (self.characters, self.uses) = (characters, uses);
    }

    /// Everything but the tags.
    pub fn head(&self) -> &Gfx {
        &self.head
    }

    /// A number of this movie.
    pub fn tag(&self, number: u32) -> &Tag {
        &self.tags[number as usize]
    }

    /// `None` for a number that no tag has.
    pub fn find(&self, number: u32) -> Option<&Tag> {
        self.tags.get(number as usize)
    }

    /// Without its tags, which are its [`timeline`](Self::timeline).
    pub fn sprite(&self, number: u32) -> Option<&DefineSprite> {
        match &self.find(number)?.body {
            TagBody::DefineSprite(sprite) => Some(sprite),
            _ => None,
        }
    }

    /// The tags of [`ROOT`] or a sprite, in order.
    pub fn timeline(&self, of: u32) -> &[u32] {
        self.timelines.get(&of).map_or(&[], Vec::as_slice)
    }

    /// Every tag of the movie, with those in sprites after their sprite.
    pub fn all_tags(&self) -> Vec<u32> {
        let mut all = Vec::with_capacity(self.tags.len());
        let mut stack = vec![self.timeline(ROOT).iter()];
        while let Some(tags) = stack.last_mut() {
            let Some(number) = tags.next() else {
                stack.pop();
                continue;
            };
            all.push(*number);
            if let Some(inner) = self.timelines.get(number) {
                stack.push(inner.iter());
            }
        }
        all
    }

    /// The tag that defines a character. Of several the last counts.
    pub fn character(&self, id: i32) -> Option<(u32, &Tag)> {
        self.characters.get(&id).map(|number| (*number, self.tag(*number)))
    }

    /// By their ids.
    pub fn characters(&self) -> impl Iterator<Item = (i32, &Tag)> {
        self.characters.iter().map(|(id, number)| (*id, self.tag(*number)))
    }

    /// How many placements there are of a sprite.
    pub fn uses(&self, sprite: i32) -> u32 {
        self.uses.get(&sprite).copied().unwrap_or_default()
    }

    /// The number that the next new tag gets.
    pub(super) fn next_number(&self) -> u32 {
        self.tags.len() as u32
    }

    /// Gives a tag another body, and the old one back. Only actions call this and the next one.
    pub(super) fn swap_body(&mut self, number: u32, body: &mut TagBody) -> Result<()> {
        let tag = self.tags.get_mut(number as usize).ok_or_else(gone)?;
        std::mem::swap(&mut tag.body, body);
        Ok(())
    }

    /// Gives timelines other tags, and the old ones back. `new` are the tags that got numbers for it, the first of them `first`.
    pub(super) fn swap_timelines(&mut self, timelines: &mut [(u32, Vec<u32>)], first: u32, new: &[Tag]) -> Result<()> {
        if timelines.iter().any(|(of, _)| !self.timelines.contains_key(of)) {
            return Err(gone());
        }
        // They stay when the step is undone
        if self.next_number() == first {
            self.tags.extend(new.iter().cloned());
        }
        for (of, tags) in timelines {
            std::mem::swap(self.timelines.entry(*of).or_default(), tags);
        }
        self.count();
        Ok(())
    }

    /// The movie as a file has it.
    pub fn to_gfx(&self) -> Gfx {
        Gfx { tags: self.tags_of(ROOT), ..self.head.clone() }
    }

    fn tags_of(&self, timeline: u32) -> Vec<Tag> {
        let tags = self.timeline(timeline).iter().map(|number| {
            let mut tag = self.tag(*number).clone();
            if let TagBody::DefineSprite(sprite) = &mut tag.body {
                sprite.tags = self.tags_of(*number);
            }
            tag
        });
        tags.collect()
    }

    /// How many frames a timeline shows, which is at least one.
    pub fn frame_count(&self, timeline: u32) -> u32 {
        let shown = self.timeline(timeline).iter().filter(|number| self.tag(**number).code == TagCode::SHOW_FRAME);
        shown.count().max(1) as u32
    }

    /// The names of frames of a timeline: the number of the tag, the frame and the label.
    pub fn labels(&self, timeline: u32) -> Vec<(u32, u32, &FrameLabel)> {
        let (mut frame, mut labels) = (0, Vec::new());
        for number in self.timeline(timeline) {
            let tag = self.tag(*number);
            match &tag.body {
                TagBody::FrameLabel(label) => labels.push((*number, frame, &**label)),
                _ if tag.code == TagCode::SHOW_FRAME => frame += 1,
                _ => {}
            }
        }
        labels
    }
}

pub(super) fn gone() -> AppError {
    AppError::not_found("The movie doesn't have that any more")
}
