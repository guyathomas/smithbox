//! What the windows of the editor show (`BhvSelection.cs`), and the links to it.

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Part, Project, Result};
use sb_settings::Localization;

use super::{BhvBank, BhvFile, BhvPlace, EDITOR, HISTORY};

/// What is selected, a part of the project beside the bank. After every change the page gets `view-changed`: `Active` for
/// another file, `Selection` for something else in it.
///
/// It goes by indices and not by ids, as in C#: when an undo takes something out or puts it back, the same line of the list
/// stays selected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BhvSelection {
    file: Option<DocId>,
    state: Option<usize>,
    target: Option<BhvPlace>,
}

impl Part for BhvSelection {}

impl BhvSelection {
    pub fn file(&self) -> Option<DocId> {
        self.file
    }

    /// The index of the state whose transitions are shown. It stays when an animation or a struct is selected.
    pub fn state(&self) -> Option<usize> {
        self.state
    }

    /// What the Properties window shows: the file itself, or something in it. `None` without a file.
    pub fn target(&self) -> Option<BhvPlace> {
        self.target
    }

    /// The id of the [`target`](Self::target), for edits.
    pub fn object(&self, bank: &BhvBank) -> Option<u32> {
        bank.file(self.file?).ok()?.object(self.target?)
    }

    /// Shows a file. Nothing changes when it is shown already.
    pub fn open(project: &mut Project, doc: DocId) -> Result<()> {
        Self::update(project, doc, Self::show_file)
    }

    /// Shows an object and its file. That of a struct DA is its struct D.
    pub fn select(project: &mut Project, object: u32) -> Result<()> {
        let found = project.parts.get::<BhvBank>()?.find(object).map(|(file, place)| (file.id, place));
        let (doc, place) = found.ok_or_else(super::edit::gone)?;
        Self::jump(project, doc, place)
    }

    /// Shows what is at a place, such as one that a tool has found, and its file. When it isn't there any more, the state that it
    /// was in is shown, or else only the file.
    pub fn jump(project: &mut Project, doc: DocId, place: BhvPlace) -> Result<()> {
        Self::update(project, doc, |selection, file| selection.show(file, place))
    }

    /// Follows `select/<binder>/<file>[/<index of a state>|/animation/<index>]`, which is what comes after `behavior/`.
    pub(super) fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
        let ["select", binder, name, ..] = command else {
            return Err(AppError::unsupported(format!("There is no \"{EDITOR}/{}\"", command.join("/"))));
        };
        let found = project.parts.get::<BhvBank>()?.linked(command).map(|(file, state)| (file.id, state));
        let (doc, state) = found.ok_or_else(|| {
            let words = project.shared.get::<Localization>();
            AppError::not_found(words.format("BHV_Data_Log_Failed_to_Find_File", &[&format!("{binder}/{name}")]))
        })?;
        match state {
            Some(state) => Self::select(project, state),
            None => Self::open(project, doc),
        }
    }

    /// Of several edits in one step each selects something, so the last one stays.
    pub(super) fn reveal(project: &mut Project, objects: &[u32]) {
        let Ok(bank) = project.parts.get::<BhvBank>() else { return };
        if let Some(object) = objects.iter().rev().copied().find(|object| bank.find(*object).is_some()) {
            // It is there
            let _ = Self::select(project, object);
        }
    }

    /// Something may have gone from a file: a selected index past the end of its list makes room for what it was in.
    pub(super) fn keep(project: &mut Project, doc: DocId) {
        if project.parts.get_or_default::<Self>().file != Some(doc) {
            return;
        }
        // The file is open, as it was changed just now
        let _ = Self::update(project, doc, |selection, file| {
            let is_there = |place| file.object(place).is_some();
            selection.state = selection.state.filter(|state| is_there(BhvPlace::State { state: *state }));
            while let Some(place) = selection.target.filter(|place| !is_there(*place)) {
                selection.target = Some(place.parent());
            }
        });
    }

    fn show_file(&mut self, file: &BhvFile) {
        if self.file != Some(file.id) {
            *self = Self { file: Some(file.id), state: None, target: Some(BhvPlace::File) };
        }
    }

    fn show(&mut self, file: &BhvFile, place: BhvPlace) {
        self.show_file(file);
        let place = if let BhvPlace::StructDA { .. } = place { place.parent() } else { place };
        let is_there = |place| file.object(place).is_some();
        if let BhvPlace::State { state } | BhvPlace::Transition { state, .. } | BhvPlace::Condition { state, .. } =
            place
        {
            if !is_there(BhvPlace::State { state }) {
                return;
            }
            self.state = Some(state);
            self.target = Some(BhvPlace::State { state });
        }
        if is_there(place) {
            self.target = Some(place);
        }
    }

    fn update(project: &mut Project, doc: DocId, change: impl FnOnce(&mut Self, &BhvFile)) -> Result<()> {
        let before = *project.parts.get_or_default::<Self>();
        let mut now = before;
        change(&mut now, project.parts.get::<BhvBank>()?.file(doc)?);
        *project.parts.get_or_default() = now;
        for (is_changed, change) in [
            (now.file != before.file, ViewChange::Active),
            ((now.state, now.target) != (before.state, before.target), ViewChange::Selection),
        ] {
            if is_changed {
                let (editor, view) = (EDITOR.to_owned(), HISTORY.view);
                project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
            }
        }
        Ok(())
    }
}
