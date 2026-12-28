//! Match by id, disambiguate versions by the binders they share, and compare
//! membership separately from the contents of an effect.
use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, OnceLock};

use sb_contract::{Result, TaskContext};
use sb_core::merge::editor::{Difference, EditorAnalysis, Policy, Row};
use sb_core::merge::{MergeChoice, MergeKind};
use sb_settings::Localization;

use super::effect::{self, Uses};
use super::side::{Resource, Side, Version};
use super::source::Context;
use super::{Effects, Target};
use crate::core::RecordState;

#[derive(Clone)]
pub(super) struct Delta {
    pub id: i32,
    pub loaded: Arc<OnceLock<Result<Arc<sb_fxmodel::fx_model::FxEffect>>>>,
    pub base: Option<Version>,
    pub mine: Option<Version>,
    pub other: Option<Version>,
    pub membership: bool,
    pub mismatch: bool,
    pub add: BTreeSet<String>,
    pub remove: BTreeSet<String>,
    pub missing: BTreeSet<String>,
    pub removals: bool,
    pub destination: String,
    pub uses: Uses,
    pub record: RecordState,
}

impl Delta {
    pub fn accepts_destination(&self) -> bool {
        (self.mine.is_none() || self.mismatch) && self.other.as_ref().is_some_and(|v| v.binders.is_empty())
    }

    pub fn chooses_removals(&self) -> bool {
        !self.remove.is_empty() && (!self.membership || !self.add.is_empty())
    }

    pub fn takes_list(&self) -> bool {
        let incoming = self.other.as_ref().and_then(|v| v.list.as_ref());
        let base = self.base.as_ref().and_then(|v| v.list.as_ref());
        let mine = self.mine.as_ref().and_then(|v| v.list.as_ref());
        incoming.is_some() && incoming != mine && mine == base
    }
}

#[derive(Clone)]
pub(super) struct Import {
    pub resource: Resource,
    pub path: sb_project::vfs::VfsPath,
    pub loaded: Arc<OnceLock<super::resources::Loaded>>,
}

#[derive(Clone)]
pub(super) enum Change {
    Effect(Box<Delta>),
    Resource(Import),
}

fn match_version(versions: &[Version], keys: &BTreeSet<String>) -> Option<usize> {
    let mut best = None;
    let mut count = 0;
    for (index, version) in versions.iter().enumerate() {
        let overlap = version.binders.intersection(keys).count();
        if overlap > count {
            best = Some(index);
            count = overlap;
        }
    }
    best
}

struct Copies<'a> {
    base: Option<&'a Version>,
    mine: Option<&'a Version>,
    other: Option<&'a Version>,
    mismatch: bool,
}

fn matches<'a>([base, mine, other]: [&'a Side; 3], id: i32) -> Vec<Copies<'a>> {
    let [base, mine, other] = [base, mine, other].map(|side| side.copies(id));
    if [base, mine, other].iter().all(|v| v.len() <= 1) {
        return vec![Copies { base: base.first(), mine: mine.first(), other: other.first(), mismatch: false }];
    }
    let mut result = Vec::new();
    let mut held = HashSet::new();
    let mut seen = HashSet::new();
    for entry in other {
        let best = |versions: &[Version]| {
            match_version(versions, &entry.binders).or_else(|| (versions.len() == 1).then_some(0))
        };
        let v = best(base);
        let m = best(mine);
        let duplicate = v.is_some_and(|i| !seen.insert(i)) | m.is_some_and(|i| !held.insert(i));
        let ambiguous = entry.binders.is_empty() && (base.len() > 1 || mine.len() > 1);
        result.push(Copies {
            base: v.map(|i| &base[i]),
            mine: m.map(|i| &mine[i]),
            other: Some(entry),
            mismatch: duplicate || ambiguous || (m.is_none() && !mine.is_empty()),
        });
    }
    for (i, v) in base.iter().enumerate().filter(|(i, _)| !seen.contains(i)) {
        let m = match_version(mine, &v.binders);
        if m.is_some_and(|index| !held.insert(index)) {
            continue;
        }
        result.push(Copies { base: Some(&base[i]), mine: m.map(|i| &mine[i]), other: None, mismatch: false });
    }
    result
}

struct Work<'a> {
    ctx: &'a Arc<Context>,
    sides: [&'a Side; 3],
    policy: Policy,
    words: Arc<Localization>,
}

