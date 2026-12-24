//! Images as textures (`TextureImport.cs`). Files are read and encoded without a lock, and all that worked is one step. The
//! options are the settings `TextureViewerImport_*`.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use sb_assets::tpf::{DxgiFormat, Texture};
use sb_assets::Tpf;
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use sb_texture::dds::HeaderStyle;
use sb_texture::{
    encode, full_mip_chain, get_info, is_image_file, suggest_format_byte, EncodeRequest, EncodedTexture, TextureInfo,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{gone, TextureBank};
use crate::edit::{
    changes_of, check_editable, history, same_name, EditTextures, TextureChange, TextureField, TextureNames,
    TextureViews,
};

/// What a new texture gets when there is none to take it from.
const BC7: DxgiFormat = DxgiFormat(98);

pub(super) fn register(r: &mut Registry) {
    r.task("texture/import/replace", |cx, args: ReplaceTexture| {
        replace_texture(&cx, args.view, args.texture, Path::new(&args.file))
    });
    r.task("texture/import/add", |cx, args: AddTextures| {
        let files: Vec<_> = args.files.into_iter().map(PathBuf::from).collect();
        add_textures(&cx, args.view, args.tpf, args.after, files)
    });
    r.task("texture/import/replace-folder", |cx, args: ReplaceFromFolder| {
        replace_from_folder(&cx, args.view, args.tpf, Path::new(&args.folder))
    });
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ReplaceTexture {
    pub view: u32,
    pub texture: u32,
    /// An image on the user's disk.
    pub file: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct AddTextures {
    pub view: u32,
    pub tpf: u32,
    /// The new ones come after this texture and get its format. Null takes the first one of the TPF.
    pub after: Option<u32>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ReplaceFromFolder {
    pub view: u32,
    pub tpf: u32,
    pub folder: String,
}

/// How an import went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct ImportReport {
    /// How many files are in the step. Nothing changed when it is 0.
    pub applied: usize,
    pub files: usize,
    /// One line for each file that failed.
    pub failed: Vec<String>,
    /// All of it, for the user.
    pub message: String,
}

/// One image to encode, with everything read from the editor up front.
struct Job {
    file: PathBuf,
    request: EncodeRequest,
    format: u8,
    /// `None` adds a texture.
    replaces: Option<u32>,
}

/// Counts for the message.
pub(super) struct Counts {
    pub files: usize,
    pub kept: usize,
    pub start: Instant,
}

impl Counts {
    pub fn new(files: usize) -> Self {
        Self { files, kept: 0, start: Instant::now() }
    }

    /// The report of an import that is over, which goes into the log too.
    pub fn report(self, words: &Localization, applied: usize, failed: Vec<String>) -> ImportReport {
        let time = self.start.elapsed().as_millis() as u64;
        // Nothing is encoded on the graphics card here
        let done = words.format("TEXVIEW_TexImport_Status_Done", &[&applied, &self.files, &0, &self.kept, &time]);
        tracing::info!("{}", words.format("TEXVIEW_TexImport_Log_Done", &[&applied, &self.files, &time]));
        let message = [done].into_iter().chain(failed.iter().cloned()).collect::<Vec<_>>().join("\n");
        ImportReport { applied, files: self.files, failed, message }
    }
}

pub(super) fn file_name(file: &Path) -> String {
    file.file_name().unwrap_or(file.as_os_str()).to_string_lossy().into_owned()
}

pub(super) fn read_image(file: &Path) -> Result<(Vec<u8>, String)> {
    let extension = file.extension().and_then(OsStr::to_str).map_or(String::new(), |extension| format!(".{extension}"));
    let data = std::fs::read(file).map_err(|error| AppError::not_found(error.to_string()))?;
    Ok((data, extension))
}

/// The line for the user about a file that failed. The log gets its whole path.
pub(super) fn failure(words: &Localization, file: &Path, error: &str) -> String {
    tracing::error!("{}", words.format("TEXVIEW_TexImport_Log_Failed", &[&file.to_string_lossy().as_ref(), &error]));
    format!("{}: {error}", file_name(file))
}

/// How the settings have an image encoded that takes the place of a texture.
fn request_like(info: &TextureInfo, settings: &Settings) -> EncodeRequest {
    let settings = &settings.texture_viewer;
    let format = match u32::try_from(settings.TextureViewerImport_Format) {
        Ok(chosen) if chosen > 0 => DxgiFormat(chosen),
        _ => info.format,
    };
    let size = |length: i32| usize::try_from(length).unwrap_or(0);
    let (width, height) = (size(info.width), size(info.height));
    let levels = size(info.mip_levels);
    EncodeRequest {
        format,
        // Old headers stay old, for games that don't know the new ones
        header: if info.dx10_header { HeaderStyle::Dx10 } else { HeaderStyle::Legacy },
        // It names the old format
        four_cc: info.four_cc.clone().filter(|_| format == info.format),
        mip_levels: match settings.TextureViewerImport_MipMode {
            1 => 0,
            2 => 1,
            // A full chain is one at the new size too
            _ if levels == full_mip_chain(width, height) => 0,
            _ => levels.max(1),
        },
        size: settings.TextureViewerImport_MatchSize.then_some((width, height)),
    }
}

fn game_of(project: &Project) -> Result<String> {
    Ok(format!("{:?}", project.parts.get::<ProjectModel>()?.descriptor.project_type))
}

fn replace_job(project: &Project, tpf: &Tpf, (id, index): (u32, usize), file: PathBuf) -> Result<Job> {
    let texture = &tpf.textures[index];
    let info = get_info(tpf, texture);
    let request = request_like(&info, &project.shared.get::<Settings>());
    let format = match request.format == info.format {
        true => texture.format,
        false => suggest_format_byte(&game_of(project)?, Some(tpf), request.format, Some(index)),
    };
    Ok(Job { file, request, format, replaces: Some(id) })
}

/// Replaces the image of a texture with a file.
pub fn replace_texture(cx: &TaskContext, view: u32, texture: u32, file: &Path) -> Result<ImportReport> {
    let (tpf, job) = cx.read(|project| {
        let found = project.parts.get::<TextureBank>()?.texture(texture)?;
        check_editable(project, &found.tpf.tpf)?;
        let job = replace_job(project, &found.tpf.tpf, (texture, found.index), file.to_owned())?;
        Ok((found.file.id, job))
    })?;
    run(cx, view, tpf, None, vec![job])
}

/// Adds each file as a texture with its name, in this order. They keep their own size, and get all mip levels unless the settings
/// say only the first.
pub fn add_textures(
    cx: &TaskContext,
    view: u32,
    tpf: u32,
    after: Option<u32>,
    files: Vec<PathBuf>,
) -> Result<ImportReport> {
    let (after, jobs) = cx.read(|project| {
        let (_, _, content) = project.parts.get::<TextureBank>()?.tpf(tpf)?;
        check_editable(project, &content.tpf)?;
        let after = after.or(content.ids().first().copied());
        let like = after.and_then(|after| content.index_of(after)).map(|index| &content.tpf.textures[index]);
        let info = like.map(|like| get_info(&content.tpf, like)).filter(|info| info.readable);
        let info = info.unwrap_or(TextureInfo {
            width: 0,
            height: 0,
            mip_levels: 0,
            format: BC7,
            dx10_header: true,
            kind: sb_assets::tpf::TexType::Texture,
            readable: true,
            four_cc: None,
        });
        let settings = project.shared.get::<Settings>();
        let mut request = EncodeRequest { size: None, ..request_like(&info, &settings) };
        if !matches!(settings.texture_viewer.TextureViewerImport_MipMode, 1 | 2) {
            request.mip_levels = 0;
        }
        let format = suggest_format_byte(&game_of(project)?, Some(&content.tpf), request.format, None);
        let job = |file| Job { file, request: request.clone(), format, replaces: None };
        Ok((after, files.into_iter().map(job).collect::<Vec<_>>()))
    })?;
    run(cx, view, tpf, after, jobs)
}

/// The images in a folder by their name without extension. A DDS file wins over others with the same name, because it is used as
/// it is when it fits.
pub(super) fn images_in(folder: &Path) -> Result<Vec<(String, PathBuf)>> {
    let failed = |error: std::io::Error| AppError::not_found(format!("{}: {error}", folder.display()));
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.is_file() && is_image_file(&file_name(&path)) {
            files.push(path);
        }
    }
    let is_dds = |path: &Path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("dds"));
    files.sort_by_cached_key(|path| (!is_dds(path), path.clone()));
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut names = HashMap::new();
    for path in files {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        names.entry(sb_io::encoding::to_lower_invariant(&name)).or_insert_with(|| found.push((name, path)));
    }
    Ok(found)
}

/// Replaces every texture of a TPF that has an image with its name in a folder.
pub fn replace_from_folder(cx: &TaskContext, view: u32, tpf: u32, folder: &Path) -> Result<ImportReport> {
    cx.read(|project| check_editable(project, &project.parts.get::<TextureBank>()?.tpf(tpf)?.2.tpf))?;
    let images = images_in(folder)?;
    let (jobs, textures) = cx.read(|project| {
        let (_, _, content) = project.parts.get::<TextureBank>()?.tpf(tpf)?;
        let mut jobs = Vec::new();
        for (index, (id, texture)) in content.textures().enumerate() {
            if let Some((_, file)) = images.iter().find(|(name, _)| same_name(name, &texture.name)) {
                jobs.push(replace_job(project, &content.tpf, (id, index), file.clone())?);
            }
        }
        Ok((jobs, content.ids().len()))
    })?;
    if jobs.is_empty() {
        let words = cx.shared().get::<Localization>();
        let folder = folder.to_string_lossy();
        let message = words.format("TEXVIEW_TexImport_Status_No_Matches", &[&textures, &folder.as_ref()]);
        return Ok(ImportReport { message, ..ImportReport::default() });
    }
    run(cx, view, tpf, None, jobs)
}

/// Encodes the images and makes one step of those that worked. Nothing changes when it is cancelled.
fn run(cx: &TaskContext, view: u32, tpf: u32, after: Option<u32>, jobs: Vec<Job>) -> Result<ImportReport> {
    let words = cx.shared().get::<Localization>();
    let mut counts = Counts::new(jobs.len());
    let mut failed = Vec::new();
    let mut done = Vec::new();
    for (index, job) in jobs.into_iter().enumerate() {
        cx.progress(index, counts.files)?;
        cx.message(file_name(&job.file));
        let encoded = read_image(&job.file)
            .map_err(|error| error.message)
            .and_then(|(data, extension)| encode(&data, &extension, &job.request).map_err(|error| error.to_string()));
        match encoded {
            Ok(encoded) => {
                counts.kept += usize::from(encoded.passed_through);
                done.push((job, encoded));
            }
            Err(error) => failed.push(failure(&words, &job.file, &error)),
        }
    }
    cx.progress(counts.files, counts.files)?;
    if done.is_empty() {
        return Ok(counts.report(&words, 0, failed));
    }

    let applied = cx.uncancellable().edit(|project| {
        project.parts.get::<TextureViews>()?.get(view)?;
        project.take_back()?;
        let is_new = done.iter().any(|(job, _)| job.replaces.is_none());
        let names: Vec<_> = done.iter().map(|(job, _)| file_name(&job.file)).collect();
        let (changes, applied) = changes(project, tpf, after, done)?;
        let key = match is_new {
            true => "TEXVIEW_InternalFileList_Context_Add_Texture",
            false => "TEXVIEW_TextureList_Context_Action_Replace",
        };
        let step = format!("{}: {}", words.get(key), names.join(", "));
        if let Some(action) = EditTextures::some(view, step, changes) {
            project.execute(history(view), Box::new(action))?;
        }
        Ok(applied)
    })?;
    Ok(counts.report(&words, applied, failed))
}

/// Also how many files are in them.
fn changes(
    project: &Project,
    tpf: u32,
    after: Option<u32>,
    done: Vec<(Job, EncodedTexture)>,
) -> Result<(Vec<TextureChange>, usize)> {
    let bank = project.parts.get::<TextureBank>()?;
    let (mut changes, mut applied) = (Vec::new(), 0);
    let mut added = Vec::new();
    for (job, encoded) in done {
        let mipmaps = encoded.mip_levels.clamp(1, 255) as u8;
        let bytes: Arc<[u8]> = encoded.dds.into();
        let Some(id) = job.replaces else {
            added.push((job, mipmaps, bytes));
            continue;
        };
        // It can have been removed meanwhile
        let Ok(found) = bank.texture(id) else { continue };
        let fields = vec![TextureField::Bytes(bytes), TextureField::Format(job.format), TextureField::Mipmaps(mipmaps)];
        changes.extend(changes_of(id, found.texture, fields)?);
        applied += 1;
    }
    if !added.is_empty() {
        let (_, _, content) = bank.tpf(tpf).map_err(|_| gone())?;
        // The end when the texture before them was removed meanwhile
        let first = after.and_then(|after| content.index_of(after)).map_or(content.ids().len(), |index| index + 1);
        let mut names = TextureNames::new(&content.tpf);
        for (index, (job, mipmaps, bytes)) in (first..).zip(added) {
            let texture = Texture {
                name: names.take(&job.file.file_stem().unwrap_or_default().to_string_lossy()),
                platform: content.tpf.platform,
                format: job.format,
                mipmaps,
                bytes,
                ..Texture::default()
            };
            changes.push(TextureChange::Insert { tpf, index, id: project.new_id(), texture });
            applied += 1;
        }
    }
    Ok((changes, applied))
}
