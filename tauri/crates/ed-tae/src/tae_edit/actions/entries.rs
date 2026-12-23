use std::sync::Arc;

use sb_contract::{Action, Changes, Description, DocId, Project, Result};

use super::{changed, described, revealing};
use crate::tae_data::{PendingAnimationFile, TimeActBanks, TimeActEntry};
use crate::tae_edit::{words, TimeActViews};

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
        project.parts.get::<TimeActBanks>()?.source(source)?;
        let name = words(project, "TAE_History_Add_TimeAct", &[&entry.file.name]);
        let description = described(project, name, [source]);
        Ok(Self { view, source, entry: entry.uid, at: None, new: Some(entry), description })
    }
}

impl Action for AddTimeAct {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        if let Some(entry) = self.new.take() {
            banks.hold_entry(self.source, entry)?;
        }
        self.at = Some(banks.place_entry(self.entry, self.at)?);
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.entry]))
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

/// Takes a time act out of its source (`TimeActAddEntryAction`).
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
        let name = words(project, "TAE_History_Delete_TimeAct", &[&found.file.name]);
        let description = described(project, name, [entry]);
        Ok(Self { view, source: source.uid, entry, at: None, description })
    }
}

impl Action for DeleteTimeAct {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.at = project.parts.get_mut::<TimeActBanks>()?.take_entry(self.entry)?;
        TimeActViews::prune(project)?;
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.source]))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.place_entry(self.entry, self.at)?;
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.entry]))
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Renames a time act, which moves it to the category that its name stands for (`TimeActRenameEntryAction`).
pub struct RenameTimeAct {
    view: u32,
    entry: u32,
    /// What it is about to get.
    name: String,
    category: i32,
    at: Option<usize>,
    description: Description,
}

impl RenameTimeAct {
    /// [`TimeActSource::check_name`](crate::tae_data::TimeActSource::check_name) gives the category.
    pub fn new(project: &Project, view: u32, entry: u32, name: &str, category: i32) -> Result<Self> {
        let old = &project.parts.get::<TimeActBanks>()?.find_entry(entry)?.1.file.name;
        let description = described(project, words(project, "TAE_History_Rename_TimeAct", &[old, &name]), [entry]);
        Ok(Self { view, entry, name: name.to_owned(), category, at: None, description })
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        if let Some(old) = banks.find(self.entry).map(|place| place.entry.file.clone()) {
            self.at = banks.rename_entry(self.entry, &self.name, self.category, self.at)?;
            (self.name, self.category) = (old.name, old.category);
        }
        Ok(revealing(changed(project, [self.entry], vec![self.entry])?, self.view, vec![self.entry]))
    }
}

impl Action for RenameTimeAct {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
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
        let name = &project.parts.get::<TimeActBanks>()?.find_entry(old)?.1.file.name;
        let description = described(project, words(project, "TAE_History_Replace_TimeAct", &[name]), [old]);
        Ok(Self { view, old, new: new.uid, entry: Some(new), description })
    }

    fn swap(&self, project: &mut Project, from: u32, to: u32) -> Result<Changes> {
        project.parts.get_mut::<TimeActBanks>()?.replace_entry(from, to)?;
        TimeActViews::time_act_replaced(project, from, to)?;
        Ok(revealing(changed(project, [from], vec![self.old, self.new])?, self.view, vec![to]))
    }
}

impl Action for ReplaceTimeAct {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        if let (Some(entry), Some(source)) = (self.entry.take(), banks.source_of(self.old)) {
            banks.hold_entry(source, entry)?;
        }
        self.swap(project, self.old, self.new)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project, self.new, self.old)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Imports the file of an animation. The source holds it until the next save (`TimeActImportAnimationFileAction`).
pub struct ImportAnimationFile {
    view: u32,
    source: u32,
    id: i64,
    /// What the source is about to hold. An earlier import of the same animation comes back with an undo.
    file: Option<Arc<PendingAnimationFile>>,
    description: Description,
}

impl ImportAnimationFile {
    pub fn new(project: &Project, view: u32, source: u32, file: Arc<PendingAnimationFile>) -> Result<Self> {
        let name = project.parts.get::<TimeActBanks>()?.source(source)?.rules.animation_name(file.id);
        let description = described(project, words(project, "TAE_History_Import_HKX", &[&name]), [source]);
        Ok(Self { view, source, id: file.id, file: Some(file), description })
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        self.file = banks.set_pending(self.source, self.id, self.file.take())?;
        let docs: Vec<DocId> = banks.source(self.source)?.open().map(|open| open.doc).into_iter().collect();
        // Lists show whether an animation has a file of its own, whichever animation it is
        let animation = banks.source(self.source)?.find_animation(self.id).map(|(_, animation)| animation.uid);
        let ids = animation.into_iter().collect();
        Ok(revealing(Changes { docs, ..changed(project, [], ids)? }, self.view, vec![self.source]))
    }
}

impl Action for ImportAnimationFile {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
