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
    /// The first three optional TPF floats, used as the baked lightmap HDR scale.
    pub hdr_scale: Option<sb_io::Vector3>,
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
        let hdr_scale = texture.float_struct.as_ref().and_then(|floats| match floats.values.as_slice() {
            [r, g, b, ..] => Some(sb_io::Vector3::new(*r, *g, *b)),
            _ => None,
        });
        Ok(Self { slot, width: data.width, height: data.height, hdr_scale, legacy_srgb_bc1: data.legacy_srgb_bc1 })
    }
}

impl TextureTables {
    /// A single-level grid of signed HDR samples in x, y, z order. The texture
    /// pools have a filtering sampler, so use half floats when the adapter does
    /// not support interpolation of full floats.
    pub fn upload_grid(
        self: &Arc<Self>,
        label: &str,
        dimensions: [i32; 3],
        samples: &[[f32; 4]],
    ) -> Result<TextureSlot, LoadError> {
        let [x, y, z] = dimensions;
        let kind = TextureKind::Volume;
        let size = super::data::check_size(kind, x, y, z)?;
        if (x as usize).checked_mul(y as usize).and_then(|n| n.checked_mul(z as usize)) != Some(samples.len()) {
            return Err(TextureError::Size(x, y, z).into());
        }
        let (format, bytes): (wgpu::TextureFormat, Arc<[u8]>) = if self.gpu().has(wgpu::Features::FLOAT32_FILTERABLE) {
            (
                wgpu::TextureFormat::Rgba32Float,
                samples.iter().flatten().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>().into(),
            )
        } else {
            let bytes: Vec<_> = samples.iter().flatten().flat_map(|&n| half::f16::from_f32(n).to_le_bytes()).collect();
            (wgpu::TextureFormat::Rgba16Float, bytes.into())
        };
        let data = TextureData {
            kind,
            format,
            width: size.width,
            height: size.height,
            depth: size.depth_or_array_layers,
            levels: 1,
            legacy_srgb_bc1: false,
            start: 0,
            layer_size: bytes.len(),
            bytes,
        };
        let slot = self.reserve(kind).ok_or(LoadError::Full(kind))?;
        slot.fill(upload(self.gpu(), label, &data)?)?;
        Ok(slot)
    }
}
