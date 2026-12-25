//! The icons beside the fields of params (`IconManager.cs`): from the cells of the menus' sheets, or for Dark Souls II from a file
//! for each icon. They are there with the Texture Editor or without it. What isn't saved in the editor yet shows.
//!
//! - [`files`]: the TPFs they are taken from, which the images of movies share.
//! - [`find`]: which cell or file an icon is.
//! - [`grids`]: the cells of sheets that no layout describes. [`direct`]: the icons of Dark Souls II.

pub mod direct;
pub(crate) mod files;
pub mod find;
pub mod grids;

use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::event::TexturesSaved;
use sb_contract::services::thumbnails::{Picture, PictureOf, Thumbnails};
use sb_contract::services::ProjectExtension;
use sb_contract::{Bytes, Event, Host, Part, Project, Registry, Result, TaskContext};
use sb_texture::resize;

use crate::bank::TextureBank;
use crate::layouts::bank::{LayoutBank, LayoutContainer};
use crate::pictures::viewer::{failed, with_head};
use crate::pictures::Pictures;
use direct::DirectIcons;
use files::SheetFiles;
use find::{find, Icon, IconOf, Maps};

/// What was found out about the icons, until something changes. Every project has it.
#[derive(Debug, Default)]
pub struct Icons {
    /// The user wants to see the files as they are now, so what the editor read before doesn't count unless it was edited.
    is_reloaded: bool,
    known: Arc<Known>,
    pictures: Pictures,
}

impl Part for Icons {}

#[derive(Debug, Default)]
struct Known {
    /// Held while files are read, one task at a time.
    reading: Mutex<()>,
    /// The layouts as they are in the files, for when the editor hasn't loaded them.
    layouts: Mutex<Option<Arc<Vec<LayoutContainer>>>>,
    direct: Mutex<Option<Arc<DirectIcons>>>,
    maps: Mutex<Maps>,
}

impl Icons {
    /// Another one means that an icon can be another one.
    fn version(project: &Project) -> String {
        let files = project.parts.get::<SheetFiles>().map_or(0, SheetFiles::reloads);
        let layouts = project.parts.get::<LayoutBank>().map_or(0, LayoutBank::version);
        let textures = project.parts.get::<TextureBank>().map_or(0, TextureBank::version);
        format!("{files}.{layouts}.{textures}")
    }

    /// Everything is read again when it is needed next.
    fn forget(project: &mut Project, is_reloaded: bool) {
        if let Ok(icons) = project.parts.get_mut::<Self>() {
            *icons = Self { is_reloaded, ..Self::default() };
        }
        if let Ok(files) = project.parts.get_mut::<SheetFiles>() {
            files.forget();
        }
    }

    /// The editor wrote these files, so they aren't any more what was read of them.
    pub(crate) fn written(project: &mut Project) {
        let is_reloaded = project.parts.get::<Self>().is_ok_and(|icons| icons.is_reloaded);
        Self::forget(project, is_reloaded);
    }
}

pub fn register(r: &mut Registry) {
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
    r.service::<dyn Thumbnails>(Arc::new(IconThumbnails));
    // It can be another one after each change of a document, and when textures were saved
    r.query("texture/icon/version", |project, (): ()| Ok(Icons::version(project)));
    r.task("texture/icon/picture", picture);
    r.edit("texture/icon/reload", |project, (): ()| {
        Icons::forget(project, true);
        project.emit(Event::TexturesSaved(TexturesSaved { project: project.id, files: Vec::new() }));
        Ok(())
    });
}

struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, _: &Arc<Host>, project: &mut Project) -> Result<()> {
        project.parts.insert(Icons::default());
        project.parts.insert(SheetFiles::default());
        Ok(())
    }
}

/// The width and height of an icon as little-endian numbers of 32 bits, then its pixels, four bytes each, and then a text that says
/// where it is from. Empty when there is no such icon.
#[allow(clippy::needless_pass_by_value)]
fn picture(cx: TaskContext, of: IconOf) -> Result<Bytes> {
    let Some((icon, image)) = pixels(&cx, &of)? else { return Ok(Bytes(Vec::new())) };
    let mut answer = with_head(&[image.width(), image.height()], image.pixels());
    answer.0.extend(icon.about.as_bytes());
    Ok(answer)
}

fn pixels(cx: &TaskContext, of: &IconOf) -> Result<Option<(Icon, sb_texture::Image)>> {
    let Some(icon) = find(cx, of)? else { return Ok(None) };
    let pictures = cx.read(|project| Ok(project.parts.get::<Icons>()?.pictures.share()))?;
    let image = crate::movies::images::cut(cx, &pictures, &icon.tpf, icon.index, icon.rect)?;
    Ok(image.map(|image| (icon, image)))
}

/// Answers for [`PictureOf::Icon`].
struct IconThumbnails;

impl Thumbnails for IconThumbnails {
    fn picture(&self, cx: &TaskContext, subject: &PictureOf, size: u32) -> Result<Option<Picture>> {
        let PictureOf::Icon { group, prefixes, id } = subject else { return Ok(None) };
        let of = IconOf { group: group.clone(), prefixes: prefixes.clone(), id: *id };
        let Some((_, mut image)) = pixels(cx, &of)? else { return Ok(None) };
        let largest = image.width().max(image.height());
        let size = size.max(1) as usize;
        if largest > size {
            let scaled = |length: usize| (length * size / largest).max(1);
            image = resize(&image, scaled(image.width()), scaled(image.height())).map_err(failed)?;
        }
        Ok(Some(Picture { width: image.width() as u32, height: image.height() as u32, rgba: image.into_pixels() }))
    }
}
