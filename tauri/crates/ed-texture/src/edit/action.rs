use std::collections::BTreeSet;
use std::sync::Arc;

use sb_assets::tpf::Texture;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};

use super::views::{Focus, TextureViews};
use crate::bank::{ContainerFile, TextureBank};

/// One step of the Texture Editor (`TextureActions.cs`, `TpfActions.cs`). Each of its changes takes the place of what it
/// replaces, so that the action always holds the way back.
pub struct EditTextures {
    changes: Vec<TextureChange>,
    description: Description,
    /// Selects what the last change was about, whenever the step is done or undone.
    view: u32,
}

/// What a step does to one texture or TPF.
#[derive(Debug, Clone)]
pub enum TextureChange {
    /// A texture gets another value in one field.
    Set(u32, TextureField),
    /// Into a TPF, where it comes to be at this index.
    Insert {
        tpf: u32,
        index: usize,
        id: u32,
        texture: Texture,
    },
    Remove(u32),
    /// A TPF into a container, where it comes to be at this index. The index counts all files.
    InsertTpf {
        container: DocId,
        index: usize,
        file: ContainerFile,
    },
    RemoveTpf(u32),
    RenameTpf(u32, Arc<str>),
}

/// What of a texture can change. The rest comes from the image or the game.
#[derive(Debug, Clone, PartialEq)]
pub enum TextureField {
    Name(String),
    /// The number the game has for the format.
    Format(u8),
    Flags1(u8),
    Mipmaps(u8),
    /// A whole DDS file.
    Bytes(Arc<[u8]>),
    FloatUnk00(i32),
    /// One of the numbers, which has to be there.
    Float(usize, f32),
}

impl TextureField {
    /// Swaps the value with that of a texture.
    fn swap(&mut self, texture: &mut Texture) {
        use std::mem::swap;
        match self {
            Self::Name(name) => swap(name, &mut texture.name),
            Self::Format(format) => swap(format, &mut texture.format),
            Self::Flags1(flags) => swap(flags, &mut texture.flags1),
            Self::Mipmaps(count) => swap(count, &mut texture.mipmaps),
            Self::Bytes(bytes) => swap(bytes, &mut texture.bytes),
            Self::FloatUnk00(value) => {
                if let Some(floats) = &mut texture.float_struct {
                    swap(value, &mut floats.unk00);
                }
            }
            Self::Float(index, value) => {
                if let Some(old) = texture.float_struct.as_mut().and_then(|floats| floats.values.get_mut(*index)) {
                    swap(value, old);
                }
            }
        }
    }
}

impl TextureChange {
    fn id(&self) -> u32 {
        match self {
            Self::Set(id, _) | Self::Insert { id, .. } | Self::Remove(id) => *id,
            Self::RemoveTpf(id) | Self::RenameTpf(id, _) => *id,
            Self::InsertTpf { file, .. } => file.id,
        }
    }

    /// Makes the change and becomes the one that takes it back. After an error neither has happened.
    fn flip(&mut self, bank: &mut TextureBank) -> Result<(DocId, Focus)> {
        Ok(match self {
            Self::Set(id, field) => {
                let (doc, tpf) = bank.change_texture(*id, |texture| field.swap(texture))?;
                (doc, Focus::Texture { tpf, texture: *id })
            }
            Self::Insert { tpf, index, id, texture } => {
                let (tpf, id) = (*tpf, *id);
                let doc = bank.insert_texture(tpf, *index, id, texture.clone())?;
                *self = Self::Remove(id);
                (doc, Focus::Texture { tpf, texture: id })
            }
            Self::Remove(id) => {
                let id = *id;
                let (doc, tpf, index, texture) = bank.remove_texture(id)?;
                *self = Self::Insert { tpf, index, id, texture };
                (doc, Focus::Beside { tpf, index })
            }
            Self::InsertTpf { container, index, file } => {
                let (doc, id) = (*container, file.id);
                bank.insert_file(doc, *index, file.clone())?;
                *self = Self::RemoveTpf(id);
                (doc, Focus::Tpf(doc, Some(id)))
            }
            Self::RemoveTpf(file) => {
                let (doc, index, file) = bank.remove_file(*file)?;
                *self = Self::InsertTpf { container: doc, index, file };
                (doc, Focus::Tpf(doc, None))
            }
            Self::RenameTpf(file, name) => {
                let (doc, old) = bank.rename_file(*file, name.clone())?;
                *name = old;
                (doc, Focus::Tpf(doc, Some(*file)))
            }
        })
    }

    fn is_structure(&self) -> bool {
        !matches!(self, Self::Set(..) | Self::RenameTpf(..))
    }
}

impl EditTextures {
    /// The changes are made in this order. An index counts what those before it did. `view` is the one the user works in.
    pub fn new(view: u32, name: impl Into<String>, changes: Vec<TextureChange>) -> Self {
        Self { changes, description: Description::new(name), view }
    }

    /// `None` when there is nothing to do.
    pub fn some(view: u32, name: impl Into<String>, changes: Vec<TextureChange>) -> Option<Self> {
        (!changes.is_empty()).then(|| Self::new(view, name, changes))
    }

    fn run(&mut self, project: &mut Project, backwards: bool) -> Result<Changes> {
        let bank = project.parts.get_mut::<TextureBank>()?;
        let last = self.changes.len();
        let index = |step: usize| if backwards { last - 1 - step } else { step };
        let mut docs = BTreeSet::new();
        let mut focus = None;
        for step in 0..last {
            match self.changes[index(step)].flip(bank) {
                Ok((doc, on)) => {
                    docs.insert(doc);
                    focus = Some(on);
                }
                Err(error) => {
                    for step in (0..step).rev() {
                        if let Err(error) = self.changes[index(step)].flip(bank) {
                            tracing::error!("A change of a texture couldn't be taken back: {error}");
                        }
                    }
                    return Err(error);
                }
            }
        }
        if let Some(focus) = focus {
            TextureViews::follow(project, self.view, focus);
        }
        if self.changes.iter().any(TextureChange::is_structure) {
            TextureViews::revalidate(project);
        }
        let ids: BTreeSet<_> = self.changes.iter().map(TextureChange::id).collect();
        let ids = ChangedIds::These(ids.into_iter().collect());
        Ok(Changes { docs: docs.into_iter().collect(), ids, reveal: None })
    }
}

impl Action for EditTextures {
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

/// An error unless the TPF is one of a PC game. Those of consoles are only shown.
pub(crate) fn check_editable(project: &Project, tpf: &sb_assets::Tpf) -> Result<()> {
    if sb_texture::is_editable(Some(tpf)) {
        return Ok(());
    }
    let words = project.shared.get::<sb_settings::Localization>();
    let platform = super::platform_name(tpf.platform);
    Err(AppError::refused(words.format("TEXVIEW_TexImport_Read_Only_Platform", &[&platform])))
}
