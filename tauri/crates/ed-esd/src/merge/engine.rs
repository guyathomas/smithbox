//! Three-way merge of one ESD. Machine and state identity is the numeric ID in the script.
//! Arena IDs are local to a snapshot and never escape into a plan.
use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_core::merge::editor::{Difference, Policy, Row};
use sb_core::merge::{MergeChoice, MergeKind};

use super::ids;
use super::lists::{Guard, Lists};
use crate::esd_core::catalog::KindCatalog;
use crate::esd_core::compare::{same_file, same_header, Comparison, Renumbering};
use crate::esd_core::layout::machine_label;
use crate::esd_core::{EsdModel, Machine, StateId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Level {
    File,
    Properties,
    Machine(i64),
    State(i64, i64),
    Merged(i64, i64),
    Hunk(i64, i64, usize),
}

impl Level {
    pub fn label(self) -> String {
        match self {
            Self::Properties => "Properties".into(),
            Self::File => "ESD".into(),
            Self::Machine(mid) => machine_label(mid),
            Self::State(mid, sid) | Self::Merged(mid, sid) => format!("{} → {sid}", machine_label(mid)),
            Self::Hunk(mid, sid, n) => format!("{} → {sid} → #{}", machine_label(mid), n + 1),
        }
    }
}

#[derive(Clone)]
pub(super) struct Change {
    pub level: Level,
    pub kind: MergeKind,
    pub duplicate_slots: Vec<i64>,
    pub fix_slots: bool,
}

impl Change {
    fn new(level: Level, kind: MergeKind) -> Self {
        Self { level, kind, duplicate_slots: vec![], fix_slots: false }
    }
}

pub(super) struct Script {
    pub name: String,
    pub base: Option<Arc<EsdModel>>,
    pub mine: Option<Arc<EsdModel>>,
    pub other: Option<Arc<EsdModel>>,
    pub ids: Renumbering,
    pub catalog: Option<Arc<KindCatalog>>,
}

impl Script {
    pub fn entry_ids(&self) -> HashSet<i64> {
        [&self.base, &self.mine, &self.other]
            .into_iter()
            .flatten()
            .flat_map(|file| file.machines().keys().copied())
            .collect()
    }
    pub fn state(model: &EsdModel, mid: i64, sid: i64) -> Option<StateId> {
        model.machine(mid)?.get(&sid).copied()
    }
}

pub(super) struct Compared {
    pub script: Arc<Script>,
    pub items: Vec<Difference<Change>>,
    pub warnings: Vec<String>,
}

fn describe(model: &EsdModel, level: Level) -> Option<String> {
    match level {
        Level::File => Some(format!("{} machines", model.machines().len())),
        Level::Properties => Some(format!(
            "{} · {} · {:X} {:X} {:X} {:X}",
            model.header.name.as_deref().unwrap_or("—"),
            model.header.dark_souls_count,
            model.header.unk70,
            model.header.unk74,
            model.header.unk78,
            model.header.unk7c
        )),
        Level::Machine(mid) => Some(format!("{} states", model.machine(mid)?.len())),
        Level::State(mid, sid) | Level::Merged(mid, sid) | Level::Hunk(mid, sid, _) => {
            let state = &model[Script::state(model, mid, sid)?];
            Some(format!(
                "entry {} · while {} · exit {} · conditions {}",
                state.entry.len(),
                state.during.len(),
                state.exit.len(),
                state.conditions.len()
            ))
        }
    }
}

struct Review<'a> {
    script: &'a Script,
    items: Vec<Difference<Change>>,
    policy: Policy,
    lists: bool,
    suggested: i64,
}

