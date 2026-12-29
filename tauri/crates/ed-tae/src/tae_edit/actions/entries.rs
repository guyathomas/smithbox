use std::sync::Arc;

use sb_contract::{Action, AppError, Changes, Description, DocId, Project, Result};

use super::{changed, described, revealing, revealing_again, revealing_new};
use crate::tae_data::{PendingAnimationFile, TimeActBanks, TimeActEntry, TimeActSource};
use crate::tae_edit::{words, TimeActViews};

/// The time acts of a behavior file can't be added, taken out or renamed.
fn check_source(project: &Project, source: &TimeActSource) -> Result<()> {
    match source.rules.is_behavior() {
        true => Err(AppError::refused(words(project, "TAE_SelectionWindow_Action_Source_Disabled_TT", &[]))),
        false => Ok(()),
    }
}

/// Adds a time act to a source. The binder has it after the next save (`TimeActAddEntryAction`).
pub struct AddTimeAct {
    view: u32,
    source: u32,
    entry: u32,
    at: Option<usize>,
    /// Before the first time.
    new: Option<TimeActEntry>,
    description: Description,
}

impl AddTimeAct {
    pub fn new(project: &Project, view: u32, source: u32, entry: TimeActEntry) -> Result<Self> {
        check_source(project, project.parts.get::<TimeActBanks>()?.source(source)?)?;
        let name = words(project, "TAE_History_Add_TimeAct", &[&entry.file.name]);
        let description = described(project, name, [source]);
        Ok(Self { view, source, entry: entry.uid, at: None, new: Some(entry), description })
    }
}

impl Action for AddTimeAct {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        if let Some(entry) = self.new.take() {
            banks.hold_entry(self.source, entry)?;
        }
        self.at = Some(banks.place_entry(self.entry, self.at)?);
        let changes = changed(project, [self.entry], vec![self.entry])?;
        Ok(revealing_new(project, changes, self.view, self.source, vec![self.entry], redo))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.at = project.parts.get_mut::<TimeActBanks>()?.take_entry(self.entry)?;
        TimeActViews::prune(project)?;
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.source]))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Takes a time act out of its source (`TimeActAddEntryAction`). An undo doesn't select it again.
pub struct DeleteTimeAct {
    view: u32,
    source: u32,
    entry: u32,
    at: Option<usize>,
    description: Description,
}

impl DeleteTimeAct {
    pub fn new(project: &Project, view: u32, entry: u32) -> Result<Self> {
        let (source, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
        check_source(project, source)?;
        let name = words(project, "TAE_History_Delete_TimeAct", &[&found.file.name]);
        let description = described(project, name, [entry]);
        Ok(Self { view, source: source.uid, entry, at: None, description })
    }
}

impl Action for DeleteTimeAct {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.at = project.parts.get_mut::<TimeActBanks>()?.take_entry(self.entry)?;
        TimeActViews::prune(project)?;
        let changes = changed(project, [self.entry], vec![self.entry])?;
        Ok(revealing_again(project, changes, self.view, vec![self.source], redo))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.place_entry(self.entry, self.at)?;
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.source]))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Renames a time act, which moves it to the category that its name stands for (`TimeActRenameEntryAction`).
pub struct RenameTimeAct {
    view: u32,
    entry: u32,
    /// Its name and category.
    old: (String, i32),
    new: (String, i32),
    /// Where it was before, if it was there.
    at: Option<usize>,
    description: Description,
}

impl RenameTimeAct {
    /// [`TimeActSource::check_name`](crate::tae_data::TimeActSource::check_name) gives the category.
    pub fn new(project: &Project, view: u32, entry: u32, new: &str, category: i32) -> Result<Self> {
        let (source, found) = project.parts.get::<TimeActBanks>()?.find_entry(entry)?;
        check_source(project, source)?;
        let old = (found.file.name.clone(), found.file.category);
        let name = words(project, "TAE_History_Rename_TimeAct", &[&old.0, &new]);
        let description = described(project, name, [entry]);
        Ok(Self { view, entry, old, new: (new.to_owned(), category), at: None, description })
    }
}

impl Action for RenameTimeAct {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        // Another view can have taken it out, and gets it back under its new name then
        self.at = banks.rename_entry(self.entry, &self.new.0, self.new.1, None)?;
        let changes = changed(project, [self.entry], vec![self.entry])?;
        Ok(revealing_again(project, changes, self.view, vec![self.entry], redo))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        banks.rename_entry(self.entry, &self.old.0, self.old.1, self.at)?;
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.entry]))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Puts another time act in the place of one, such as an imported file (`TimeActReplaceEntryAction`).
pub struct ReplaceTimeAct {
    view: u32,
    old: u32,
    new: u32,
    /// Before the first time.
    entry: Option<TimeActEntry>,
    description: Description,
}

impl ReplaceTimeAct {
    pub fn new(project: &Project, view: u32, old: u32, new: TimeActEntry) -> Result<Self> {
        let (source, found) = project.parts.get::<TimeActBanks>()?.find_entry(old)?;
        check_source(project, source)?;
        let name = words(project, "TAE_History_Replace_TimeAct", &[&found.file.name]);
        let description = described(project, name, [old]);
        Ok(Self { view, old, new: new.uid, entry: Some(new), description })
    }

    fn replace(&self, project: &mut Project, from: u32, to: u32, again: bool) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.replace_entry(from, to)?;
        TimeActViews::time_act_replaced(project, from, to)?;
        let changes = changed(project, [from], vec![self.old, self.new])?;
        Ok(revealing_again(project, changes, self.view, vec![to], again))
    }
}

impl Action for ReplaceTimeAct {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        if let (Some(entry), Some(source)) = (self.entry.take(), banks.source_of(self.old)) {
            banks.hold_entry(source, entry)?;
        }
        self.replace(project, self.old, self.new, redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.replace(project, self.new, self.old, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Imports the file of an animation. The source holds it until the next save (`TimeActImportAnimationFileAction`).
pub struct ImportAnimationFile {
    view: u32,
    source: u32,
    file: Arc<PendingAnimationFile>,
    /// An earlier import of the same animation, which comes back with an undo. Both stay here, because a save takes them from
    /// the source.
    previous: Option<Arc<PendingAnimationFile>>,
    description: Description,
}

impl ImportAnimationFile {
    pub fn new(project: &Project, view: u32, source: u32, file: Arc<PendingAnimationFile>) -> Result<Self> {
        let found = project.parts.get::<TimeActBanks>()?.source(source)?;
        let name = words(project, "TAE_History_Import_HKX", &[&found.rules.animation_name(file.id)]);
        let previous = found.pending().get(&file.id).cloned();
        let description = described(project, name, [source]);
        Ok(Self { view, source, file, previous, description })
    }

    fn set(&self, project: &mut Project, file: Option<Arc<PendingAnimationFile>>, again: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        banks.put_pending(self.source, self.file.id, file, again)?;
        let docs: Vec<DocId> = banks.source(self.source)?.open().map(|open| open.doc).into_iter().collect();
        // Lists show whether an animation has a file of its own, whichever animation it is
        let animation = banks.source(self.source)?.find_animation(self.file.id).map(|(_, animation)| animation.uid);
        let changes = Changes { docs, ..changed(project, [], animation.into_iter().collect())? };
        Ok(revealing_again(project, changes, self.view, vec![self.source], again))
    }
}

impl Action for ImportAnimationFile {
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes> {
        self.set(project, Some(self.file.clone()), redo)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.set(project, self.previous.clone(), true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
