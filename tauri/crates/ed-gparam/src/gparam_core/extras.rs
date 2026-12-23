//! `UnkParamExtras`: a list for each group of the IDs that its rows have. Elden Ring, Sekiro and Dark Souls III use a field's
//! default in place of a value whose ID isn't in it, and files of the last two have many such values.
//!
//! In C# the lists are one block of the file, which an undo puts back as a whole. Here each row also knows whether the game
//! uses it, so that an undo in one view leaves alone what another view did in the meantime.

use std::collections::{HashMap, HashSet};

use sb_scripts::gparam::UnkParamExtra;

use super::changes::{Place, Step};
use super::doc::GparamDoc;
use super::value::{float_key, Key, ValueRow};

/// The list of a group.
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

fn entry(field: &str, row: &ValueRow) -> Entry {
    (field.to_owned(), row.id, float_key(row.time_of_day), row.value.key())
}

/// The lists of a file at some moment, with what they leave out (`GparamUtils.UnlistedValues`).
#[derive(Debug, Clone)]
pub(super) struct ListsBefore(HashMap<u32, GroupBefore>);

#[derive(Debug, Clone)]
struct GroupBefore {
    listed: Listed,
    unlisted: HashSet<Entry>,
}

/// What an undo puts back.
#[derive(Debug, Default)]
pub(super) struct ListChanges {
    groups: Vec<(u32, Listed)>,
    /// The groups in which the edit changed something, if only in the list.
    changed: Vec<u32>,
    rows: Vec<RowBefore>,
    /// Those of the file, when the edit put others in their place.
    file_lists: Option<Vec<UnkParamExtra>>,
}

/// Whether the game used a row before an edit.
#[derive(Debug)]
struct RowBefore {
    row: u32,
    was_used: bool,
    /// The ID that it had. When it has another one after the undo, another view gave it that, which has decided whether the
    /// game uses it.
    id: Option<i32>,
}

impl GparamDoc {
    pub(super) fn lists_of(&self, groups: impl Iterator<Item = u32>) -> ListsBefore {
        let groups = groups.map(|group| {
            let listed = self.listed(group).cloned().unwrap_or_default();
            let ids: HashSet<_> = listed.ids.iter().copied().collect();
            let rows = self.rows_in(group).filter(|(_, _, row)| !ids.contains(&row.id));
            let unlisted = rows.map(|(field, _, row)| entry(field, row)).collect();
            (group, GroupBefore { listed, unlisted })
        });
        ListsBefore(groups.collect())
    }

    /// The groups of a state, and those in which the steps change something. Some may have been removed by another view.
    fn groups_for(&self, state: u32, steps: &[Step]) -> (Vec<u32>, Vec<u32>) {
        let mut groups = self.groups_of(state).to_vec();
        let mut changed = Vec::new();
        for group in steps.iter().filter_map(|step| self.group_of_step(step)) {
            if !changed.contains(&group) {
                changed.push(group);
            }
        }
        groups.extend(changed.iter().filter(|group| !self.groups_of(state).contains(group)));
        (groups, changed)
    }

    pub(super) fn before_change(&self, state: u32, steps: &[Step]) -> ListsBefore {
        self.lists_of(self.groups_for(state, steps).0.into_iter())
    }

