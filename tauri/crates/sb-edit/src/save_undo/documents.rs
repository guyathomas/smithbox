use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use sb_contract::{DocId, Part, StepId};
use sb_io::encoding::to_lower_invariant;

/// What a document is, whatever its id: the editor that owns it and a name of the editor's choice, such as the path of its
/// file. Case doesn't count, as with files.
#[derive(Debug, Clone)]
pub struct DocKey {
    pub editor: &'static str,
    name: String,
    lower: String,
}

impl DocKey {
    pub fn new(editor: &'static str, name: impl Into<String>) -> Self {
        let name = name.into();
        Self { editor, lower: to_lower_invariant(&name), name }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl PartialEq for DocKey {
    fn eq(&self, other: &Self) -> bool {
        (self.editor, &self.lower) == (other.editor, &other.lower)
    }
}

impl Eq for DocKey {}

impl Hash for DocKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.editor, &self.lower).hash(state);
    }
}

/// When a document counts as unsaved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnsavedRule {
    /// When it differs from its file: undoing back to the saved state makes it clean again (`UndoEditState.cs`).
    #[default]
    Differs,
    /// After any edit, undo or redo until it is saved (`EditState.cs`).
    AnyEdit,
}

/// The state a document is in, as a number. Every edit leads to a new one, and an undo back to the one before it.
#[derive(Debug, Default)]
pub(super) struct DocState {
    /// The state before each step that can be undone. Several histories can change one document, so this isn't the order
    /// of any one of them.
    undo: Vec<(StepId, u64)>,
    last: u64,
    current: u64,
    saved: u64,
    rule: UnsavedRule,
}

impl DocState {
    fn fresh(&mut self) {
        self.last += 1;
        self.current = self.last;
    }

    /// Done or redone. A redo can't be told from a new edit, as in C#.
    pub fn done(&mut self, step: StepId) {
        if self.rule == UnsavedRule::Differs {
            self.undo.push((step, self.current));
        }
        self.fresh();
    }

    pub fn undone(&mut self, step: StepId) {
        match self.undo.pop() {
            Some((top, before)) if top == step => self.current = before,
            // Not the latest step of this document: that leads to a state it never had. The latest may belong to another
            // history, or was dropped with another document, and what it did is still there
            _ => self.changed(),
        }
    }

    /// Independent edits can share a file, e.g. two scripts in one binder.
    /// Keep the state before the skipped sequence, then record each new
    /// combination of values with a fresh mark. If another history, save
    /// reset or dropped step intervened we must conservatively stay dirty.
    pub fn undone_before(&mut self, step: StepId, later: &[StepId]) {
        let Some(index) = self.undo.len().checked_sub(later.len() + 1) else {
            return self.changed();
        };
        let recorded = self.undo[index..].iter().map(|(id, _)| *id);
        if !recorded.eq(std::iter::once(step).chain(later.iter().copied())) {
            return self.changed();
        }
        self.current = self.undo[index].1;
        self.undo.truncate(index);
        for next in later {
            self.done(*next);
        }
    }

    /// Changed by something that is no step.
    pub fn changed(&mut self) {
        self.undo.clear();
        self.fresh();
    }

    pub fn is_unsaved(&self) -> bool {
        self.current != self.saved
    }

    /// When serialising: what to give to [`end_save`](Self::end_save).
    pub fn begin_save(&self) -> u64 {
        self.current
    }

    /// The file now holds that state. Later edits stay unsaved.
    pub fn end_save(&mut self, state: u64) {
        self.saved = state;
    }

    /// Only some of its files hold that state. Undoing back to the last save doesn't bring the others back, so nothing but a
    /// save makes it clean.
    pub fn end_half_save(&mut self, state: u64) {
        if self.saved != state {
            self.last += 1;
            self.saved = self.last;
        }
    }
}

#[derive(Debug)]
struct Document {
    key: DocKey,
    version: u32,
    state: DocState,
    /// [`Documents::drops`] when the steps of this document were dropped last.
    dropped_at: u32,
}

/// The open documents of a project. A part; [`Edit::documents`](super::Edit::documents) gives it.
#[derive(Debug, Default)]
pub struct Documents {
    docs: BTreeMap<DocId, Document>,
    by_key: HashMap<DocKey, DocId>,
    drops: u32,
}

impl Part for Documents {}

impl Documents {
    pub fn find(&self, key: &DocKey) -> Option<DocId> {
        self.by_key.get(key).copied()
    }

    pub fn is_open(&self, doc: DocId) -> bool {
        self.docs.contains_key(&doc)
    }

    pub fn key(&self, doc: DocId) -> Option<&DocKey> {
        self.docs.get(&doc).map(|d| &d.key)
    }

    /// The project's version at the last change of the document. `None` when it is closed.
    pub fn version(&self, doc: DocId) -> Option<u32> {
        self.docs.get(&doc).map(|d| d.version)
    }

    /// `false` for one that is closed.
    pub fn is_unsaved(&self, doc: DocId) -> bool {
        self.docs.get(&doc).is_some_and(|d| d.state.is_unsaved())
    }

