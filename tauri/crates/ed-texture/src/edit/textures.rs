//! The edits of textures: copies, deletions, the clipboard and single fields (`TexTextureFileList.cs`, `TpfCommands.cs`).

use sb_assets::tpf::{Texture, TextureSource};
use sb_contract::{AppError, Project, Result};
use sb_settings::Localization;

use super::action::check_editable;
use super::names::TextureNames;
use super::{EditTextures, TextureChange, TextureField};
use crate::bank::{gone, TextureBank};

/// A copy that knows nothing of the file it was read from.
fn copy_of(texture: &Texture, name: String) -> Texture {
    Texture { name, header: None, source: TextureSource::default(), ..texture.clone() }
}

fn step_name(project: &Project, key: &str, name: &str) -> String {
    format!("{}: {name}", project.shared.get::<Localization>().get(key))
}

/// Adds a copy right after a texture.
pub fn duplicate_texture(project: &Project, view: u32, texture: u32) -> Result<EditTextures> {
    let found = project.parts.get::<TextureBank>()?.texture(texture)?;
    check_editable(project, &found.tpf.tpf)?;
    let old = &found.texture.name;
    let name = TextureNames::new(&found.tpf.tpf).take(&format!("{old}_copy"));
    let step = step_name(project, "TEXVIEW_TextureList_Context_Action_Duplicate", old);
    let change = TextureChange::Insert {
        tpf: found.file.id,
        index: found.index + 1,
        id: project.new_id(),
        texture: copy_of(found.texture, name),
    };
    Ok(EditTextures::new(view, step, vec![change]))
}

pub fn delete_texture(project: &Project, view: u32, texture: u32) -> Result<EditTextures> {
    let found = project.parts.get::<TextureBank>()?.texture(texture)?;
    check_editable(project, &found.tpf.tpf)?;
    let step = step_name(project, "TEXVIEW_TextureList_Context_Action_Delete", &found.texture.name);
    Ok(EditTextures::new(view, step, vec![TextureChange::Remove(texture)]))
}

/// Puts a texture into the clipboard of the editor, which all views share.
pub fn copy_texture(project: &mut Project, texture: u32) -> Result<()> {
    let found = project.parts.get::<TextureBank>()?.texture(texture)?;
    check_editable(project, &found.tpf.tpf)?;
    let copy = copy_of(found.texture, found.texture.name.clone());
    tracing::info!("{}", project.shared.get::<Localization>().format("TEXVIEW_TpfCommands_Log_Copied", &[&copy.name]));
    project.parts.get_mut::<TextureBank>()?.set_clipboard(vec![copy]);
    Ok(())
}

/// Adds the textures of the clipboard to a TPF, after one of its textures or at the end. `None` when nothing was copied.
pub fn paste_textures(project: &Project, view: u32, tpf: u32, after: Option<u32>) -> Result<Option<EditTextures>> {
    let bank = project.parts.get::<TextureBank>()?;
    let (_, _, content) = bank.tpf(tpf)?;
    check_editable(project, &content.tpf)?;
    let first = match after {
        Some(texture) => content.index_of(texture).ok_or_else(gone)? + 1,
        None => content.ids().len(),
    };
    let mut names = TextureNames::new(&content.tpf);
    let paste = |(index, texture): (usize, &Texture)| {
        let copy = copy_of(texture, names.take(&texture.name));
        let texture = Texture { platform: content.tpf.platform, ..copy };
        TextureChange::Insert { tpf, index, id: project.new_id(), texture }
    };
    let changes: Vec<_> = (first..).zip(bank.clipboard().iter()).map(paste).collect();
    let copied: Vec<_> = bank.clipboard().iter().map(|texture| texture.name.as_str()).collect();
    let step = step_name(project, "TEXVIEW_TextureList_Context_Action_Paste", &copied.join(", "));
    Ok(EditTextures::some(view, step, changes))
}

/// Changes fields of a texture. `None` when it has the values already.
pub fn change_texture(
    project: &Project,
    view: u32,
    texture: u32,
    step: impl Into<String>,
    fields: Vec<TextureField>,
) -> Result<Option<EditTextures>> {
    let found = project.parts.get::<TextureBank>()?.texture(texture)?;
    check_editable(project, &found.tpf.tpf)?;
    let changes = changes_of(texture, found.texture, fields)?;
    Ok(EditTextures::some(view, step, changes))
}

/// The changes that give a texture these values, without those that it has.
pub(crate) fn changes_of(id: u32, texture: &Texture, fields: Vec<TextureField>) -> Result<Vec<TextureChange>> {
    let floats = texture.float_struct.as_ref();
    let missing = || AppError::not_found("The texture has no such number");
    let mut changes = Vec::new();
    for field in fields {
        let is_same = match &field {
            TextureField::Name(name) => *name == texture.name,
            TextureField::Format(format) => *format == texture.format,
            TextureField::Flags1(flags) => *flags == texture.flags1,
            TextureField::Mipmaps(count) => *count == texture.mipmaps,
            TextureField::Bytes(bytes) => *bytes == texture.bytes,
            TextureField::FloatUnk00(value) => floats.ok_or_else(missing)?.unk00 == *value,
            TextureField::Float(index, value) => {
                let old = floats.and_then(|floats| floats.values.get(*index)).ok_or_else(missing)?;
                old.to_bits() == value.to_bits()
            }
        };
        if !is_same {
            changes.push(TextureChange::Set(id, field));
        }
    }
    Ok(changes)
}
