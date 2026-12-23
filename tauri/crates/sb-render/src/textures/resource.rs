use std::sync::Arc;

use sb_assets::tpf::Texture;

use super::{
    upload, FillError, Sizes, TextureData, TextureError, TextureKind, TextureSlot, TextureTables, UploadError,
};

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error(transparent)]
    Texture(#[from] TextureError),
    #[error(transparent)]
    Upload(#[from] UploadError),
    #[error(transparent)]
    Fill(#[from] FillError),
    #[error("there is no room for more textures")]
    Full(TextureKind),
}

impl LoadError {
    /// Whether the texture is left out on purpose, as in the C#, so that nobody needs to be told
    pub fn is_expected(&self) -> bool {
        matches!(self, Self::Texture(TextureError::NotShown(_)))
    }
}

/// A texture of a TPF that shaders can read
pub struct TextureResource {
    pub slot: TextureSlot,
    /// As the file says. The texture in the slot is up to 3 pixels larger if it is compressed.
    pub width: u32,
    pub height: u32,
    /// See [`TextureData::legacy_srgb_bc1`]
    pub legacy_srgb_bc1: bool,
}

impl TextureResource {
    /// Does all of it on the calling thread, which should be one that loads: large textures take a while.
    ///
    /// Where the index is needed before the texture is there, do it in steps instead: [`TextureData::from_tpf`] says the
    /// kind, then [`TextureTables::reserve`], [`upload`] and [`TextureSlot::fill`], which tells whoever waits
    /// ([`TextureSlot::when_filled`]).
    pub fn load(tables: &Arc<TextureTables>, texture: &Texture, sizes: Sizes) -> Result<Self, LoadError> {
        let data = TextureData::from_tpf(texture, sizes)?;
        let slot = tables.reserve(data.kind).ok_or(LoadError::Full(data.kind))?;
        slot.fill(upload(tables.gpu(), &texture.name, &data)?)?;
        Ok(Self { slot, width: data.width, height: data.height, legacy_srgb_bc1: data.legacy_srgb_bc1 })
    }
}
