use std::collections::BTreeSet;
use std::sync::Arc;

use sb_contract::{Action, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_resources::material_definitions::MaterialPreview;

use super::MaterialViews;
use crate::bank::{gone, MaterialBank, MaterialFile, Touched, EDITOR};
use crate::material::{short_name, Change};

/// One step of the Material Editor. Each of its changes takes the place of what it replaces, so that the action always
/// holds the way back.
pub struct EditMaterials {
    changes: Vec<FileChange>,
    /// The entry of each change, once it was made.
    touched: Vec<Touched>,
    description: Description,
    /// The view that selects these files whenever the step is done, not when it is undone.
    reveal: Option<(u32, Vec<u32>)>,
}

/// What a step does to one file.
#[derive(Debug, Clone)]
pub enum FileChange {
    Content(u32, Change),
    Rename(u32, Arc<str>),
    /// Into a binder, where it comes to be at this index.
    Insert(DocId, usize, MaterialFile),
    Remove(u32),
}

impl FileChange {
    fn file(&self) -> u32 {
        match self {
            Self::Content(file, _) | Self::Rename(file, _) | Self::Remove(file) => *file,
            Self::Insert(_, _, file) => file.id,
        }
    }

    /// Makes the change and becomes the one that takes it back. After an error neither has happened.
    fn flip(&mut self, bank: &mut MaterialBank, touched: &mut Touched) -> Result<DocId> {
        let doc = |bank: &MaterialBank, file| bank.doc_of(file).ok_or_else(gone);
        Ok(match self {
            Self::Content(file, change) => {
                *change = bank.change(*file, change, touched)?;
                doc(bank, *file)?
            }
            Self::Rename(file, key) => {
                *key = bank.rename(*file, key.clone())?;
                doc(bank, *file)?
            }
            Self::Insert(doc, index, file) => {
                let (doc, id) = (*doc, file.id);
                bank.insert(doc, *index, file.clone())?;
                *self = Self::Remove(id);
                doc
            }
            Self::Remove(file) => {
                let (doc, index, file) = bank.remove(*file)?;
                *self = Self::Insert(doc, index, file);
                doc
            }
        })
    }

    fn is_structure(&self) -> bool {
        !matches!(self, Self::Content(..))
    }
}

impl EditMaterials {
    /// The changes are made in this order. An index counts what those before it did.
    pub fn new(name: impl Into<String>, changes: Vec<FileChange>) -> Self {
        let touched = vec![Touched::default(); changes.len()];
        Self { changes, touched, description: Description::new(name), reveal: None }
    }

    /// Changes of one material. `None` when there are none.
    pub fn of(name: impl Into<String>, file: u32, changes: Vec<Change>) -> Option<Self> {
        let changes: Vec<_> = changes.into_iter().map(|change| FileChange::Content(file, change)).collect();
        (!changes.is_empty()).then(|| Self::new(name, changes))
    }

    #[must_use]
    pub fn selecting(self, view: u32, file: u32) -> Self {
        Self { reveal: Some((view, vec![file])), ..self }
    }

    fn flip(&mut self, change: usize, bank: &mut MaterialBank) -> Result<DocId> {
        self.changes[change].flip(bank, &mut self.touched[change])
    }

    fn run(&mut self, project: &mut Project, backwards: bool) -> Result<Changes> {
        let bank = project.parts.get_mut::<MaterialBank>()?;
        let last = self.changes.len();
        let index = |step: usize| if backwards { last - 1 - step } else { step };
        let mut docs = BTreeSet::new();
        let files: BTreeSet<_> = self.changes.iter().map(FileChange::file).collect();
        let mut names = BTreeSet::new();
        let mut remember = |bank: &MaterialBank| {
            for &id in &files {
                if let Some((binder, _, file)) = bank.find(id) {
                    names.insert((binder.doc, short_name(&file.key).to_owned()));
                }
            }
        };
        remember(bank);
        for step in 0..last {
            match self.flip(index(step), bank) {
                Ok(doc) => {
                    docs.insert(doc);
                }
                Err(error) => {
                    for step in (0..step).rev() {
                        if let Err(error) = self.flip(index(step), bank) {
                            tracing::error!("A change of a material couldn't be taken back: {error}");
                        }
                    }
                    return Err(error);
                }
            }
        }
        remember(bank);
        MaterialPreview::queue(project, names);
        if self.changes.iter().any(FileChange::is_structure) {
            MaterialViews::revalidate(project);
        }
        let reveal = self.reveal.clone().filter(|_| !backwards);
        Ok(Changes {
            docs: docs.into_iter().collect(),
            ids: ChangedIds::These(files.into_iter().collect()),
            reveal: reveal.map(|(view, objects)| Reveal { editor: EDITOR, view, objects }),
        })
    }
}

impl Action for EditMaterials {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.run(project, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.run(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
