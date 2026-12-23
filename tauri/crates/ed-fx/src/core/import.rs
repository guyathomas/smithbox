//! Turns a file that the user picks into a texture, model or animation as the game's binders have them: like one of the
//! game's own files of that kind.

use super::{text, FxBank, PendingResource, ResourceKind, ResourceSample, SampleSource};
use sb_assets::flver::{flver0::Flver0, flver2::Flver2};
use sb_assets::tpf::{Dds, DxgiFormat, Platform, Texture, Tpf};
use sb_containers::{Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, InFile, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_project::project_model::{containers_game, read_options, FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text};
use sb_settings::Settings;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

const BC3: DxgiFormat = DxgiFormat(77);
const BC7: DxgiFormat = DxgiFormat(98);
const BC7_SRGB: DxgiFormat = DxgiFormat(99);

/// What an import needs to know of images.
pub trait TextureCodec: Sync {
    /// Makes a DDS file of an image or of another DDS file, with all mipmaps. The extension has the dot: `.png`.
    fn encode(&self, file: &[u8], extension: &str, format: DxgiFormat) -> Result<Vec<u8>>;

    /// The number that a texture of this format usually has in a TPF of the game.
    fn format_byte(&self, game: ProjectType, format: DxgiFormat) -> u8;

    /// The DDS file with the compression named as the games do: `ATI2`, where most tools write `BC5U`.
    fn with_game_names(&self, dds: Vec<u8>) -> Vec<u8>;
}

/// The extensions of the files that can be picked for a kind, without the dot.
pub fn extensions(kind: ResourceKind) -> &'static [&'static str] {
    match kind {
        ResourceKind::Texture => &["tpf", "dds", "png", "tga", "tif", "tiff", "bmp", "jpg", "jpeg", "webp", "dcx"],
        ResourceKind::Model => &["flver", "flv", "dcx"],
        ResourceKind::Animation => &["anibnd", "dcx"],
    }
}

/// Why a file can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    EmptyTpf,
    NotFlver,
    /// `FLVER0` and `FLVER2`: that of the file, and that of the game.
    OtherFlver {
        found: &'static str,
        wanted: &'static str,
    },
    NotAnibnd,
    Other(AppError),
}

impl<E: Into<AppError>> From<E> for ImportError {
    fn from(error: E) -> Self {
        Self::Other(error.into())
    }
}

impl ImportError {
    /// With the reason in the user's language.
    pub fn into_app_error(self, text: &Text) -> AppError {
        AppError::invalid(match self {
            Self::EmptyTpf => text("FX_Resource_Import_Empty_Tpf", &[]),
            Self::NotFlver => text("FX_Resource_Import_Not_Flver", &[]),
            Self::OtherFlver { found, wanted } => text("FX_Resource_Import_Wrong_Flver", &[found, wanted]),
            Self::NotAnibnd => text("FX_Resource_Import_Not_Anibnd", &[]),
            Self::Other(error) => return error,
        })
    }
}