impl Work<'_> {
    fn classify(&self, id: i32, copies: Copies<'_>) -> Option<Difference<Change>> {
        let [_, _, theirs] = self.sides;
        let Copies { base, mine, other, mismatch } = copies;
        let same = |a: &Version, b: &Version| effect::same(&self.ctx.format, &a.bytes, &b.bytes);
        let empty = BTreeSet::new();
        let held = mine.map_or(&empty, |v| &v.binders);
        let was = base.map_or(&empty, |v| &v.binders);
        let incoming = other.map_or(&empty, |v| &v.binders);
        let mut add = BTreeSet::new();
        let mut missing = BTreeSet::new();
        for binder in incoming {
            if !self.ctx.binders.contains_key(binder) {
                missing.insert(binder.clone());
            } else if !was.contains(binder) && !held.contains(binder) {
                add.insert(binder.clone());
            }
        }
        let mut remove = BTreeSet::new();
        if self.policy.whole {
            for b in was.intersection(held) {
                if theirs.binders.contains_key(b) && !incoming.contains(b) {
                    remove.insert(b.clone());
                }
            }
        }
        let mut reason = "";
        let mut membership = false;
        let mut removals = self.policy.removals;
        let take = |yes| if yes { MergeChoice::Theirs } else { MergeChoice::Mine };
        let (kind, choice) = if mismatch {
            reason = "Version_Mismatch";
            (MergeKind::Conflict, self.policy.conflicts.choice())
        } else if other.is_none() {
            if remove.is_empty() {
                return None;
            }
            removals &= same(mine?, base?);
            membership = true;
            let kind = if remove == *held { MergeKind::Removed } else { MergeKind::Changed };
            (kind, take(removals))
        } else if let Some((kind, choice)) = self.policy.classify(base, mine, other, same) {
            if kind == MergeKind::Conflict {
                reason = if mine.is_none() {
                    "Deleted_Changed"
                } else if base.is_none() {
                    "Both_Added"
                } else {
                    "Both_Changed"
                };
            }
            (kind, choice)
        } else {
            if mine.is_none() || (add.is_empty() && remove.is_empty() && missing.is_empty()) {
                return None;
            }
            membership = true;
            (MergeKind::Changed, take(!add.is_empty() || (removals && !remove.is_empty())))
        };
        let mut uses = Uses::default();
        let mut record = RecordState::needed(None);
        if let Some(other) = other.filter(|_| !membership) {
            match self.ctx.format.read(&other.bytes, false) {
                Ok(effect) => uses = Uses::of(&effect),
                Err(_) => reason = "Unreadable",
            }
            for ((binder, table_name), table) in &theirs.tables {
                if incoming.contains(binder) {
                    if let (Some(destination), Some(record_bytes)) =
                        (self.ctx.binders.get(binder), table.records().get(&id))
                    {
                        record.keep(&destination.path, table_name, record_bytes.clone());
                    }
                }
            }
        }
        let values = [base, mine, other].map(|v| v.map(Version::description));
        let delta = Delta {
            id,
            loaded: Arc::default(),
            base: base.cloned(),
            mine: mine.cloned(),
            other: other.cloned(),
            membership,
            mismatch,
            add,
            remove,
            missing,
            removals,
            destination: String::new(),
            uses,
            record,
        };
        let label = if !reason.is_empty() {
            format!("FX_Merge_Reason_{reason}")
        } else if membership && kind != MergeKind::Removed {
            "FX_Merge_Kind_Membership".to_owned()
        } else if kind == MergeKind::Removed {
            "FX_Merge_Kind_RemovedByThem".to_owned()
        } else {
            format!("FX_Merge_Kind_{kind:?}")
        };
        let detail = self.words.get(&label);
        let mut row = Row::new(format!("f{id}"), detail, values, Change::Effect(Box::new(delta)));
        if kind == MergeKind::Conflict && reason != "Unreadable" {
            row = row.takes_new_id()
        }
        Some((kind, choice, row))
    }

    fn resources(&self, out: &mut EditorAnalysis<Effects>) {
        let [base, mine, other] = self.sides;
        for (key, r) in &other.resources {
            let v = base.resources.get(key);
            let m = mine.resources.get(key);
            if v.is_some_and(|v| v.digest == r.digest) || m.is_some_and(|m| m.digest == r.digest) {
                continue;
            }
            let (kind, choice) = if m.is_none() {
                (if v.is_none() { MergeKind::Added } else { MergeKind::Changed }, MergeChoice::Theirs)
            } else if v.zip(m).is_some_and(|(v, m)| v.digest == m.digest) {
                (MergeKind::Changed, MergeChoice::Theirs)
            } else {
                (MergeKind::Conflict, self.policy.conflicts.choice())
            };
            let Some(path) = other.binders.get(&r.binder) else { continue };
            let import = Import { resource: r.clone(), path: path.clone(), loaded: Arc::default() };
            let values = [v, m, Some(r)].map(|r| r.map(|item| format!("{} bytes", item.size)));
            let row = Row::new(&r.name, &r.binder, values, Change::Resource(import));
            let include = self.ctx.bring_resources && self.ctx.binders.contains_key(&r.binder);
            let label = format!("{:?} {} · {}", r.kind, r.name, r.binder);
            out.add(label, Target { ctx: self.ctx.clone(), include }, vec![(kind, choice, row)]);
        }
    }

    fn records(&self, out: &mut EditorAnalysis<Effects>) {
        let [base, mine, other] = self.sides;
        let mut seen = HashSet::new();
        for (key, table) in &other.tables {
            for (id, data) in table.records() {
                let before = base.tables.get(key).and_then(|table| table.records().get(id));
                if mine.effects.contains_key(id) && before != Some(data) && seen.insert((id, &key.0)) {
                    out.notice(format!("f{id}: Record_Changed"), &key.0);
                }
            }
        }
    }
}

pub(super) fn compare(
    cx: &TaskContext,
    ctx: &Arc<Context>,
    sides: [&Side; 3],
    policy: Policy,
    out: &mut EditorAnalysis<Effects>,
) -> Result<()> {
    let [base, _, other] = sides;
    let mut ids: BTreeSet<_> = other.effects.keys().copied().collect();
    if policy.whole {
        ids.extend(
            base.effects
                .iter()
                .filter(|(_, versions)| {
                    versions.iter().any(|v| v.binders.iter().any(|b| other.binders.contains_key(b)))
                })
                .map(|(&id, _)| id),
        );
    }
    let work = Work { ctx, sides, policy, words: cx.shared().get::<Localization>() };
    for (i, &id) in ids.iter().enumerate() {
        cx.progress(i, ids.len())?;
        let paired = matches(sides, id);
        let many = paired.len() > 1;
        for (index, copies) in paired.into_iter().enumerate() {
            if let Some(row) = work.classify(id, copies) {
                let label = if many { format!("f{id} ({})", index + 1) } else { format!("f{id}") };
                out.add(label, Target { ctx: ctx.clone(), include: true }, vec![row]);
            }
        }
    }
    work.resources(out);
    work.records(out);
    Ok(())
}
