use std::sync::Arc;

use sb_contract::{AppError, Description, DocId, Project, ProjectType, Result};
use sb_havok::{HavokDocument, ObjectId, Record};
use sb_project::project_model::ProjectModel;
use sb_settings::localization::Argument;
use sb_settings::Localization;

use super::character::CharacterFile;
use crate::behavior_core::{same, Behavior, Symbols};
use crate::doc_model::{Draft, Edits, HavokAction, HavokDoc, HavokDocs, HavokMeta, Place};

/// Operations on a behavior file that become one step (`HavokBehaviorContext` and `HavokBehaviorOperations.Sequence`).
///
/// Each is made for the file as those before it leave it. One that fails is left out as a whole, and the next can still be made.
pub struct BehaviorEdit<'a> {
    doc: &'a HavokDoc,
    character: Option<CharacterFile<'a>>,
    context: Context,
    symbols: Arc<Symbols>,
    /// The file as all operations but the last leave it, when there was more than one.
    document: Option<HavokDocument>,
    /// What those operations do, and the last one.
    before: Option<Edits>,
    last: Option<Edits>,
    /// Animations to add to the character file.
    animations: Vec<String>,
}

/// What operations have to know of the project.
#[derive(Clone)]
pub struct Context {
    pub game: ProjectType,
    pub words: Arc<Localization>,
    pub meta: Arc<HavokMeta>,
}

impl Context {
    pub fn of(project: &Project) -> Result<Self> {
        Ok(Self {
            game: project.parts.get::<ProjectModel>()?.descriptor.project_type,
            words: project.shared.get::<Localization>(),
            meta: HavokMeta::of(&project.shared),
        })
    }
}

impl<'a> BehaviorEdit<'a> {
    /// The character file must be open already where one is needed: see [`open_character_file`](super::open_character_file).
    pub fn new(project: &'a Project, doc: DocId, character: Option<DocId>) -> Result<Self> {
        let docs = project.parts.get::<HavokDocs>()?;
        let character = character.map(|doc| docs.get(doc)).transpose()?;
        Self::with(Context::of(project)?, docs.get(doc)?, character)
    }

    pub fn with(context: Context, doc: &'a HavokDoc, character: Option<&'a HavokDoc>) -> Result<Self> {
        let character = character.and_then(CharacterFile::new);
        let symbols = Symbols::of(doc).ok_or_else(|| AppError::invalid("The file has no behavior graph"))?;
        Ok(Self { doc, character, context, symbols, document: None, before: None, last: None, animations: Vec::new() })
    }

    /// Makes an operation. When it fails, nothing of it is kept.
    pub fn run<T>(&mut self, operation: impl FnOnce(&mut Operation) -> Result<T>) -> Result<T> {
        if let Some(last) = self.last.take() {
            last.apply_to(self.document.get_or_insert_with(|| self.doc.document().clone()))?;
            if let Some(symbols) = self.symbols.after(&last) {
                self.symbols = Arc::new(symbols);
            }
            match &mut self.before {
                Some(before) => before.join(last)?,
                None => self.before = Some(last),
            }
        }
        let document = self.document.as_ref().unwrap_or(self.doc.document());
        let mut made = Operation {
            behavior: Behavior::new(document, &self.symbols),
            draft: if self.document.is_none() { self.doc.draft() } else { Draft::new(document) },
            context: &self.context,
            character: self.character.as_ref(),
            animations: self.animations.clone(),
            new_animations: Vec::new(),
        };
        let result = operation(&mut made)?;
        let Operation { draft, animations, .. } = made;
        self.last = Some(draft.finish()?).filter(|edits| !edits.is_empty());
        self.animations = animations;
        Ok(result)
    }

    /// Where a place of the open file is after the operations so far. `None` when they removed what is there.
    pub fn now(&self, place: &Place) -> Option<Place> {
        let place = self.before.as_ref().map_or_else(|| Some(place.clone()), |before| before.now(place))?;
        self.last.as_ref().map_or_else(|| Some(place.clone()), |last| last.now(&place))
    }

    /// What they all do to the behavior file. `None` when that is nothing. For operations that need no other file.
    pub fn edits(self) -> Result<Option<Edits>> {
        Self::joined(self.before, self.last)
    }

    fn joined(before: Option<Edits>, last: Option<Edits>) -> Result<Option<Edits>> {
        Ok(match (before, last) {
            (Some(mut before), Some(last)) => {
                before.join(last)?;
                Some(before)
            }
            (before, last) => before.or(last),
        })
    }

    /// The step that does them all. `None` when none does anything.
    pub fn finish(self, description: Description) -> Result<Option<HavokAction>> {
        let Some(edits) = Self::joined(self.before, self.last)? else { return Ok(None) };
        let mut action = HavokAction::new(description, self.doc.id, edits);
        if let Some(character) = self.character.filter(|_| !self.animations.is_empty()) {
            let mut draft = character.doc.draft();
            for animation in self.animations {
                draft.push(&character.animations, animation)?;
            }
            action = action.and(character.doc.id, draft.finish()?);
        }
        Ok(Some(action.structural()))
    }
}

/// One operation that is being made. The functions for each are in the other files of this module.
///
/// `behavior` is the file before the operation, and `draft` what it does. Its symbols don't have what earlier operations of the
/// same step added, as in C#.
pub struct Operation<'a> {
    pub behavior: Behavior<'a>,
    pub draft: Draft<'a>,
    pub(super) context: &'a Context,
    character: Option<&'a CharacterFile<'a>>,
    /// Those that this step adds to the character file.
    animations: Vec<String>,
    /// The paths that this operation adds to the names of the animations.
    pub(super) new_animations: Vec<String>,
}

impl<'a> Operation<'a> {
    /// The reason for the user why it can't be done.
    pub(super) fn refuse(&self, key: &str, arguments: &[&dyn Argument]) -> AppError {
        AppError::refused(self.context.words.format(key, arguments))
    }

    /// The object or record at a place of the file, or a new one.
    pub(super) fn record(&self, place: &Place) -> Option<&Record> {
        place.record(&self.draft)
    }

    /// The place of a list of a record. `None` when there is no such record or list.
    pub(super) fn list(&self, record: &Place, field: &str) -> Option<Place> {
        record.field(&self.draft, field).filter(|list| list.items(&self.draft).is_some())
    }

    /// A record with default values that fits into a list.
    pub(super) fn entry_for(&self, list: &Place) -> Option<Record> {
        Record::new(list.ty(&self.draft)?.inherited_sub_type()?).ok()
    }

    /// An object with default values that fits into a field with a pointer.
    pub(super) fn object_for(&mut self, record: &Place, field: &str) -> Option<ObjectId> {
        let ty = record.field(&self.draft, field)?.ty(&self.draft)?.inherited_sub_type()?;
        Record::new(ty).ok().map(|object| self.draft.add(object))
    }

    /// Makes sure that the character file lists an animation (`EnsureCharacterAnimation`).
    pub(super) fn list_in_character_file(&mut self, animation: &str) -> Result<()> {
        let is_it = |name: &str| same(name, animation);
        if self.animations.iter().any(|name| is_it(name)) {
            return Ok(());
        }
        let Some(character) = self.character else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Character_Bundle", &[&animation]));
        };
        if !character.names().iter().any(is_it) {
            self.animations.push(animation.to_owned());
        }
        Ok(())
    }
}

/// Whether a name is empty for the user.
pub(super) fn is_blank(name: &str) -> bool {
    name.trim().is_empty()
}