    /// Makes the lists of a state again after groups, fields, rows or their IDs changed (`GparamUtils.RebuildParamExtras`).
    /// `undo` has the steps that take the change back.
    ///
    /// The list of a group that stays, or takes the place of another, keeps its number and the order of the IDs still used;
    /// new ones come behind them. An ID that it left out stays out, unless the change added or changed a value of it. Otherwise
    /// the game would use values that it ignored before.
    pub(super) fn make_lists(&mut self, state: u32, before: &ListsBefore, undo: &[Step]) -> ListChanges {
        let replaced = |group: u32| {
            undo.iter().find_map(|step| match step {
                Step::Replace { place: Place::File(_), old, new } if *old == group => Some(*new),
                _ => None,
            })
        };
        let (groups, changed) = self.groups_for(state, undo);
        let mut touched = self.touched_rows(undo);
        let old_ids = undo.iter().filter_map(|step| match step {
            Step::Id { row, id } => Some((*row, *id)),
            _ => None,
        });
        let old_ids: HashMap<_, _> = old_ids.collect();
        let before_of = |doc: &Self, row| {
            let id = old_ids.get(&row).copied().or_else(|| doc.id_of(row));
            RowBefore { row, was_used: doc.is_used(row), id }
        };
        let file_lists = self.set_file_lists(state, None);
        let mut changes = ListChanges { changed, file_lists, ..ListChanges::default() };
        for group in groups {
            let before = before.0.get(&group).or_else(|| before.0.get(&replaced(group)?));
            let list = self.new_list(group, before);
            let listed: HashSet<_> = list.ids.iter().copied().collect();
            let rows = self.rows_in(group).filter(|(_, _, content)| listed.contains(&content.id));
            let used = rows.filter(|(_, row, _)| touched.contains_key(row) || self.is_used(*row));
            let used: HashSet<_> = used.map(|(_, _, content)| content.id).collect();
            let rows = self.rows_in(group).map(|(_, row, content)| {
                let is_touched = touched.contains_key(&row);
                // An ID stays in the list when the only row that it was there for goes. Then the game uses the others with it
                let is_used = is_touched || self.is_used(row) || !used.contains(&content.id);
                (row, content.id, is_used && listed.contains(&content.id))
            });
            let old: HashSet<_> = self.listed(group).into_iter().flat_map(|list| list.ids.iter().copied()).collect();
            let rows = rows.map(|(row, id, is_used)| (row, is_used, !old.contains(&id) && listed.contains(&id)));
            let rows: Vec<_> = rows.collect();
            let count = changes.rows.len();
            for (row, is_used, is_newly_listed) in rows {
                // One that the edit puts in keeps what it gets here: when another view deleted it, and the undo of this edit
                // comes first, it is there again after the undo of that. And the game may use one only because the edit lists
                // its ID for another. When another view deletes that, the ID stays for this one, but not after the undo
                let is_new = touched.remove(&row);
                if is_new.map_or(is_newly_listed || is_used != self.is_used(row), |is_new| !is_new) {
                    changes.rows.push(before_of(self, row));
                }
                self.set_used(row, is_used);
            }
            // The last edit of a merge has no steps that would tell
            if (changes.rows.len() > count || old != listed) && !changes.changed.contains(&group) {
                changes.changed.push(group);
            }
            changes.groups.extend(self.set_listed(group, list).map(|old| (group, old)));
        }
        // In a field that another view removed
        for (row, is_new) in touched {
            if !is_new {
                changes.rows.push(before_of(self, row));
            }
            self.set_used(row, true);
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

    /// Puts everything back as it was, when nothing else changed since the edit.
    pub(super) fn restore_lists(&mut self, state: u32, changes: ListChanges) {
        changes.rows.iter().for_each(|before| self.set_used(before.row, before.was_used));
        for (group, listed) in changes.groups {
            self.set_listed(group, listed);
        }
        self.set_file_lists(state, changes.file_lists);
    }

    /// Takes back only what the edit did, after another view changed the file too.
    pub(super) fn take_back_lists(&mut self, changes: ListChanges) {
        for before in &changes.rows {
            if before.id == self.id_of(before.row) {
                self.set_used(before.row, before.was_used);
            }
        }
        let old_lists: HashMap<_, _> = changes.groups.into_iter().collect();
        for group in changes.changed {
            let Some(now) = self.listed(group) else { continue };
            let rows = self.rows_in(group).filter(|(_, row, _)| self.is_used(*row));
            let used: Vec<i32> = rows.map(|(_, _, content)| content.id).collect();
            let mut missing: HashSet<i32> = used.iter().copied().collect();
            let mut ids: Vec<_> = now.ids.iter().copied().filter(|id| missing.remove(id)).collect();
            let unk0c = now.unk0c;
            // Those that come back go behind the ID that they were behind
            let mut index = 0;
            for id in old_lists.get(&group).into_iter().flat_map(|old| &old.ids) {
                if missing.remove(id) {
                    ids.insert(index, *id);
                    index += 1;
                } else if let Some(found) = ids.iter().position(|other| other == id) {
                    index = found + 1;
                }
            }
            ids.extend(used.into_iter().filter(|id| missing.remove(id)));
            self.set_listed(group, Listed { ids, unk0c });
        }
    }
}