/// A TPF with one texture of this name, made of the first texture of a TPF, a DDS file or an image. One in a format that
/// the game's textures don't have is encoded again, as is an uncompressed one for a console, which has other channels.
pub fn texture_from(
    file: &[u8],
    extension: &str,
    name: &str,
    sample: Option<&ResourceSample>,
    game: ProjectType,
    codec: &dyn TextureCodec,
    options: &ReadOptions,
) -> Result<Vec<u8>, ImportError> {
    let (file, _) = sb_containers::unwrap_dcx(file, options)?;
    let template = sample.and_then(|sample| sample.tpf.as_ref());
    let is_console = template.is_some_and(|tpf| tpf.platform != Platform::Pc);
    let has_format = |format: DxgiFormat| sample.is_some_and(|sample| sample.formats.contains_key(&format.0));
    let has_formats = sample.is_some_and(|sample| !sample.formats.is_empty());
    let is_bc7 = has_format(BC7) || has_format(BC7_SRGB) || !has_formats && !is_console;
    let target = if is_bc7 { BC7 } else { BC3 };

    let mut dds: Vec<u8> = if extension == ".tpf" || Tpf::is(&file) {
        let tpf = Tpf::from_bytes_with(&file, options.ignore_asserts)?;
        tpf.textures.first().ok_or(ImportError::EmptyTpf)?.headerize()?.to_vec()
    } else if extension == ".dds" {
        file.into_owned()
    } else {
        codec.encode(&file, extension, target)?
    };
    let mut format = Dds::from_bytes(&dds)?.dxgi_format();
    let is_usable = (!has_formats || has_format(format)) && (!is_console || is_block_compressed(format));
    if !is_usable {
        dds = codec.encode(&dds, ".dds", target)?;
        format = Dds::from_bytes(&dds)?.dxgi_format();
    }
    let known = sample.and_then(|sample| sample.formats.get(&format.0)).copied();
    let format_byte = known.unwrap_or_else(|| codec.format_byte(game, format));
    Ok(wrap_texture(codec.with_game_names(dds), name, template, format_byte)?)
}

fn is_block_compressed(format: DxgiFormat) -> bool {
    matches!(format.0, 70..=84 | 94..=99)
}

/// A TPF made like another one.
fn wrap_texture(dds: Vec<u8>, name: &str, template: Option<&Tpf>, format: u8) -> sb_io::Result<Vec<u8>> {
    let mut tpf = Tpf::default();
    if let Some(template) = template {
        (tpf.platform, tpf.encoding, tpf.flag2) = (template.platform, template.encoding, template.flag2);
    }
    let mut texture = Texture::from_dds(name, format, 0, dds.into(), tpf.platform)?;
    let textures = template.map_or(&[][..], |template| &template.textures);
    // The older games have 0 there whatever the DDS says
    if textures.first().is_some_and(|like| like.mipmaps == 0) {
        texture.mipmaps = 0;
    }
    let like = textures.iter().find_map(|texture| texture.header.as_ref());
    if let (Some(header), Some(like)) = (&mut texture.header, like) {
        (header.unk1, header.unk2, header.unk3, header.remap) = (like.unk1, like.unk2, like.unk3, like.remap);
    }
    tpf.textures.push(texture);
    tpf.to_bytes()
}

/// A FLVER file as the binders have it. It must be of the same kind as the game's models: FLVER0 in Demon's Souls, FLVER2 in
/// the others.
pub fn model_from(file: &[u8], sample: Option<&ResourceSample>, options: &ReadOptions) -> Result<Vec<u8>, ImportError> {
    let (file, _) = sb_containers::unwrap_dcx(file, options)?;
    let found = flver_kind(&file).ok_or(ImportError::NotFlver)?;
    match sample.and_then(|sample| flver_kind(&sample.bytes)) {
        Some(wanted) if wanted != found => Err(ImportError::OtherFlver { found, wanted }),
        _ => store(file, sample),
    }
}

fn flver_kind(file: &[u8]) -> Option<&'static str> {
    if Flver2::is(file) {
        return Some("FLVER2");
    }
    Flver0::is(file).then_some("FLVER0")
}

/// An `.anibnd` file as the binders have it.
pub fn animation_from(
    file: &[u8],
    sample: Option<&ResourceSample>,
    options: &ReadOptions,
) -> Result<Vec<u8>, ImportError> {
    let (file, _) = sb_containers::unwrap_dcx(file, options)?;
    match Bnd4::is(&file) || Bnd3::is(&file) {
        true => store(file, sample),
        false => Err(ImportError::NotAnibnd),
    }
}

/// Compressed if the game's own file is.
fn store(plain: Cow<[u8]>, sample: Option<&ResourceSample>) -> Result<Vec<u8>, ImportError> {
    match sample.map(|sample| sample.compression) {
        None | Some(DcxType::None | DcxType::Unknown) => Ok(plain.into_owned()),
        Some(compression) => Ok(sb_containers::compress(&plain, compression)?),
    }
}

