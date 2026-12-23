use crate::material::{Change, EntryList, Field, Material};

/// A number for each entry of a material, which it keeps when others are added before it. A step of one view finds its entry
/// with it after steps of other views. In C# a step holds the object itself.
#[derive(Debug, Clone, Default)]
pub(super) struct EntryIds {
    params: Vec<u32>,
    textures: Vec<u32>,
    /// No number is given twice, also not after the whole material was replaced.
    next: u32,
}

/// Which entry a change was made to, for the one that takes it back.
#[derive(Debug, Clone, Default)]
pub enum Touched {
    /// None, or the change wasn't made yet.
    #[default]
    Nothing,
    Entry(u32),
    /// The entry that is there now, and the one that was in its place.
    Replaced(u32, u32),
    /// The params and the textures of the material that was replaced.
    All(Vec<u32>, Vec<u32>),
}

impl EntryIds {
    pub fn new(material: &Material) -> Self {
        let mut ids = Self::default();
        ids.number(material);
        ids
    }

    /// Gives every entry a new number, and gives the old ones.
    fn number(&mut self, material: &Material) -> (Vec<u32>, Vec<u32>) {
        let mut new = |list: EntryList| {
            let count = material.len(list).unwrap_or(0) as u32;
            let ids = (self.next..self.next + count).collect();
            self.next += count;
            ids
        };
        let (params, textures) = (new(EntryList::Params), new(material.texture_list()));
        (std::mem::replace(&mut self.params, params), std::mem::replace(&mut self.textures, textures))
    }

    fn list(&mut self, list: EntryList) -> &mut Vec<u32> {
        match list {
            EntryList::Params => &mut self.params,
            EntryList::Samplers | EntryList::Textures => &mut self.textures,
        }
    }

    /// Makes a change where its entry is now, and gives the one that takes it back. `None` when it doesn't fit the material
    /// or its entry is gone, and then nothing has changed.
    pub fn change(&mut self, material: &mut Material, change: &mut Change, touched: &mut Touched) -> Option<Change> {
        let known = match touched {
            Touched::Entry(id) | Touched::Replaced(id, _) => Some(*id),
            Touched::Nothing | Touched::All(..) => None,
        };
        let is_insert = matches!(change, Change::Insert(..));
        let mut place = None;
        if let Some((list, index)) = entry_of(change) {
            let ids = self.list(list);
            match known {
                Some(_) if is_insert => *index = (*index).min(ids.len()),
                Some(id) if ids.get(*index) != Some(&id) => *index = ids.iter().position(|other| *other == id)?,
                _ => {}
            }
            place = Some((list, *index));
        }
        let back = material.change(change)?;
        *touched = match (&*change, place) {
            (Change::Insert(..), Some((list, index))) => {
                let id = known.unwrap_or_else(|| self.new_id());
                self.list(list).insert(index, id);
                Touched::Entry(id)
            }
            (Change::Remove(..), Some((list, index))) => Touched::Entry(self.list(list).remove(index)),
            (Change::Replace(..), Some((list, index))) => {
                let new = match touched {
                    Touched::Replaced(_, before) => *before,
                    _ => self.new_id(),
                };
                Touched::Replaced(new, std::mem::replace(&mut self.list(list)[index], new))
            }
            (Change::Content(_), _) => {
                let (params, textures) = match std::mem::take(touched) {
                    Touched::All(params, textures) => {
                        (std::mem::replace(&mut self.params, params), std::mem::replace(&mut self.textures, textures))
                    }
                    _ => self.number(material),
                };
                Touched::All(params, textures)
            }
            (_, Some((list, index))) => Touched::Entry(self.list(list)[index]),
            (_, None) => Touched::Nothing,
        };
        Some(back)
    }

    fn new_id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
}

/// The place of the entry that a change is for.
fn entry_of(change: &mut Change) -> Option<(EntryList, &mut usize)> {
    match change {
        Change::Set(Field::Entry(list, index, _), _)
        | Change::Insert(list, index, _)
        | Change::Remove(list, index)
        | Change::Replace(list, index, _) => Some((*list, index)),
        Change::InsertFloat(texture, ..) | Change::RemoveFloat(texture, _) => Some((EntryList::Textures, texture)),
        Change::Set(..) | Change::Content(_) => None,
    }
}