impl Review<'_> {
    fn row(&mut self, level: Level, kind: MergeKind, reason: &str) -> &mut Row<Change> {
        let values = [&self.script.base, &self.script.mine, &self.script.other]
            .map(|file| file.as_deref().and_then(|file| describe(file, level)));
        let choice = match kind {
            MergeKind::Added if !self.policy.additions => MergeChoice::Mine,
            MergeKind::Removed if !self.policy.removals || reason == "Changed_By_Me" => MergeChoice::Mine,
            MergeKind::Conflict => self.policy.conflicts.choice(),
            _ => MergeChoice::Theirs,
        };
        let detail = if reason.is_empty() {
            values[2].as_deref().or(values[1].as_deref()).unwrap_or_default().to_owned()
        } else {
            reason.to_owned()
        };
        let row = Row::new(level.label(), detail, values, Change::new(level, kind));
        self.items.push((kind, choice, row));
        &mut self.items.last_mut().expect("pushed one row").2
    }

    fn machines(&mut self, v: Option<&EsdModel>, m: &EsdModel, o: &EsdModel) {
        let ids = &self.script.ids;
        if let Some((kind, _)) =
            self.policy.classify(v.map(|v| &v.header), Some(&m.header), Some(&o.header), same_header)
        {
            let detail = match (kind, v) {
                (MergeKind::Conflict, None) => "Both_Added",
                (MergeKind::Conflict, Some(_)) => "Both_Changed",
                _ => "",
            };
            self.row(Level::Properties, kind, detail);
        }
        for (&mid, other) in o.machines() {
            let level = Level::Machine(mid);
            let base = v.and_then(|file| file.machine(mid));
            let new = ids.machine(mid);
            if new != mid {
                self.row(level, MergeKind::Added, &format!("→ {}", machine_label(new)));
                continue;
            }
            let Some(mine) = m.machine(mid) else {
                if let Some((v, base)) = v.zip(base) {
                    if !Comparison::renumbered(v, o, ids, mid).machine(base, other) {
                        self.row(level, MergeKind::Conflict, "Deleted_Changed");
                    }
                } else {
                    self.row(level, MergeKind::Added, "");
                }
                continue;
            };
            if Comparison::renumbered(m, o, ids, mid).machine(mine, other) {
                continue;
            }
            if v.is_some() && base.is_none() {
                let movable = ids::entry(mid) && ids::uncalled(o, mid);
                let suggestion = self.suggested;
                let row = self.row(level, MergeKind::Conflict, "Both_Added");
                if movable {
                    row.new_id = Some(String::new());
                    if ids::entry(suggestion) {
                        row.detail.push_str(&format!(" · New ID: {suggestion}"));
                        self.suggested += 1;
                    }
                }
                continue;
            }
            if v.zip(base).is_some_and(|(v, base)| Comparison::renumbered(v, o, ids, mid).machine(base, other)) {
                continue;
            }
            self.states(mid, v, m, o, mine, other);
        }
        if let Some(v) = v.filter(|_| self.policy.whole) {
            for (&mid, base) in v.machines() {
                if o.machine(mid).is_some() {
                    continue;
                }
                let Some(mine) = m.machine(mid) else { continue };
                let reason = if Comparison::new(v, m).machine(base, mine) { "" } else { "Changed_By_Me" };
                self.row(Level::Machine(mid), MergeKind::Removed, reason);
            }
        }
    }

    fn states(&mut self, mid: i64, v: Option<&EsdModel>, m: &EsdModel, o: &EsdModel, mine: &Machine, other: &Machine) {
        let ids = &self.script.ids;
        let mut guard = None;
        for (&sid, &os) in other {
            let level = Level::State(mid, sid);
            let new = ids.state(mid, sid);
            if new != sid {
                self.row(level, MergeKind::Added, &format!("→ {new}"));
                continue;
            }
            let base = v.and_then(|v| Some((v, Script::state(v, mid, sid)?)));
            if base.is_some_and(|(v, vs)| Comparison::renumbered(v, o, ids, mid).state(vs, os)) {
                continue;
            }
            let Some(&ms) = mine.get(&sid) else {
                if base.is_some() {
                    self.row(level, MergeKind::Conflict, "Deleted_Changed");
                } else {
                    self.row(level, MergeKind::Added, "");
                }
                continue;
            };
            if Comparison::renumbered(m, o, ids, mid).state(ms, os) {
                continue;
            }
            let Some((v, vs)) = base else {
                self.row(level, MergeKind::Conflict, "Both_Added");
                continue;
            };
            if Comparison::new(v, m).state(vs, ms) {
                self.row(level, MergeKind::Changed, "");
                continue;
            }
            if !self.lists {
                self.row(level, MergeKind::Conflict, "Both_Changed");
                continue;
            }
            let models = [v, m, o];
            let states = [vs, ms, os];
            let guard = guard.get_or_insert_with(|| Guard::new(models, ids, mid, self.script.catalog.as_deref()));
            let merged = Lists::compare(models, states, ids, mid)
                .and_then(|lists| Ok((guard.check(sid, states, &lists)?, lists)));
            match merged {
                Err(reason) => {
                    self.row(level, MergeKind::Conflict, reason);
                }
                Ok((None, _)) => {}
                Ok((Some(duplicates), lists)) => {
                    let label = format!("Merge lists · {} conflicts", lists.hunks.len());
                    let row = self.row(Level::Merged(mid, sid), MergeKind::Changed, &label);
                    row.change.duplicate_slots = duplicates;
                    for (index, hunk) in lists.hunks.into_iter().enumerate() {
                        let row = self.row(Level::Hunk(mid, sid, index), MergeKind::Conflict, "Both_Changed");
                        row.name.push_str(&format!(" ({})", hunk.path));
                        row.values = hunk.values.map(Some);
                    }
                }
            }
        }
        if let Some(v) = v.filter(|_| self.policy.whole) {
            let Some(base) = v.machine(mid) else { return };
            for (&sid, &vs) in base {
                if other.contains_key(&sid) {
                    continue;
                }
                let Some(&ms) = mine.get(&sid) else { continue };
                let reason = if Comparison::new(v, m).state(vs, ms) { "" } else { "Changed_By_Me" };
                self.row(Level::State(mid, sid), MergeKind::Removed, reason);
            }
        }
    }
}