/// A file that the user wants an effect to have.
#[derive(Debug, Clone)]
pub struct NewImport {
    /// The effect. The file goes into the binders that have its resources.
    pub doc: DocId,
    pub kind: ResourceKind,
    pub id: i32,
    /// The letter in the names of textures: see [`FxBank::resource_stem`].
    pub texture_type: Option<String>,
    pub path: PathBuf,
}

/// What an import has to know of the bank.
struct Plan {
    name: String,
    file_name: String,
    binders: Vec<FileEntry>,
    sample: Option<SampleSource>,
    /// [`FxBank::saves`] when the binder of the sample wasn't read yet.
    saves: u32,
    game: ProjectType,
    files: ProjectFiles,
    options: ReadOptions,
    text: Text,
}

/// Reads a file and lets it wait for the next save. The first import into a binder reads the whole binder.
pub fn import_resource(cx: &TaskContext, new: &NewImport, codec: &dyn TextureCodec) -> Result<Arc<PendingResource>> {
    let plan = cx.read(|project| {
        let bank = project.parts.get::<FxBank>()?;
        let model = project.parts.get::<ProjectModel>()?;
        let game = model.descriptor.project_type;
        let options = read_options(containers_game(game)?, &project.shared.get::<Settings>());
        bank.plan(new, game, model.files.clone(), options)
    })?;
    let file = std::fs::read(&new.path).in_file(&new.path)?;
    let sample = plan.read_sample();
    let bytes = plan.build(new, &file, sample.as_deref(), codec).map_err(|error| error.into_app_error(&plan.text))?;
    cx.edit(|project| {
        let bank = project.parts.get_mut::<FxBank>()?;
        if !bank.has(new.doc) {
            return Err(bank.gone());
        }
        // After a save the binder may have another file in its place
        if let Some(source) = plan.sample.as_ref().filter(|_| bank.saves() == plan.saves) {
            bank.keep_sample(source, &sample);
        }
        let Plan { name, file_name, binders, .. } = &plan;
        let resource = bank.stage_file(new.kind, name, file_name, bytes.clone(), binders, sample.as_deref())?;
        project.update_unsaved();
        Ok(resource)
    })
}

impl FxBank {
    fn plan(&self, new: &NewImport, game: ProjectType, files: ProjectFiles, options: ReadOptions) -> Result<Plan> {
        if new.id <= 0 {
            return Err(AppError::invalid((self.text)("FX_Inspector_Resource_Import_Id_Invalid", &[])));
        }
        let binders = self.resource_binders(self.entry(new.doc)?);
        let name = self.resource_stem(new.kind, new.id, new.texture_type.as_deref());
        Ok(Plan {
            file_name: format!("{name}{}", self.resource_extension(new.kind)),
            name,
            saves: self.saves(),
            sample: binders.first().and_then(|binder| self.sample_source(new.kind, binder)),
            binders,
            game,
            files,
            options,
            text: self.text.clone(),
        })
    }
}

impl Plan {
    /// Without a sample, the file is made as most games have it.
    fn read_sample(&self) -> Option<Arc<ResourceSample>> {
        let source = self.sample.as_ref()?;
        source.read(&self.files, &self.options).unwrap_or_else(|error| {
            tracing::warn!("{}: {error}", (self.text)("FX_Data_Failed_Read_Sample", &[source.path().as_str()]));
            None
        })
    }

    fn build(
        &self,
        new: &NewImport,
        file: &[u8],
        sample: Option<&ResourceSample>,
        codec: &dyn TextureCodec,
    ) -> Result<Vec<u8>, ImportError> {
        let extension = text::extension(&new.path.to_string_lossy());
        match new.kind {
            ResourceKind::Texture => {
                texture_from(file, &extension, &self.name, sample, self.game, codec, &self.options)
            }
            ResourceKind::Model => model_from(file, sample, &self.options),
            ResourceKind::Animation => animation_from(file, sample, &self.options),
        }
    }
}
