//! Three-way comparison of one .tae entry. Entries use the binder ID, animations their ID,
//! and events the two matches against the game's event list (events themselves have no ID).
use std::collections::{BTreeMap, BTreeSet};

use sb_contract::{AppError, Result};
use sb_core::merge::editor::{Difference, Policy, Row};
use sb_core::merge::{MergeChoice, MergeKind};
use sb_scripts::tae::{AnimMiniHeader, Animation, Tae};

use super::events::{self, EventChange};
use crate::tae_data::{
    animations_equal, event_lists_equal, groups_equal, headers_equal, match_events, mini_headers_equal,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Whole,
    Properties,
    Body,
}

#[derive(Clone)]
pub(super) enum Part {
    Header,
    Animation(i64, Section),
    Event(i64, EventChange),
}

pub(super) struct Review<'a> {
    pub name: &'a str,
    pub policy: Policy,
    pub rows: Vec<Difference<Part>>,
    pub problems: Vec<String>,
}

pub(super) fn compatible(a: &Tae, b: &Tae) -> bool {
    a.big_endian == b.big_endian && a.format == b.format
}

pub(super) fn same(a: &Tae, b: &Tae) -> bool {
    compatible(a, b)
        && headers_equal(a, b)
        && a.animations.len() == b.animations.len()
        && a.animations.iter().zip(&b.animations).all(|(x, y)| x.id == y.id && animations_equal(x, y))
}

fn properties(a: &Animation, b: &Animation) -> bool {
    mini_headers_equal(&a.mini_header, &b.mini_header) && a.anim_file_name == b.anim_file_name
}

fn body(a: &Animation, b: &Animation) -> bool {
    event_lists_equal(&a.events, &b.events) && groups_equal(a, b)
}

fn prefix(base: &Animation, side: &Animation) -> bool {
    side.event_groups.len() >= base.event_groups.len()
        && base.event_groups.iter().zip(&side.event_groups).all(|(a, b)| {
            a.group_type == b.group_type
                && a.cutscene_entity.clone().unwrap_or_default() == b.cutscene_entity.clone().unwrap_or_default()
                && a.raw_group_data.as_deref().unwrap_or_default() == b.raw_group_data.as_deref().unwrap_or_default()
        })
}

fn header(tae: &Tae) -> String {
    format!(
        "ID {} · bank {} · {} · {} · {:02X?}",
        tae.id,
        tae.event_bank,
        tae.skeleton_name.as_deref().unwrap_or("—"),
        tae.sib_name.as_deref().unwrap_or("—"),
        tae.flags
    )
}

fn describe(animation: &Animation, part: Section) -> String {
    if part == Section::Properties {
        return match &animation.mini_header {
            AnimMiniHeader::Standard(h) => format!(
                "loop {} · {} · import {} · delay {}",
                h.is_loop_by_default,
                animation.anim_file_name,
                if h.imports_hkx { h.import_hkx_source_anim_id.to_string() } else { "—".into() },
                h.allow_delay_load
            ),
            AnimMiniHeader::ImportOtherAnim { import_from_anim_id, .. } => format!("imports {import_from_anim_id}"),
        };
    }
    format!("{} events · {} groups", animation.events.len(), animation.event_groups.len())
}

pub(super) fn reason(kind: MergeKind, base: bool, mine: bool) -> &'static str {
    if kind != MergeKind::Conflict {
        return "";
    }
    if !base {
        "Both_Added"
    } else if !mine {
        "Deleted_Changed"
    } else {
        "Both_Changed"
    }
}

fn index<'a>(file: Option<&'a Tae>, duplicates: &mut BTreeSet<i64>) -> BTreeMap<i64, &'a Animation> {
    let mut entries = BTreeMap::new();
    for a in file.into_iter().flat_map(|f| &f.animations) {
        if entries.insert(a.id, a).is_some() {
            duplicates.insert(a.id);
        }
    }
    entries
}