pub(super) fn compare(
    name: String,
    base: Option<Arc<EsdModel>>,
    mine: Option<Arc<EsdModel>>,
    other: Option<Arc<EsdModel>>,
    catalog: Option<Arc<KindCatalog>>,
    policy: Policy,
    lists: bool,
) -> Result<Compared> {
    let mut warnings = vec![];
    let mut ids = Renumbering::default();
    let mut base = base;
    if let (Some(m), Some(o)) = (&mine, &other) {
        if m.header.long_format != o.header.long_format {
            return Err(AppError::invalid("ESD format mismatch"));
        }
        if let Some(v) = &base {
            if m.header.long_format != v.header.long_format {
                warnings.push("Vanilla_Unreadable".to_owned());
                base = None;
            } else {
                ids = ids::prepare(v, m, o);
            }
        }
    }
    let script = Arc::new(Script { name, base, mine, other, ids, catalog });
    let suggested = script.entry_ids().into_iter().filter(|&id| ids::entry(id)).max().unwrap_or(999) + 1;
    let mut review = Review { script: &script, items: vec![], policy, lists, suggested };
    match (script.base.as_deref(), script.mine.as_deref(), script.other.as_deref()) {
        (v, Some(m), Some(o)) => review.machines(v, m, o),
        (None, None, Some(_)) => {
            review.row(Level::File, MergeKind::Added, "");
        }
        (Some(v), None, Some(o)) if !same_file(v, o) => warnings.push("Mine_Missing".into()),
        (Some(v), Some(m), None) if policy.whole => {
            review.row(Level::File, MergeKind::Removed, if same_file(v, m) { "" } else { "Changed_By_Me" });
        }
        _ => {}
    }
    let items = review.items;
    Ok(Compared { script, items, warnings })
}
