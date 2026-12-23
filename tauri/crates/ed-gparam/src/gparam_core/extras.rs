//! `UnkParamExtras`: a list for each group of the IDs that its rows have. Elden Ring, Sekiro and Dark Souls III use a field's
//! default in place of a value whose ID isn't in it, and files of the last two have many such values.
//!
//! In C# the lists are one block of the file, which an undo puts back as a whole. Here each belongs to its group, so that an
//! undo in one view leaves alone what another view did in the meantime.

use std::collections::{HashMap, HashSet};

use sb_scripts::gparam::UnkParamExtra;

use super::changes::{Place, Step};
use super::doc::GparamDoc;
use super::value::{float_key, Key, ValueRow};

/// The IDs of a group that the game uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Listed {
    pub ids: Vec<i32>,
    pub unk0c: i32,
}

impl Listed {
    /// The game goes by the first list of a group.
    pub fn from_file(lists: &[UnkParamExtra], group_index: i32) -> Self {
        let list = lists.iter().find(|list| list.group_index == group_index);
        list.map_or_else(Self::default, |list| Self { ids: list.ids.clone(), unk0c: list.unk0c })
    }
}

/// A row, with the key of its field.
type Entry = (String, i32, u32, Key);

struct GroupBefore {
    listed: Listed,
    /// What the list leaves out.
    unlisted: HashSet<Entry>,
    /// The same by the ids of the rows, with the IDs they had.
    unlisted_rows: Vec<(u32, i32)>,
}

/// The groups of the file and those that an edit changes something in. Take it before the change.
pub(super) struct Before {
    groups: HashMap<u32, GroupBefore>,
    changed: HashSet<u32>,
}

/// What an edit did to the list of a group.
#[derive(Debug)]
struct ListChange {
    group: u32,
    old: Listed,
    /// Whether the edit changed something in the group itself. The lists of others only lose IDs that no row has, or are those
    /// of new groups.
    is_changed: bool,
    /// Rows from before whose ID is in the list only because of the edit.
    unlisted_rows: HashSet<(u32, i32)>,
}

/// What an edit did to the lists.
#[derive(Debug, Default)]
pub(super) struct ListChanges {
    groups: Vec<ListChange>,
    /// Those of the file, when the edit put others in their place.
    file_lists: Option<Vec<UnkParamExtra>>,
}

/// Rows with their IDs.
pub(super) type RowIds = HashSet<(u32, i32)>;

fn entry(field: &str, row: &ValueRow) -> Entry {
    (field.to_owned(), row.id, float_key(row.time_of_day), row.value.key())
}

impl GparamDoc {
    /// `GparamUtils.UnlistedValues`
    pub(super) fn before_change(&self, steps: &[Step]) -> Before {
        let changed: HashSet<u32> = steps.iter().filter_map(|step| self.group_of_step(step)).collect();
        let others = self.groups().iter().filter(|group| !changed.contains(group));
        let groups = others.chain(&changed).map(|id| {
            let listed = self.listed(*id).cloned().unwrap_or_default();
            let ids: HashSet<_> = listed.ids.iter().copied().collect();
            let mut unlisted = HashSet::new();
            let mut unlisted_rows = Vec::new();
            for (field, id, row) in self.rows_in(*id).filter(|(_, _, row)| !ids.contains(&row.id)) {
                unlisted.insert(entry(field, row));
                unlisted_rows.push((id, row.id));
            }
            (*id, GroupBefore { listed, unlisted, unlisted_rows })
        });
        Before { groups: groups.collect(), changed }
    }

