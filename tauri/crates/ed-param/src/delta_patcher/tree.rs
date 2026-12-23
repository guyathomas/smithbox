//! What of a patch is written or applied (`ParamDeltaPatchTree.cs`): a switch for each param, group, row and field. A patch
//! can have millions of fields, so they are kept only where a row is on in part, and the page reads the lines it shows.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use sb_settings::Localization;

use super::patch::{DeltaPatch, DeltaState, FieldDelta, GroupDelta, ParamDelta, RowDelta};

/// A patch and what of it is on. A line is named by its number in the tree with everything open.
#[derive(Debug, Clone)]
pub struct PatchTree {
    patch: Arc<DeltaPatch>,
    params: Vec<ParamNode>,
    /// The fields that are off in rows that are on in part.
    off: HashSet<u32>,
    open: HashSet<u32>,
    count: u32,
}

#[derive(Debug, Clone)]
struct ParamNode {
    line: u32,
    /// The groups, then the rows.
    children: Vec<Child>,
}

/// A group or a row.
#[derive(Debug, Clone, Copy)]
struct Child {
    line: u32,
    /// What can be switched in it: its fields. One for a group, which is applied as a whole, and for a row without fields.
    switches: u32,
    on: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    Off,
    On,
    /// Some of what is in it is on.
    Mixed,
}

/// What a line is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Node {
    Param(usize),
    Child(usize, usize),
    Field(usize, usize, usize),
    GroupRow(usize, usize, usize),
    GroupField(usize, usize, usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// `None` for the rows and fields of a group.
    pub switch: Option<Switch>,
    pub depth: u8,
    /// `None` when there is nothing in it.
    pub open: Option<bool>,
    pub is_group: bool,
}

fn group_lines(group: &GroupDelta) -> u32 {
    group.rows.iter().map(|row| 1 + row.fields.len() as u32).sum()
}

impl Child {
    fn switch(&self) -> Switch {
        match self.on {
            0 => Switch::Off,
            on if on == self.switches => Switch::On,
            _ => Switch::Mixed,
        }
    }
}

impl PatchTree {
    /// Everything is on.
    pub fn new(patch: Arc<DeltaPatch>) -> Self {
        let mut line = 0;
        let mut next = |inside: u32| {
            let own = line;
            line += 1 + inside;
            own
        };
        let mut params = Vec::with_capacity(patch.params.len());
        for param in &patch.params {
            let own = next(0);
            let mut children = Vec::with_capacity(param.groups.len() + param.rows.len());
            children.extend(param.groups.iter().map(|group| Child {
                line: next(group_lines(group)),
                switches: 1,
                on: 1,
            }));
            children.extend(param.rows.iter().map(|row| {
                let fields = row.fields.len() as u32;
                Child { line: next(fields), switches: fields.max(1), on: fields.max(1) }
            }));
            params.push(ParamNode { line: own, children });
        }
        Self { patch, params, off: HashSet::new(), open: HashSet::new(), count: line }
    }

    /// How many lines there are with everything open.
    pub fn count(&self) -> u32 {
        self.count
    }

    fn node(&self, line: u32) -> Option<Node> {
        if line >= self.count {
            return None;
        }
        let p = self.params.partition_point(|param| param.line <= line).checked_sub(1)?;
        let param = &self.params[p];
        if param.line == line {
            return Some(Node::Param(p));
        }
        let c = param.children.partition_point(|child| child.line <= line).checked_sub(1)?;
        let Some(mut inside) = (line - param.children[c].line).checked_sub(1).map(|inside| inside as usize) else {
            return Some(Node::Child(p, c));
        };
        let Some(group) = self.patch.params[p].groups.get(c) else { return Some(Node::Field(p, c, inside)) };
        for (r, row) in group.rows.iter().enumerate() {
            match inside.checked_sub(1) {
                None => return Some(Node::GroupRow(p, c, r)),
                Some(field) if field < row.fields.len() => return Some(Node::GroupField(p, c, r, field)),
                Some(field) => inside = field - row.fields.len(),
            }
        }
        None
    }

    /// The row of a child that isn't a group.
    fn row(&self, param: usize, child: usize) -> &RowDelta {
        let param = &self.patch.params[param];
        &param.rows[child - param.groups.len()]
    }

