use indexmap::IndexSet;

use crate::math_camera::Input;

/// The selected objects of a view in the order they were selected, by their ids in the project. The editor keeps it in
/// its part of the project. C#: `ViewportSelection`.
///
/// Every change says which objects are selected now and which no longer. So the caller tells the page once
/// (`ViewChange::Selection`), and the renderer updates only the objects that look different.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    ids: IndexSet<u32>,
    /// The object that the list should open and scroll to. The list takes it out once it is there. Tell the page when you
    /// set it, also when what is selected stays the same. C#: `GotoTreeTarget`.
    pub goto: Option<u32>,
}

/// How something new changes what is selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    /// Only the new objects are selected afterwards.
    Replace,
    Add,
    /// Those of the new objects that were selected no longer are.
    Toggle,
}

impl SelectMode {
    /// What a click does with the modifiers that are held. For tools that find what is clicked themselves, such as the
    /// icons of regions.
    pub fn of_click(input: &Input) -> Self {
        if input.ctrl() {
            Self::Toggle
        } else if input.shift() {
            Self::Add
        } else {
            Self::Replace
        }
    }
}

/// What a change of a [`Selection`] did.
#[must_use]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectionChange {
    /// C#: `ISelectable.OnSelected`
    pub selected: Vec<u32>,
    /// C#: `ISelectable.OnDeselected`
    pub deselected: Vec<u32>,
    is_reordered: bool,
}

impl SelectionChange {
    /// Whether everything is as before, also the order.
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty() && self.deselected.is_empty() && !self.is_reordered
    }
}

impl Selection {
    /// C#: `IsSelected`
    pub fn contains(&self, id: u32) -> bool {
        self.ids.contains(&id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// C#: `IsSelection`, the other way round
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// C#: `GetSelection`. With a filter it is `GetFilteredSelection`.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        self.ids.iter().copied()
    }

    /// The object, if exactly one is selected. C#: `GetSingleSelection`.
    pub fn single(&self) -> Option<u32> {
        self.single_of(|_| true)
    }

    /// The object, if exactly one is selected for which `is_meant` says yes. C#: `GetSingleFilteredSelection`.
    pub fn single_of(&self, is_meant: impl Fn(u32) -> bool) -> Option<u32> {
        let mut meant = self.iter().filter(|id| is_meant(*id));
        meant.next().filter(|_| meant.next().is_none())
    }

    /// Selects these and nothing else. C#: `ClearSelection` and then `AddSelection`.
    pub fn set(&mut self, ids: impl IntoIterator<Item = u32>) -> SelectionChange {
        let before = std::mem::replace(&mut self.ids, ids.into_iter().collect());
        let selected: Vec<_> = self.iter().filter(|id| !before.contains(id)).collect();
        let deselected: Vec<_> = before.iter().copied().filter(|id| !self.contains(*id)).collect();
        let is_reordered = selected.is_empty() && deselected.is_empty() && !before.iter().eq(&self.ids);
        SelectionChange { selected, deselected, is_reordered }
    }

    /// Selects these too. Those that were selected keep their place. C#: `AddSelection`.
    pub fn add(&mut self, ids: impl IntoIterator<Item = u32>) -> SelectionChange {
        let selected = ids.into_iter().filter(|id| self.ids.insert(*id)).collect();
        SelectionChange { selected, ..SelectionChange::default() }
    }

    /// C#: `RemoveSelection`
    pub fn remove(&mut self, id: u32) -> SelectionChange {
        let deselected = self.ids.shift_remove(&id).then_some(id).into_iter().collect();
        SelectionChange { deselected, ..SelectionChange::default() }
    }

    /// Forgets the objects for which `exists` says no, also as `goto`: for objects that were deleted or unloaded.
    pub fn retain(&mut self, exists: impl Fn(u32) -> bool) -> SelectionChange {
        let mut deselected = Vec::new();
        self.ids.retain(|id| {
            let stays = exists(*id);
            if !stays {
                deselected.push(*id);
            }
            stays
        });
        self.goto = self.goto.filter(|id| exists(*id));
        SelectionChange { deselected, ..SelectionChange::default() }
    }

    /// Selects what a click or a box found.
    pub fn select(&mut self, mode: SelectMode, found: impl IntoIterator<Item = u32>) -> SelectionChange {
        match mode {
            SelectMode::Replace => self.set(found),
            SelectMode::Add => self.add(found),
            SelectMode::Toggle => {
                let mut change = SelectionChange::default();
                for id in found {
                    if self.ids.shift_remove(&id) {
                        change.deselected.push(id);
                    } else {
                        self.ids.insert(id);
                        change.selected.push(id);
                    }
                }
                change
            }
        }
    }
}