    /// The unsaved documents of an editor, in the order they were opened. For `Editor::unsaved`.
    pub fn unsaved<'a>(&'a self, editor: &'a str) -> impl Iterator<Item = (DocId, &'a DocKey)> + 'a {
        self.of(editor).filter(|(id, _)| self.is_unsaved(*id))
    }

    /// The open documents of an editor, in the order they were opened.
    pub fn of<'a>(&'a self, editor: &'a str) -> impl Iterator<Item = (DocId, &'a DocKey)> + 'a {
        self.docs.iter().filter(move |(_, d)| d.key.editor == editor).map(|(id, d)| (*id, &d.key))
    }

    pub fn ids(&self) -> impl Iterator<Item = DocId> + '_ {
        self.docs.keys().copied()
    }

    pub(super) fn add(&mut self, doc: DocId, key: DocKey, rule: UnsavedRule, version: u32) {
        self.by_key.insert(key.clone(), doc);
        let state = DocState { rule, ..DocState::default() };
        self.docs.insert(doc, Document { key, version, state, dropped_at: 0 });
    }

    pub(super) fn remove(&mut self, doc: DocId) {
        if let Some(document) = self.docs.remove(&doc) {
            self.by_key.remove(&document.key);
        }
    }

    pub(super) fn state(&mut self, doc: DocId) -> Option<&mut DocState> {
        self.docs.get_mut(&doc).map(|d| &mut d.state)
    }

    pub(super) fn begin_save(&self, doc: DocId) -> Option<u64> {
        self.docs.get(&doc).map(|d| d.state.begin_save())
    }

    pub(super) fn set_version(&mut self, doc: DocId, version: u32) {
        if let Some(document) = self.docs.get_mut(&doc) {
            document.version = version;
        }
    }

    /// Goes up whenever steps are dropped because of a document.
    pub(super) fn drops(&self) -> u32 {
        self.drops
    }

    pub(super) fn note_drop(&mut self, doc: DocId) {
        self.drops += 1;
        if let Some(document) = self.docs.get_mut(&doc) {
            document.dropped_at = self.drops;
        }
    }

    /// Whether steps of the document that were set aside at that time are still good.
    pub(super) fn is_same_since(&self, doc: DocId, drops: u32) -> bool {
        self.docs.get(&doc).is_some_and(|d| d.dropped_at <= drops)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: u32) -> StepId {
        StepId(id)
    }

    #[test]
    fn undoing_back_to_the_saved_state_is_clean_and_redoing_to_it_is_not() {
        let mut state = DocState::default();
        state.done(step(1));
        state.done(step(2));
        state.end_save(state.begin_save());
        assert!(!state.is_unsaved());
        state.undone(step(2));
        assert!(state.is_unsaved());
        state.done(step(2));
        assert!(state.is_unsaved(), "as UndoEditState.cs");
        state.end_save(state.begin_save());
        state.done(step(3));
        state.undone(step(3));
        assert!(!state.is_unsaved());
    }

    #[test]
    fn an_undo_and_another_edit_after_a_save_is_unsaved() {
        let mut state = DocState::default();
        state.done(step(1));
        state.end_save(state.begin_save());
        state.undone(step(1));
        state.done(step(2));
        assert!(state.is_unsaved());
    }

    #[test]
    fn an_edit_during_a_save_stays_unsaved() {
        let mut state = DocState::default();
        state.done(step(1));
        let writing = state.begin_save();
        state.done(step(2));
        state.end_save(writing);
        assert!(state.is_unsaved());
        state.undone(step(2));
        assert!(!state.is_unsaved());
    }

    #[test]
    fn a_mark_set_during_a_save_stays() {
        let mut state = DocState::default();
        state.done(step(1));
        let writing = state.begin_save();
        state.changed();
        state.end_save(writing);
        assert!(state.is_unsaved());
    }

    #[test]
    fn two_histories_undone_out_of_order() {
        let mut state = DocState::default();
        state.done(step(1));
        state.done(step(2));
        state.undone(step(1));
        assert!(state.is_unsaved());
        state.undone(step(2));
        assert!(state.is_unsaved(), "nobody can tell that this is the state it began in");
    }

    #[test]
    fn after_a_dropped_step_older_ones_lead_to_new_states_and_younger_ones_back() {
        let mut state = DocState::default();
        state.done(step(1));
        state.done(step(2));
        state.end_save(state.begin_save());
        state.done(step(3));
        // Step 2 is dropped here, with another document. Nobody has to tell this one
        state.undone(step(3));
        assert!(!state.is_unsaved());
        state.undone(step(1));
        assert!(state.is_unsaved());
    }

    #[test]
    fn with_any_edit_an_undo_is_unsaved_too() {
        let mut state = DocState { rule: UnsavedRule::AnyEdit, ..DocState::default() };
        state.done(step(1));
        state.undone(step(1));
        assert!(state.is_unsaved());
        state.end_save(state.begin_save());
        assert!(!state.is_unsaved());
    }
}