    /// The lines to show: those whose branches are open.
    pub fn shown(&self) -> Vec<u32> {
        let mut lines = Vec::new();
        for (param, node) in self.patch.params.iter().zip(&self.params) {
            lines.push(node.line);
            if !self.open.contains(&node.line) {
                continue;
            }
            for (c, child) in node.children.iter().enumerate() {
                lines.push(child.line);
                if !self.open.contains(&child.line) {
                    continue;
                }
                let Some(group) = param.groups.get(c) else {
                    let fields = param.rows[c - param.groups.len()].fields.len() as u32;
                    lines.extend(child.line + 1..=child.line + fields);
                    continue;
                };
                let mut line = child.line + 1;
                for row in &group.rows {
                    let last = line + row.fields.len() as u32;
                    lines.push(line);
                    if self.open.contains(&line) {
                        lines.extend(line + 1..=last);
                    }
                    line = last + 1;
                }
            }
        }
        lines
    }

    /// `None` when there is no such line.
    pub fn line(&self, line: u32, words: &Localization) -> Option<Line> {
        let node = self.node(line)?;
        let field = |field: &FieldDelta| format!("{}: {}", field.field, field.value);
        let (text, switch, depth, inside) = match node {
            Node::Param(p) => {
                let param = &self.patch.params[p];
                (param.name.clone(), Some(self.param_switch(p)), 0, self.params[p].children.len())
            }
            Node::Child(p, c) => {
                let switch = Some(self.params[p].children[c].switch());
                match self.patch.params[p].groups.get(c) {
                    Some(group) => {
                        let state = state_text(group.state, words);
                        let text = words.format(
                            "PARAM_DeltaPatcher_Preview_Group_Display_Name",
                            &[&state, &group.id, &group.rows.len()],
                        );
                        (text, switch, 1, group.rows.len())
                    }
                    None => {
                        let row = self.row(p, c);
                        let (state, name) = (state_text(row.state, words), row.name.as_deref().unwrap_or_default());
                        let text =
                            words.format("PARAM_DeltaPatcher_Preview_Row_Display_Name", &[&state, &row.id, &name]);
                        (text, switch, 1, row.fields.len())
                    }
                }
            }
            Node::Field(p, c, f) => (field(self.row(p, c).fields.get(f)?), Some(self.field_switch(p, c, line)), 2, 0),
            Node::GroupRow(p, c, r) => {
                let row = &self.patch.params[p].groups[c].rows[r];
                let name = row.name.as_deref().unwrap_or_default();
                let text = words.format("PARAM_DeltaPatcher_Preview_Group_Row_Display_Name", &[&r, &name]);
                (text, None, 2, row.fields.len())
            }
            Node::GroupField(p, c, r, f) => (field(&self.patch.params[p].groups[c].rows[r].fields[f]), None, 3, 0),
        };
        let open = (inside > 0).then(|| self.open.contains(&line));
        let is_group = matches!(node, Node::Child(p, c) if c < self.patch.params[p].groups.len());
        Some(Line { text, switch, depth, open, is_group })
    }

    fn param_switch(&self, param: usize) -> Switch {
        let children = &self.params[param].children;
        let on = children.iter().filter(|child| child.on > 0).count();
        match on {
            0 => Switch::Off,
            on if on == children.len() => Switch::On,
            _ => Switch::Mixed,
        }
    }

    fn field_switch(&self, param: usize, child: usize, line: u32) -> Switch {
        match self.params[param].children[child].switch() {
            Switch::Mixed if self.off.contains(&line) => Switch::Off,
            Switch::Mixed => Switch::On,
            all => all,
        }
    }

    pub fn expand(&mut self, line: u32, open: bool) {
        if open {
            self.open.insert(line);
        } else {
            self.open.remove(&line);
        }
    }

    /// Switches a line with all that is in it, or everything. What is around it is on while something in it is.
    pub fn switch(&mut self, line: Option<u32>, on: bool) {
        let Some(line) = line else {
            for child in self.params.iter_mut().flat_map(|param| &mut param.children) {
                child.on = if on { child.switches } else { 0 };
            }
            self.off.clear();
            return;
        };
        match self.node(line) {
            Some(Node::Param(p)) => {
                for c in 0..self.params[p].children.len() {
                    self.switch_child(p, c, on);
                }
            }
            Some(Node::Child(p, c)) => self.switch_child(p, c, on),
            Some(Node::Field(p, c, _)) => self.switch_field(p, c, line, on),
            Some(Node::GroupRow(..) | Node::GroupField(..)) | None => {}
        }
    }

