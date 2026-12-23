use std::collections::HashMap;

use crate::material::{Change, EntryList, Field, Material};

/// A number for the material in a file and for each of its entries, which they keep wherever they are. A step of one view
/// finds what it changed with them after steps of other views, also when those took it out of the file: it is changed
/// then where it waits to come back. In C# a step holds the object that it changes, but the index of one that it adds.
#[derive(Debug, Clone)]
pub(super) struct EntryIds {
    now: Numbers,
    /// What was replaced or removed, by its number. An entry is alone in a material that is empty otherwise.
    gone: HashMap<u32, (Material, Numbers)>,
    /// No number is given twice.
    next: u32,
}

/// The numbers of a material and its entries.
#[derive(Debug, Clone, Default)]
struct Numbers {
    material: u32,
    params: Vec<u32>,
    textures: Vec<u32>,
}

/// What a change was made to, for the one that takes it back.
#[derive(Debug, Clone, Copy, Default)]
pub struct Touched {
    /// The material, once the change was made.
    material: Option<u32>,
    entry: Option<u32>,
    /// What was there before this material or entry, when the change replaced it.
    before: Option<u32>,
}

impl Touched {
    /// Whether the change was made before, so that this takes it back or makes it again.
    pub fn is_known(self) -> bool {
        self.material.is_some()
    }
}

impl Numbers {
    fn list(&mut self, list: EntryList) -> &mut Vec<u32> {
        match list {
            EntryList::Params => &mut self.params,
            EntryList::Samplers | EntryList::Textures => &mut self.textures,
        }
    }
}

impl EntryIds {
    pub fn new(material: &Material) -> Self {
        let mut ids = Self { now: Numbers::default(), gone: HashMap::new(), next: 0 };
        ids.now = ids.number(material);
        ids
    }

    fn new_id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    fn number(&mut self, material: &Material) -> Numbers {
        let material_id = self.new_id();
        let mut new = |list: EntryList| (0..material.len(list).unwrap_or(0)).map(|_| self.new_id()).collect();
        let (params, textures) = (new(EntryList::Params), new(material.texture_list()));
        Numbers { material: material_id, params, textures }
    }

    /// Makes a change to what it was made for, and gives the one that takes it back. `None` when it doesn't fit the
    /// material, or removes or replaces an entry that isn't there any more, and then nothing has changed.
    pub fn change(&mut self, material: &mut Material, change: &mut Change, touched: &mut Touched) -> Option<Change> {
        if let Change::Content(_) = change {
            return self.replace(material, change, touched);
        }
        let of = touched.material.unwrap_or(self.now.material);
        if of == self.now.material {
            let mut now = std::mem::take(&mut self.now);
            let back = self.change_in(material, &mut now, change, touched);
            self.now = now;
            return back;
        }
        let (mut other, mut numbers) = self.gone.remove(&of)?;
        let back = self.change_in(&mut other, &mut numbers, change, touched);
        self.gone.insert(of, (other, numbers));
        back
    }

    /// Puts another material in the place of the one that is there.
    fn replace(&mut self, material: &mut Material, change: &mut Change, touched: &mut Touched) -> Option<Change> {
        let Change::Content(new) = &mut *change else { return None };
        if touched.before == Some(self.now.material) {
            // A step of another view brought it back already
            let back = Change::Content(Box::new(material.clone()));
            *touched = Touched { material: touched.before, entry: None, before: touched.material };
            return Some(back);
        }
        let known = touched.before.and_then(|before| self.gone.remove(&before));
        let numbers = match known {
            Some((known, numbers)) => {
                **new = known;
                numbers
            }
            None if new.source() == material.source() => self.number(new),
            None => return None,
        };
        let old = std::mem::replace(&mut self.now, numbers);
        // What this step had put there is what it puts there again, whatever another view has there now
        let before = touched.material.unwrap_or(old.material);
        self.gone.insert(old.material, (material.clone(), old));
        *touched = Touched { material: Some(self.now.material), entry: None, before: Some(before) };
        material.change(change)
    }

    fn change_in(
        &mut self,
        material: &mut Material,
        numbers: &mut Numbers,
        change: &mut Change,
        touched: &mut Touched,
    ) -> Option<Change> {
        let of = Some(numbers.material);
        let Some((list, index)) = place_of(change) else {
            let back = material.change(change)?;
            *touched = Touched { material: of, ..Touched::default() };
            return Some(back);
        };
        let ids = numbers.list(list);
        let is_insert = matches!(change, Change::Insert(..));
        let mut at = index;
        match touched.entry {
            Some(_) if is_insert => at = index.min(ids.len()),
            Some(id) if ids.get(index) != Some(&id) => match ids.iter().position(|other| *other == id) {
                Some(now) => at = now,
                None if matches!(change, Change::Remove(..) | Change::Replace(..)) => return None,
                None => {
                    set_index(change, 0);
                    return self.gone.get_mut(&id)?.0.change(change);
                }
            },
            _ => {}
        }
        set_index(change, at);
        // An entry that comes back is as the steps since have left it
        let comes = match change {
            Change::Insert(..) => touched.entry,
            Change::Replace(..) => touched.before,
            _ => None,
        };
        let known = comes.and_then(|id| Some(self.gone.get(&id)?.0.entry(list, 0)?.to_owned()));
        if let (Change::Insert(_, _, entry) | Change::Replace(_, _, entry), Some(known)) = (&mut *change, known) {
            *entry = known;
        }
        let back = material.change(change)?;
        let ids = numbers.list(list);
        let (entry, before) = match change {
            Change::Insert(..) => {
                let id = comes.unwrap_or_else(|| self.new_id());
                ids.insert(at, id);
                (id, None)
            }
            Change::Remove(..) => (ids.remove(at), None),
            Change::Replace(..) => {
                let id = comes.unwrap_or_else(|| self.new_id());
                (id, Some(std::mem::replace(&mut ids[at], id)))
            }
            _ => (ids[at], None),
        };
        if let Some(id) = comes {
            self.gone.remove(&id);
        }
        if let Change::Insert(_, _, old) | Change::Replace(_, _, old) = &back {
            let mut alone = match material {
                Material::Mtd(_) => Material::Mtd(Default::default()),
                Material::Matbin(_) => Material::Matbin(Default::default()),
            };
            alone.change(&Change::Insert(list, 0, old.clone()))?;
            self.gone.insert(before.unwrap_or(entry), (alone, Numbers::default()));
        }
        *touched = Touched { material: of, entry: Some(entry), before };
        Some(back)
    }
}

/// The place of the entry that a change is for.
fn place_of(change: &Change) -> Option<(EntryList, usize)> {
    match change {
        Change::Set(Field::Entry(list, index, _), _)
        | Change::Insert(list, index, _)
        | Change::Remove(list, index)
        | Change::Replace(list, index, _) => Some((*list, *index)),
        Change::InsertFloat(texture, ..) | Change::RemoveFloat(texture, _) => Some((EntryList::Textures, *texture)),
        Change::Set(..) | Change::Content(_) => None,
    }
}

fn set_index(change: &mut Change, to: usize) {
    match change {
        Change::Set(Field::Entry(_, index, _), _)
        | Change::Insert(_, index, _)
        | Change::Remove(_, index)
        | Change::Replace(_, index, _)
        | Change::InsertFloat(index, ..)
        | Change::RemoveFloat(index, _) => *index = to,
        Change::Set(..) | Change::Content(_) => {}
    }
}
