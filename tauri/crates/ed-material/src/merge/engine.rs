//! Whole-material differences and entry-level three-way comparison. Names inside each list are
//! case-sensitive. A repeated name or two incompatible shader changes require a whole-material choice.
use std::collections::HashSet;

use indexmap::IndexMap;
use sb_core::merge::editor::{Analyse, Difference, Policy, Row};
use sb_core::merge::{MergeChoice, MergeConflicts, MergeKind};

use super::{Group, Mode, Part, Target};
use crate::material::{key_of, Change, Entry, EntryList, EntryRef, Field, FieldValue, Material};

fn repeated(file: &Material) -> bool {
    let mut seen = HashSet::new();
    file.entries().any(|(list, _, entry)| !seen.insert((list, entry.name())))
}

fn describe(file: &Material) -> String {
    let texture = file.texture_list();
    format!(
        "{} · {} {} · {} {}",
        file.shader_path(),
        file.len(EntryList::Params).unwrap_or_default(),
        EntryList::Params.name(),
        file.len(texture).unwrap_or_default(),
        texture.name()
    )
}

fn header(file: &Material, field: Field) -> Option<String> {
    if let Some(FieldValue::Text(value)) = file.get(field) {
        Some(value)
    } else {
        None
    }
}

pub(super) fn entries(
    base: Option<&Material>,
    mine: &Material,
    theirs: &Material,
    conflicts: MergeConflicts,
) -> Vec<Difference<Part>> {
    // Removal of an entry *inside* a material doesn't use the material deletion setting.
    let policy = Policy { conflicts, removals: true, additions: true, whole: true };
    let mut items = vec![];
    let files = [base, Some(mine), Some(theirs)];
    for field in [Field::ShaderPath, Field::Description, Field::SourcePath] {
        let values = files.map(|file| file.and_then(|file| header(file, field)));
        let [v, m, o] = values.each_ref().map(Option::as_deref);
        if let Some((kind, choice)) = policy.classify(v, m, o, str::eq) {
            let detail = o.unwrap_or_default().to_owned();
            items.push((kind, choice, Row::new(field.to_string(), detail, values, Part::Header(field))));
        }
    }
    for list in [EntryList::Params, mine.texture_list()] {
        let [v, m, o] = files.map(|file| {
            file.into_iter()
                .flat_map(|file| file.list(list))
                .map(|item| (item.name(), item))
                .collect::<IndexMap<_, _>>()
        });
        for &name in o.keys().chain(m.keys().filter(|name| !o.contains_key(*name))) {
            let sides = [v.get(name), m.get(name), o.get(name)];
            let [base, mine, theirs] = sides;
            let decision = match (base, mine, theirs) {
                (Some(v), Some(m), None) if !m.is_same(*v) => Some((MergeKind::Conflict, conflicts.choice())),
                _ => policy.classify(base, mine, theirs, |a, b| a.is_same(*b)),
            };
            if let Some((kind, choice)) = decision {
                let values = sides.map(|item| item.map(|entry| entry.text()));
                let target = format!("{} → {name}", list.name());
                let detail = values[2].as_ref().or(values[1].as_ref()).cloned().unwrap_or_default();
                items.push((kind, choice, Row::new(target, detail, values, Part::Entry(list, name.into()))));
            }
        }
    }
    items
}

