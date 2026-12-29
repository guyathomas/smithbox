use std::sync::Arc;

use sb_core::app_host::crash::guarded;
use wgpu::{
    ErrorFilter, TextureDimension, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
    TextureViewDimension,
};

use super::{TextureKind, TextureTables};

/// A texture that a table can't hold. With it in the table, no texture could be drawn any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the texture can't be in a table: {0}")]
pub struct FillError(&'static str);

impl TextureKind {
    pub(super) fn view_dimension(self) -> TextureViewDimension {
        match self {
            Self::D2 => TextureViewDimension::D2,
            Self::Cube => TextureViewDimension::Cube,
            Self::Volume => TextureViewDimension::D3,
        }
    }

    /// Of all levels, and of the first layer if there are several and it isn't a cube
    pub(super) fn view(self, texture: &wgpu::Texture) -> TextureView {
        texture.create_view(&TextureViewDescriptor {
            dimension: Some(self.view_dimension()),
            array_layer_count: Some(if self == Self::Cube { 6 } else { 1 }),
            ..Default::default()
        })
    }
}

/// A place in one of the [`TextureTables`]. Dropping it frees the place at once, so another texture can be there in the next
/// [`TextureTables::update`]: whatever a frame draws must hold its slots until the frame has taken its groups.
///
/// The memory of a texture is free after an update, and once no frame draws it any more. Where no viewport draws, who drops
/// slots must call it. After a load without a frame, call [`Gpu::wait`](crate::gpu_core::Gpu::wait) once, which frees what
/// the last textures were sent through.
pub struct TextureSlot {
    tables: Arc<TextureTables>,
    kind: TextureKind,
    index: u16,
}

impl TextureSlot {
    pub(super) fn new(tables: Arc<TextureTables>, kind: TextureKind, index: u16) -> Self {
        Self { tables, kind, index }
    }

    pub fn kind(&self) -> TextureKind {
        self.kind
    }

    /// What a shader finds the texture by. It stays the same for as long as the slot is there.
    pub fn index(&self) -> u16 {
        self.index
    }

    /// An image made by an editor, such as the FaceGen texture. Replacing it
    /// preserves the index already written to the character's materials.
    pub fn fill_srgb(&self, label: &str, width: u32, height: u32, rgba: Vec<u8>) -> Result<(), super::LoadError> {
        if self.kind != TextureKind::D2 {
            return Err(FillError("an RGBA image needs a 2D slot").into());
        }
        super::data::check_size(self.kind, width as i32, height as i32, 1)?;
        let bytes = rgba.len();
        if (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)) != Some(bytes) {
            return Err(FillError("the image does not have four bytes per pixel").into());
        }
        let data = super::TextureData {
            kind: self.kind,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            width,
            height,
            depth: 1,
            levels: 1,
            legacy_srgb_bc1: false,
            start: 0,
            layer_size: bytes,
            bytes: rgba.into(),
        };
        self.fill(super::upload(self.tables.gpu(), label, &data)?)?;
        Ok(())
    }

    /// Puts a texture into the slot, in place of the one before if there was one. It can't be a depth texture, or any that
    /// can't be filtered: a pass must bind those by itself.
    ///
    /// It can be one that is drawn to, such as a volume of light, but not in a pass that binds the group it is in. wgpu
    /// refuses that even if no shader reads it.
    pub fn fill(&self, texture: wgpu::Texture) -> Result<(), FillError> {
        self.check(&texture)?;
        // One that could not be made looks like any other until it is used
        let scope = self.tables.gpu().device.push_error_scope(ErrorFilter::Validation);
        let view = self.kind.view(&texture);
        if pollster::block_on(scope.pop()).is_some() {
            return Err(FillError("it could not be made, or was destroyed"));
        }
        for callback in self.tables.table(self.kind).fill(self.index, texture, view) {
            if guarded(callback).is_none() {
                self.tables.gpu().report("a callback panicked".to_owned());
            }
        }
        self.tables.tell_filled();
        Ok(())
    }

    fn check(&self, texture: &wgpu::Texture) -> Result<(), FillError> {
        let dimension = if self.kind == TextureKind::Volume { TextureDimension::D3 } else { TextureDimension::D2 };
        let is_cube = texture.depth_or_array_layers() >= 6 && texture.width() == texture.height();
        let sample_type = texture.format().sample_type(None, Some(self.tables.gpu().device.features()));
        let problem = if texture.dimension() != dimension || (self.kind == TextureKind::Cube && !is_cube) {
            "it has the wrong shape"
        } else if texture.sample_count() != 1 {
            "it has several samples per pixel"
        } else if !texture.usage().contains(TextureUsages::TEXTURE_BINDING) {
            "it wasn't made to be read by shaders"
        } else if sample_type != Some(TextureSampleType::Float { filterable: true }) {
            "its format can't be filtered"
        } else {
            return Ok(());
        };
        Err(FillError(problem))
    }

    /// The texture, or `None` until there is one. Never call `destroy` on it: no frame that binds the table is drawn then.
    pub fn texture(&self) -> Option<wgpu::Texture> {
        self.tables.table(self.kind).texture(self.index)
    }

    /// Runs `callback` when the slot is filled, on the thread that does it. It should only leave a message. False, and it is
    /// never called, if the slot is filled already.
    ///
    /// Shaders see the texture after the next [`TextureTables::update`]. If the slot is dropped first, the callback is too.
    pub fn when_filled(&self, callback: impl FnOnce() + Send + 'static) -> bool {
        self.tables.table(self.kind).wait(self.index, Box::new(callback))
    }
}

impl Drop for TextureSlot {
    fn drop(&mut self) {
        self.tables.table(self.kind).free(self.index);
    }
}
