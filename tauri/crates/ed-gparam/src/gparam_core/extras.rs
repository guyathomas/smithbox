//! `UnkParamExtras`: a list for each group of the IDs that its rows have. Elden Ring, Sekiro and Dark Souls III use a field's
//! default in place of a value whose ID isn't in it, and files of the last two have many such values.

use std::collections::{HashMap, HashSet};

use sb_scripts::gparam::UnkParamExtra;

use super::doc::GparamDoc;
use super::value::{float_key, Key, ValueRow};

/// A row, with the key of its field.
type Unlisted = HashSet<(String, i32, u32, Key)>;

/// What the lists leave out, by group. Take it before a change.
pub(super) struct Before {
    groups: Vec<u32>,
    unlisted: HashMap<u32, Unlisted>,
}

fn entry(field: &str, row: &ValueRow) -> (String, i32, u32, Key) {
    (field.to_owned(), row.id, float_key(row.time_of_day), row.value.key())
}

impl GparamDoc {
    fn rows_of_group(&self, group: u32) -> impl Iterator<Item = (&str, &ValueRow)> {
        let fields = self.group(group).map_or(&[][..], |group| &group.fields);
        let fields = fields.iter().filter_map(|id| Some((*id, self.field(*id)?)));
        fields.flat_map(|(id, field)| self.rows(id).map(|(_, row)| (field.key.as_str(), row)))
    }

    /// `GparamUtils.UnlistedValues`
    pub(super) fn before_change(&self) -> Before {
        let unlisted = (0..).zip(self.groups()).map(|(index, group)| {
            // The game goes by the first list of a group
            let listed = self.extras().iter().find(|extra| extra.group_index == index);
            let listed: HashSet<_> = listed.map_or(&[][..], |extra| &extra.ids).iter().copied().collect();
            let rows = self.rows_of_group(*group).filter(|(_, row)| !listed.contains(&row.id));
            (*group, rows.map(|(field, row)| entry(field, row)).collect())
        });
        Before { groups: self.groups().to_vec(), unlisted: unlisted.collect() }
    }

    /// Makes the lists again after groups, fields, rows or their IDs changed (`GparamUtils.RebuildParamExtras`). `replaced` has
    /// the groups that took the place of others, the old one first.
    ///
    /// The list of a group that stays keeps its number and the order of the IDs still used; new ones come behind them. An ID
    /// that it left out stays out, unless the change added or changed a value of it. Otherwise the game would use values that it
    /// ignored before.
    pub(super) fn rebuild_extras(&mut self, before: &Before, replaced: &[(u32, u32)]) {
        let now = |group: u32| replaced.iter().find(|(old, _)| *old == group).map_or(group, |(_, new)| *new);
        let mut old_extras: HashMap<u32, &UnkParamExtra> = HashMap::new();
        for extra in self.extras() {
            let group = usize::try_from(extra.group_index).ok().and_then(|index| before.groups.get(index));
            if let Some(group) = group {
                old_extras.entry(now(*group)).or_insert(extra);
            }
        }
        let unlisted: HashMap<_, _> = before.unlisted.iter().map(|(group, rows)| (now(*group), rows)).collect();

        let extras = (0..).zip(self.groups()).map(|(group_index, group)| {
            let before = unlisted.get(group);
            // Those with a value that the group didn't have unlisted before
            let mut to_list = HashSet::new();
            let mut used = Vec::new();
            let mut is_used = HashSet::new();
            for (field, row) in self.rows_of_group(*group) {
                if is_used.insert(row.id) {
                    used.push(row.id);
                }
                if !before.is_some_and(|before| before.contains(&entry(field, row))) {
                    to_list.insert(row.id);
                }
            }
            let old = old_extras.get(group);
            let mut listed = HashSet::new();
            let old_ids = old.map_or(&[][..], |old| &old.ids).iter().copied().filter(|id| is_used.contains(id));
            let ids = old_ids.chain(used.into_iter().filter(|id| to_list.contains(id)));
            UnkParamExtra {
                group_index,
                ids: ids.filter(|id| listed.insert(*id)).collect(),
                unk0c: old.map_or(0, |old| old.unk0c),
            }
        });
        let extras = extras.collect();
        self.set_extras(extras);
    }
}