    fn fields_of(child: Child) -> std::ops::RangeInclusive<u32> {
        child.line + 1..=child.line + child.switches
    }

    fn switch_child(&mut self, param: usize, child: usize, on: bool) {
        let child = &mut self.params[param].children[child];
        if child.switch() == Switch::Mixed {
            for line in Self::fields_of(*child) {
                self.off.remove(&line);
            }
        }
        child.on = if on { child.switches } else { 0 };
    }

    fn switch_field(&mut self, param: usize, child: usize, line: u32, on: bool) {
        let child = &mut self.params[param].children[child];
        if child.on == 0 {
            self.off.extend(Self::fields_of(*child));
        }
        let is_changed = if on { self.off.remove(&line) } else { child.on > 0 && self.off.insert(line) };
        if is_changed {
            child.on = if on { child.on + 1 } else { child.on - 1 };
        }
        if child.on == 0 {
            for line in Self::fields_of(*child) {
                self.off.remove(&line);
            }
        }
    }

    /// How many params are on, at least in part.
    pub fn params_on(&self) -> usize {
        (0..self.params.len()).filter(|param| self.param_switch(*param) != Switch::Off).count()
    }

    pub fn patch(&self) -> &DeltaPatch {
        &self.patch
    }

    /// Whether everything of a param is on, and all of it says something.
    fn is_whole(&self, param: usize) -> bool {
        let (delta, node) = (&self.patch.params[param], &self.params[param]);
        !node.children.is_empty()
            && node.children.iter().all(|child| child.switch() == Switch::On)
            && delta.rows.iter().all(|row| !row.fields.is_empty() || row.state == DeltaState::Deleted)
    }

    /// What is on of a param, by its index in the patch. `None` when that is nothing. A row without fields that isn't a
    /// deleted one says nothing, so it is left out.
    pub fn enabled(&self, param: usize) -> Option<Cow<'_, ParamDelta>> {
        let (delta, node) = (self.patch.params.get(param)?, self.params.get(param)?);
        if self.is_whole(param) {
            return Some(Cow::Borrowed(delta));
        }
        let (groups, rows) = node.children.split_at(delta.groups.len());
        let groups = delta.groups.iter().zip(groups).filter(|(_, child)| child.on > 0);
        let groups: Vec<_> = groups.map(|(group, _)| group.clone()).collect();
        let row = |(row, child): (&RowDelta, &Child)| {
            let is_on = |line: &u32| match child.switch() {
                Switch::Off => false,
                Switch::On => true,
                Switch::Mixed => !self.off.contains(line),
            };
            let fields = row.fields.iter().zip(child.line + 1..).filter(|(_, line)| is_on(line));
            let fields: Vec<_> = fields.map(|(field, _)| field.clone()).collect();
            let is_kept = !fields.is_empty() || row.state == DeltaState::Deleted && child.on > 0;
            is_kept.then(|| RowDelta { id: row.id, index: row.index, name: row.name.clone(), fields, state: row.state })
        };
        let rows: Vec<_> = delta.rows.iter().zip(rows).filter_map(row).collect();
        let is_empty = groups.is_empty() && rows.is_empty();
        (!is_empty).then(|| Cow::Owned(ParamDelta { name: delta.name.clone(), rows, groups }))
    }

    /// The patch with only what is on (`BuildFilteredPatch`).
    pub fn enabled_patch(&self) -> Cow<'_, DeltaPatch> {
        let DeltaPatch { project_type, param_version, tag, params } = &*self.patch;
        if (0..params.len()).all(|param| self.is_whole(param)) {
            return Cow::Borrowed(&self.patch);
        }
        let params = (0..params.len()).filter_map(|param| self.enabled(param)).map(Cow::into_owned).collect();
        Cow::Owned(DeltaPatch { project_type: *project_type, param_version: *param_version, tag: tag.clone(), params })
    }
}

fn state_text(state: DeltaState, words: &Localization) -> &str {
    words.get(match state {
        DeltaState::Added => "PARAM_DeltaPatcher_Preview_Row_State_Added",
        DeltaState::Modified => "PARAM_DeltaPatcher_Preview_Row_State_Modified",
        DeltaState::Deleted => "PARAM_DeltaPatcher_Preview_Row_State_Deleted",
        DeltaState::Unknown(_) => "PARAM_DeltaPatcher_Preview_Row_State_Unknown",
    })
}