    /// Makes the lists again after groups, fields, rows or their IDs changed (`GparamUtils.RebuildParamExtras`). `undo` has the
    /// steps that take the change back.
    ///
    /// The list of a group that stays, or takes the place of another, keeps its number and the order of the IDs still used;
    /// new ones come behind them. An ID that it left out stays out, unless the change added or changed a value of it. Otherwise
    /// the game would use values that it ignored before.
    pub(super) fn rebuild_lists(&mut self, before: &Before, undo: &[Step]) -> ListChanges {
        let mut changes = ListChanges::default();
        let mut groups: Vec<u32> = before.changed.iter().copied().collect();
        let is_in_file = |step: &Step| matches!(step.place(), Some(Place::File));
        // Otherwise the change is in what an import or another view took out
        if undo.iter().any(is_in_file) || groups.iter().any(|group| self.groups().contains(group)) {
            groups.extend(self.groups().iter().filter(|group| !before.changed.contains(group)));
            changes.file_lists = self.file_lists_mut().take();
        }
        let replaced = |group: u32| {
            undo.iter().find_map(|step| match step {
                Step::Replace { place: Place::File, old, new } if *old == group => Some(*new),
                _ => None,
            })
        };
        for group in groups {
            let new = self.new_list(group, before.groups.get(&replaced(group).unwrap_or(group)));
            let ids: HashSet<_> = new.ids.iter().copied().collect();
            let Some(old) = self.set_listed(group, new) else { continue };
            let is_changed = before.changed.contains(&group);
            if is_changed || self.listed(group) != Some(&old) {
                let rows =
                    before.groups.get(&group).filter(|_| is_changed).map_or(&[][..], |group| &group.unlisted_rows);
                let unlisted_rows = rows.iter().copied().filter(|(_, id)| ids.contains(id)).collect();
                changes.groups.push(ListChange { group, old, is_changed, unlisted_rows });
            }
        }
        changes
    }

    fn new_list(&self, group: u32, before: Option<&GroupBefore>) -> Listed {
        // Those with a value that the group didn't have unlisted before
        let mut to_list = HashSet::new();
        let mut used = Vec::new();
        let mut is_used = HashSet::new();
        for (field, _, row) in self.rows_in(group) {
            if is_used.insert(row.id) {
                used.push(row.id);
            }
            if !before.is_some_and(|before| before.unlisted.contains(&entry(field, row))) {
                to_list.insert(row.id);
            }
        }
        let old = before.map_or(&[][..], |before| &before.listed.ids).iter().copied().filter(|id| is_used.contains(id));
        let ids = old.chain(used.into_iter().filter(|id| to_list.contains(id)));
        let mut listed = HashSet::new();
        Listed {
            ids: ids.filter(|id| listed.insert(*id)).collect(),
            unk0c: before.map_or(0, |before| before.listed.unk0c),
        }
    }

    /// Puts the lists back as they were, when nothing else changed since the edit.
    pub(super) fn restore_lists(&mut self, changes: ListChanges) {
        for change in changes.groups {
            self.set_listed(change.group, change.old);
        }
        if changes.file_lists.is_some() {
            *self.file_lists_mut() = changes.file_lists;
        }
    }

    /// The rows in the groups in which the edit changed something.
    pub(super) fn row_ids(&self, changes: &ListChanges) -> RowIds {
        let groups = changes.groups.iter().filter(|change| change.is_changed);
        groups.flat_map(|change| self.rows_in(change.group)).map(|(_, row, content)| (row, content.id)).collect()
    }

    /// Takes back what an edit did to the lists, after another view changed the file too. `before_undo` has the rows from
    /// before the undo. One that the undo brought back is listed if it was; any other stays as it is, unless its ID is in the
    /// list only because of the edit.
    pub(super) fn take_back_lists(&mut self, changes: &ListChanges, before_undo: &RowIds) {
        for change in changes.groups.iter().filter(|change| change.is_changed) {
            let Some(now) = self.listed(change.group) else { continue };
            let is_listed: HashSet<_> = now.ids.iter().copied().collect();
            let was_listed: HashSet<_> = change.old.ids.iter().copied().collect();
            let rows = self.rows_in(change.group).map(|(_, row, content)| (row, content.id));
            let to_list = rows.filter(|row| match before_undo.contains(row) {
                true => is_listed.contains(&row.1) && !change.unlisted_rows.contains(row),
                false => was_listed.contains(&row.1),
            });
            let to_list: HashSet<i32> = to_list.map(|(_, id)| id).collect();

            let mut ids: Vec<_> = now.ids.iter().copied().filter(|id| to_list.contains(id)).collect();
            let unk0c = now.unk0c;
            // Those that come back go behind the ID that they were behind
            let mut index = 0;
            for id in change.old.ids.iter().filter(|id| to_list.contains(id)) {
                match ids.iter().position(|other| other == id) {
                    Some(found) => index = found + 1,
                    None => {
                        ids.insert(index, *id);
                        index += 1;
                    }
                }
            }
            self.set_listed(change.group, Listed { ids, unk0c });
        }
    }
}
