//! Pictures of the models of a project, for browsers. C#: `ModelPreviewBrowser` and `AssetBrowserTool`. See
//! `docs/formats/core-preview-tools.md`.

use std::collections::BTreeMap;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use parking_lot::Mutex;
use sb_assets::tpf::DxgiFormat;
use sb_contract::event::PreviewsChanged;
use sb_contract::services::thumbnails::{Picture, PictureOf, Thumbnails};
use sb_contract::services::ProjectExtension;
use sb_contract::{AppError, Bytes, Event, Host, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::ProjectModel;
use sb_render::flver_model::ModelLoader;
use sb_render::previews::{ModelKind, ModelPreviews, PreviewModel, PreviewState};
use sb_render::resources::{LoadSettings, Loaders, Resources};
use sb_render::viewport_host::{Card, Graphics};
use sb_settings::Settings;
use sb_texture::resize;
use sb_texture::Image;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::composition::model_choices;

pub fn register(r: &mut Registry) {
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
    r.service::<dyn Thumbnails>(Arc::new(ModelThumbnails));
    r.query("preview/assets", |project, args: Search| assets(project, &args));
    r.task("preview/models/show", |cx, args: Show| show(&cx, args));
    r.query("preview/models/picture", |project, model: ModelToPreview| picture(project, model));
    r.edit("preview/models/clear", |project, (): ()| {
        if let Some(made) = Previews::find(project)? {
            made.previews.clear();
        }
        project.emit(Event::PreviewsChanged(PreviewsChanged { project: project.id }));
        Ok(())
    });
}

struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, _: &Arc<Host>, project: &mut Project) -> Result<()> {
        project.parts.insert(Previews::default());
        Ok(())
    }
}

/// The previews of a project
#[derive(Clone, Default)]
struct Previews(Arc<Inner>);

#[derive(Default)]
struct Inner {
    /// Once somebody has asked for a picture
    made: Mutex<Option<Arc<Made>>>,
    /// Held while they are made, which can take seconds
    making: Mutex<()>,
    /// What each browser shows. There can be several, in different editors.
    shown: Mutex<BTreeMap<String, Vec<PreviewModel>>>,
}

impl Part for Previews {}

/// Dropped from the top, so the previews end before what they load with
struct Made {
    previews: ModelPreviews,
    _resources: Arc<Resources>,
    card: Arc<Card>,
}

impl Made {
    fn new(cx: &TaskContext, card: Arc<Card>) -> Result<Self> {
        let project = cx.read(|project| project.parts.get::<ProjectModel>().cloned())?;
        let (id, settings) = (cx.project()?, cx.shared().get::<Settings>());
        // Textures aren't loaded for previews, so there is no need to know the materials
        let models = ModelLoader::new(card.resources.clone(), settings.viewport.clone(), |_| None);
        let loaders = Loaders::default().with(move |data, context| models.load(data, context));
        let options = LoadSettings::of(&settings, project.descriptor.project_type, "Model Previews");
        let tables = card.resources.textures.clone();
        let resources = Arc::new(Resources::new(project, card.gpu.clone(), tables, loaders, options)?);
        let host = Arc::downgrade(cx.host());
        let changed = move |_: &PreviewModel| {
            if let Some(host) = host.upgrade() {
                host.emit(Event::PreviewsChanged(PreviewsChanged { project: id }));
            }
        };
        let previews = ModelPreviews::new(cx.shared(), &card, &resources, changed)?;
        Ok(Self { previews, _resources: resources, card })
    }
}

impl Previews {
    /// Makes them first if they aren't there, or if their graphics card was lost
    fn made(&self, cx: &TaskContext) -> Result<Arc<Made>> {
        let _making = self.0.making.lock();
        let card = cx.shared().get::<Graphics>().card(cx.shared())?;
        if let Some(made) = self.0.made.lock().clone().filter(|made| Arc::ptr_eq(&made.card, &card)) {
            return Ok(made);
        }
        let made = Arc::new(Made::new(cx, card)?);
        let before = self.0.made.lock().replace(made.clone());
        drop(before);
        Ok(made)
    }