pub(super) fn compare<'a>(
    name: &'a str,
    vanilla: Option<&Tae>,
    mine: &Tae,
    other: &Tae,
    policy: Policy,
) -> Result<Review<'a>> {
    if !compatible(mine, other) {
        return Err(AppError::invalid(format!("{name}: Format_Mismatch")));
    }
    let mut result = Review { name, policy, rows: vec![], problems: vec![] };
    let base = vanilla.filter(|v| compatible(v, mine));
    if vanilla.is_some() && base.is_none() {
        result.problems.push(format!("{name}: Vanilla_Unreadable"))
    }
    let files = [base, Some(mine), Some(other)];
    if let Some((kind, choice)) = policy.classify(base, Some(mine), Some(other), headers_equal) {
        let reason = reason(kind, base.is_some(), true);
        let row = Row::new(format!("{name} → (header)"), reason, files.map(|f| f.map(header)), Part::Header);
        result.rows.push((kind, choice, row));
    }
    let mut duplicates = BTreeSet::new();
    let [v, m, o] = files.map(|file| index(file, &mut duplicates));
    result.problems.extend(duplicates.iter().map(|id| format!("{name} → {id}: Duplicate_Animation")));
    let ids: BTreeSet<_> = m.keys().chain(o.keys()).copied().collect();
    for &id in ids.difference(&duplicates) {
        let parts = [v.get(&id).copied(), m.get(&id).copied(), o.get(&id).copied()];
        let [base, local, incoming] = parts;
        let Some((kind, choice)) = policy.classify(base, local, incoming, animations_equal) else { continue };
        let [Some(v), Some(m), Some(o)] = parts else {
            let detail = if kind == MergeKind::Removed && base.zip(local).is_some_and(|(a, b)| !animations_equal(a, b))
            {
                "Changed_By_Me"
            } else {
                reason(kind, base.is_some(), local.is_some())
            };
            let values = parts.map(|side| side.map(|a| describe(a, Section::Whole)));
            let row = Row::new(format!("{name} → {id}"), detail, values, Part::Animation(id, Section::Whole));
            result.rows.push((kind, choice, row));
            continue;
        };
        result.parts([v, m, o]);
    }
    Ok(result)
}

impl Review<'_> {
    fn parts(&mut self, [v, m, o]: [&Animation; 3]) {
        let id = m.id;
        let label = format!("{} → {id}", self.name);
        let mut add = |section, kind, choice, detail: &str| {
            let part = if section == Section::Properties { "properties" } else { "events" };
            let row = Row::new(
                format!("{label} → ({part})"),
                detail,
                [v, m, o].map(|side| Some(describe(side, section))),
                Part::Animation(id, section),
            );
            self.rows.push((kind, choice, row));
        };
        if let Some((kind, choice)) = self.policy.classify(Some(v), Some(m), Some(o), properties) {
            add(Section::Properties, kind, choice, reason(kind, true, true));
        }
        if body(o, m) || body(o, v) {
            return;
        }
        let unchanged = body(m, v);
        if !prefix(v, m) || !prefix(v, o) {
            if unchanged {
                add(Section::Body, MergeKind::Changed, MergeChoice::Theirs, "");
            } else {
                add(Section::Body, MergeKind::Conflict, self.policy.conflicts.choice(), "Groups_Changed");
            }
            return;
        }
        // MatchEvents uses a quadratic table. Very divergent lists still allow a whole-body choice.
        if [m, o].iter().any(|side| (v.events.len() + 1).saturating_mul(side.events.len() + 1) > 16_000_000) {
            add(Section::Body, MergeKind::Conflict, self.policy.conflicts.choice(), "Too_Many_Events");
            return;
        }
        let incoming = match_events(&o.events, &v.events);
        if unchanged && incoming.removed.is_empty() {
            add(Section::Body, MergeKind::Changed, MergeChoice::Theirs, "");
            return;
        }
        events::compare(self, [v, m, o], incoming);
    }
}