pub(super) fn compare(target: &mut Target, base: Option<&Material>, args: &Analyse) -> Vec<Difference<Part>> {
    let mine = target.mine.as_ref().map(|file| file.material.as_ref());
    let theirs = target.theirs.as_ref().map(|file| file.material.as_ref());
    let conflicts = match args.conflicts {
        MergeConflicts::AskEach => MergeConflicts::KeepMine,
        other => other,
    };
    let policy = Policy { conflicts, ..Policy::of(args, true) };
    let Some((kind, choice)) = policy.classify(base, mine, theirs, Material::is_same) else {
        return vec![];
    };
    target.included = !target.name_taken;
    if let (Some(mine), Some(theirs), MergeKind::Conflict) = (mine, theirs, kind) {
        let items = entries(base, mine, theirs, conflicts);
        let shader_conflict = items.iter().any(|(kind, _, row)| {
            *kind == MergeKind::Conflict && matches!(row.change, Part::Header(Field::ShaderPath))
        });
        target.reason = if [base, Some(mine), Some(theirs)].into_iter().flatten().any(repeated) {
            Some("MAT_Merge_Reason_RepeatedNames")
        } else if shader_conflict {
            Some("MAT_Merge_Reason_ShaderChanged")
        } else {
            target.can_combine = true;
            if items.iter().any(|(kind, _, _)| *kind == MergeKind::Conflict) {
                target.included &= args.conflicts != MergeConflicts::AskEach;
                target.reason =
                    Some(if base.is_none() { "MAT_Merge_Reason_BothAdded" } else { "MAT_Merge_Reason_BothChanged" });
            }
            return items;
        };
    } else if kind == MergeKind::Conflict {
        target.reason = Some("MAT_Merge_Reason_DeletedByMe");
    } else if kind == MergeKind::Removed && mine.zip(base).is_some_and(|(m, v)| !m.is_same(v)) {
        target.reason = Some("MAT_Merge_Reason_ChangedByMe");
    }
    let values = [base, mine, theirs].map(|file| file.map(describe));
    let detail = values[2].as_ref().or(values[1].as_ref()).cloned().unwrap_or_default();
    vec![(kind, choice, Row::new(target.file().name(), detail, values, Part::Whole))]
}

/// The MATBIN keys of entries copied into a material follow their names.
fn keyed(entry: EntryRef<'_>) -> Entry {
    let mut result = entry.to_owned();
    match &mut result {
        Entry::Sampler(sampler) => sampler.key = key_of(&sampler.r#type),
        Entry::MatbinParam(param) => param.key = key_of(&param.name),
        _ => {}
    }
    result
}

pub(super) fn result(group: &Group) -> Option<Material> {
    let target = &group.of.target;
    let theirs = &*target.theirs.as_ref()?.material;
    if target.mode != Mode::Merge {
        return Some(theirs.clone());
    }
    let taken = group.items.iter().filter(|item| item.choice == MergeChoice::Theirs).map(|item| &item.of.change);
    taken.clone().next()?;
    if !target.can_combine {
        return Some(theirs.clone());
    }
    let mut result = (*target.mine.as_ref()?.material).clone();
    for part in taken.clone() {
        if let Part::Header(field) = part {
            let value = header(theirs, *field)?;
            for change in result.text_changes(*field, &value) {
                result.change(&change)?;
            }
        }
    }
    for list in [EntryList::Params, theirs.texture_list()] {
        let names: HashSet<_> = taken
            .clone()
            .filter_map(|part| match part {
                Part::Entry(kind, name) if *kind == list => Some(name.as_str()),
                _ => None,
            })
            .collect();
        if names.is_empty() {
            continue;
        }
        let incoming: IndexMap<_, _> = theirs.list(list).map(|entry| (entry.name(), entry)).collect();
        for index in (0..result.len(list)?).rev() {
            let name = result.entry(list, index)?.name();
            if names.contains(name) {
                let change = match incoming.get(name) {
                    Some(entry) => Change::Replace(list, index, keyed(*entry)),
                    None => Change::Remove(list, index),
                };
                result.change(&change)?;
            }
        }
        let mut next = 0;
        for (name, entry) in incoming {
            let present = result.list(list).position(|entry| entry.name() == name);
            if let Some(index) = present {
                next = index + 1;
            } else if names.contains(name) {
                result.change(&Change::Insert(list, next, keyed(entry)))?;
                next += 1;
            }
        }
    }
    Some(result)
}