    fn find(project: &Project) -> Result<Option<Arc<Made>>> {
        Ok(project.parts.get::<Self>()?.0.made.lock().clone())
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AssetSearch")]
struct Search {
    filter: String,
    exact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct AssetRow {
    pub id: String,
    /// Empty if it has none
    pub alias: String,
}

/// The assets of the project, or objects in the older games
fn assets(project: &Project, search: &Search) -> Result<Vec<AssetRow>> {
    let filter = Filter::parse(&search.filter, search.exact);
    let choices = model_choices::assets(project.parts.get::<ProjectModel>()?).into_iter();
    let found = choices.filter(|choice| filter.matches(&Candidate::new(&choice.id).alias(&choice.alias)));
    Ok(found.map(|choice| AssetRow { id: choice.id, alias: choice.alias }).collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PreviewKind {
    Character,
    /// Also the objects of the older games
    Asset,
    MapPiece,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
pub struct ModelToPreview {
    pub id: String,
    pub kind: PreviewKind,
    /// Whose piece it is. Empty for the others.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub map: Option<String>,
}

impl From<ModelToPreview> for PreviewModel {
    fn from(model: ModelToPreview) -> Self {
        let kind = match model.kind {
            PreviewKind::Character => ModelKind::Character,
            PreviewKind::Asset => ModelKind::Asset,
            PreviewKind::MapPiece => ModelKind::MapPiece,
        };
        Self { id: model.id, kind, map: model.map.unwrap_or_default() }
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ShowPreviews")]
struct Show {
    /// What the browser is called. What it showed before counts no more.
    browser: String,
    /// What is on the screen or near it. The first are drawn first.
    models: Vec<ModelToPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ModelPreview {
    Pending,
    /// `preview/models/picture` has it. The number is another one when it was drawn again.
    Ready {
        number: u32,
    },
    Unavailable {
        reason: String,
    },
}

/// How it stands with each of the models. Fails without a graphics card that can draw them.
fn show(cx: &TaskContext, args: Show) -> Result<Vec<ModelPreview>> {
    let previews = cx.read(|project| project.parts.get::<Previews>().cloned())?;
    let models: Vec<PreviewModel> = args.models.into_iter().map(Into::into).collect();
    let is_there = previews.0.made.lock().is_some();
    if models.is_empty() && !is_there {
        return Ok(Vec::new());
    }
    let made = previews.made(cx)?;
    let mut shown = previews.0.shown.lock();
    if models.is_empty() {
        shown.remove(&args.browser);
    } else {
        shown.insert(args.browser, models.clone());
    }
    made.previews.show(shown.values().flatten().cloned().collect());
    drop(shown);
    let state = |model| match made.previews.get(model) {
        PreviewState::Pending => ModelPreview::Pending,
        PreviewState::Ready { number, .. } => ModelPreview::Ready { number },
        PreviewState::Unavailable(reason) => ModelPreview::Unavailable { reason: reason.to_string() },
    };
    Ok(models.iter().map(state).collect())
}

/// A PNG. Empty if it isn't there any more.
fn picture(project: &Project, model: ModelToPreview) -> Result<Bytes> {
    let state = Previews::find(project)?.map(|made| made.previews.get(&model.into()));
    Ok(Bytes(match state {
        Some(PreviewState::Ready { png, .. }) => png.to_vec(),
        _ => Vec::new(),
    }))
}

/// Answers for [`PictureOf::Model`]
struct ModelThumbnails;

impl Thumbnails for ModelThumbnails {
    fn picture(&self, cx: &TaskContext, subject: &PictureOf, size: u32) -> Result<Option<Picture>> {
        let PictureOf::Model { path } = subject else { return Ok(None) };
        let Some(model) = model_of(path) else { return Ok(None) };
        let made = cx.read(|project| project.parts.get::<Previews>().cloned())?.made(cx)?;
        let (sender, receiver) = mpsc::channel();
        made.previews.take(model, move |picture| _ = sender.send(picture));
        let picture = loop {
            cx.check()?;
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(picture) => break picture.map_err(AppError::invalid)?,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(AppError::cancelled()),
            }
        };
        let (width, height, rgba) = (picture.width, picture.height, picture.rgba);
        let size = size.max(1);
        if width.max(height) <= size {
            return Ok(Some(Picture { width, height, rgba }));
        }
        // They are square
        let failed = |error: sb_texture::CodecError| AppError::invalid(error.to_string());
        let image = Image::new(DxgiFormat::R8G8B8A8_UNORM, width as usize, height as usize, rgba).map_err(failed)?;
        let image = resize(&image, size as usize, size as usize).map_err(failed)?;
        Ok(Some(Picture { width: size, height: size, rgba: image.into_pixels() }))
    }
}

/// The model that a container is of: `/chr/c1000.chrbnd.dcx`
fn model_of(path: &str) -> Option<PreviewModel> {
    let path = path.trim_start_matches('/').to_lowercase();
    let mut folders: Vec<_> = path.split('/').collect();
    let id = folders.pop()?.split('.').next()?.to_owned();
    let (kind, map) = match folders[..] {
        ["chr", ..] => (ModelKind::Character, ""),
        ["asset" | "obj", ..] => (ModelKind::Asset, ""),
        ["map", .., map] => (ModelKind::MapPiece, map),
        _ => return None,
    };
    Some(PreviewModel { id, kind, map: map.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_of_a_file() {
        let of = |path| model_of(path).map(|model| (model.id, model.kind, model.map));
        let is = |id: &str, kind, map: &str| Some((id.to_owned(), kind, map.to_owned()));
        assert_eq!(of("/chr/C1000.chrbnd.dcx"), is("c1000", ModelKind::Character, ""));
        assert_eq!(of("asset/aeg/aeg099/aeg099_001.geombnd.dcx"), is("aeg099_001", ModelKind::Asset, ""));
        assert_eq!(of("/obj/o1000.objbnd"), is("o1000", ModelKind::Asset, ""));
        let piece = of("/map/m10_00_00_00/m10_00_00_00_000100.mapbnd.dcx");
        assert_eq!(piece, is("m10_00_00_00_000100", ModelKind::MapPiece, "m10_00_00_00"));
        assert_eq!([of("/parts/am_m_1000.partsbnd"), of("/c1000.flver"), of("")], [None, None, None]);
    }
}
