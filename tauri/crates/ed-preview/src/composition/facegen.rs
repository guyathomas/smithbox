use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_containers::{is_file, unwrap_dcx, BinderFileHeader, Bnd3Reader, Bnd4, Bnd4Reader, ReadOptions};
use sb_contract::{InFile, ProjectType, Result};
use sb_facegen::solver::Range;
use sb_facegen::{Ctl, Egt};
use sb_io::SoulsFile;
use sb_project::vfs::{FileSystem, VfsPath};
use sb_resources::animation_data::GameBinder;
use sb_settings::Assets;
use serde::Deserialize;

/// The sliders of a game's character creator, from `Assets/FACEGEN`. The games whose faces are coefficients, not sliders, have a
/// table only for [`texture_base`](Self::texture_base).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SliderTable {
    pub sliders: Vec<Slider>,
    /// The IDs of the sliders in the order in which the game applies them. One that isn't in `sliders` is hidden and at 0.
    pub sequence: Vec<i32>,
    /// How far from zero a coefficient can be.
    pub shape_clamp: f32,
    pub texture_clamp: f32,
    /// The number of a face's head names its body too, as in Dark Souls III: hundreds for muscles, tens for body hair, ones for
    /// the age.
    pub face_parts_name_body: bool,
    /// The picture in the FaceGen files that the modes of the texture are added to. `None` if the game draws no such texture.
    pub texture_base: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Slider {
    pub id: i32,
    pub min: f32,
    pub max: f32,
    /// Its place in the menu of the creator (`faceParamId` of `CharMakeMenuTopParam`), for its name in the game.
    pub slot: Option<i32>,
}

impl Default for Slider {
    fn default() -> Self {
        Self { id: 0, min: 0.0, max: 0.0, slot: None }
    }
}

impl Default for SliderTable {
    fn default() -> Self {
        Self {
            sliders: Vec::new(),
            sequence: Vec::new(),
            shape_clamp: f32::MAX,
            texture_clamp: f32::MAX,
            face_parts_name_body: false,
            texture_base: None,
        }
    }
}

impl SliderTable {
    /// `None` if the game has none, or if it can't be read, which is logged.
    pub fn load(game: ProjectType) -> Option<Self> {
        let path = Assets::path("FACEGEN").join(format!("{}.json", game.folder()));
        let text = match std::fs::read(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                tracing::error!("{} couldn't be read: {error}", path.display());
                return None;
            }
        };
        serde_json::from_slice(&text).map_err(|error| tracing::error!("{} is damaged: {error}", path.display())).ok()
    }

    pub fn get(&self, id: i32) -> Option<&Slider> {
        self.sliders.iter().find(|slider| slider.id == id)
    }

    pub fn range(&self, id: i32) -> Option<Range> {
        self.get(id).map(|slider| Range::new(slider.min, slider.max))
    }
}

/// The FaceGen files of a game: how the shape and the texture of a face follow its coefficients.
#[derive(Default)]
pub struct FaceGenFiles {
    binder: Option<(VfsPath, GameBinder)>,
    options: ReadOptions,
    controls: Option<Ctl>,
    texture: OnceLock<Option<Egt>>,
    images: Mutex<HashMap<String, Option<Arc<Image>>>>,
}

/// Three bytes for each pixel (red, green, blue), from the top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// It has another name in some games.
const BINDERS: [&str; 4] =
    ["/facegen/facegen.fgbnd.dcx", "/facegen/facegen.fgbnd", "/facegen/FaceGen.fgbnd", "/facegen/FaceGen.fgbnd.dcx"];

impl FaceGenFiles {
    /// Empty if there are none, as in Nightreign. A file that can't be read is logged.
    pub fn read(files: &dyn FileSystem, options: &ReadOptions) -> Self {
        for name in BINDERS {
            match VfsPath::new(name).and_then(|path| Self::try_read(files, path, options)) {
                Ok(Some(facegen)) => return facegen,
                Ok(None) => {}
                Err(error) => tracing::error!("{error}"),
            }
        }
        Self::default()
    }

    fn try_read(files: &dyn FileSystem, path: VfsPath, options: &ReadOptions) -> Result<Option<Self>> {
        let Some(data) = files.try_read(&path)? else { return Ok(None) };
        let read = || -> sb_io::Result<_> {
            let data = unwrap_dcx(&data, options)?.0.into_owned();
            let binder = match is_file::<Bnd4>(&data, options) {
                true => GameBinder::Bnd4(Bnd4Reader::new(data, options)?),
                false => GameBinder::Bnd3(Bnd3Reader::new(data, options)?),
            };
            let controls =
                with_ending(&binder, &[".ctl", ".ctlbe"]).map(|file| Ctl::from_bytes(&binder.read_file(file)?));
            let controls = controls.transpose()?;
            Ok((binder, controls))
        };
        let (binder, controls) = read().in_file(path.as_str())?;
        Ok(Some(Self { binder: Some((path, binder)), options: *options, controls, ..Self::default() }))
    }

    /// Where they are, if the game has them. The textures of the head that Dark Souls faces share are in there too.
    pub fn path(&self) -> Option<&VfsPath> {
        self.binder.as_ref().map(|(path, _)| path)
    }

    /// What the sliders do, with their names.
    pub fn controls(&self) -> Option<&Ctl> {
        self.controls.as_ref()
    }

    /// The modes of the texture. The first call reads them, which is a lot.
    pub fn texture(&self) -> Option<&Egt> {
        let read = || {
            let (_, binder) = self.binder.as_ref()?;
            let file = with_ending(binder, &[".egt", ".egtbe"])?;
            self.logged("face.egt", binder.read_file(file).and_then(|data| Egt::from_bytes(&data)))
        };
        self.texture.get_or_init(read).as_ref()
    }

    /// One of the files, by its name in any case.
    pub fn file(&self, name: &str) -> Option<Vec<u8>> {
        let (_, binder) = self.binder.as_ref()?;
        let named = |file: &&BinderFileHeader| {
            let path = file.name.as_deref().unwrap_or_default();
            path.rsplit(['/', '\\']).next().is_some_and(|other| other.eq_ignore_ascii_case(name))
        };
        let file = binder.files().iter().find(named)?;
        let read = || Ok(unwrap_dcx(&binder.read_file(file)?, &self.options)?.0.into_owned());
        self.logged(name, read())
    }

    pub fn has_file(&self, name: &str) -> bool {
        self.file(name).is_some()
    }

    /// A picture, such as `face.bmp`. It is kept for the next time.
    pub fn image(&self, name: &str) -> Option<Arc<Image>> {
        let mut images = self.images.lock();
        if let Some(image) = images.get(name) {
            return image.clone();
        }
        let read = || {
            let (_, binder) = self.binder.as_ref()?;
            let data: Cow<[u8]> = self.logged(name, binder.read_file(with_ending(binder, &[name])?))?;
            read_bmp(&data).map(Arc::new)
        };
        let image = read();
        images.insert(name.to_owned(), image.clone());
        image
    }

    fn logged<T>(&self, name: &str, result: sb_io::Result<T>) -> Option<T> {
        let path = self.path().map_or("", VfsPath::as_str);
        result.map_err(|error| tracing::error!("{name} of {path} couldn't be read: {error}")).ok()
    }

    /// The name of a control of the shape: `Nose - down / up`.
    pub fn shape_label(&self, control: usize) -> Option<&str> {
        self.controls.as_ref()?.geometry_symmetric_controls.get(control).map(|control| control.label.as_str())
    }

    /// The name of a control of the texture: `Skin Shade - Dark / Light`.
    pub fn texture_label(&self, control: usize) -> Option<&str> {
        self.controls.as_ref()?.texture_symmetric_controls.get(control).map(|control| control.label.as_str())
    }
}

/// The first file whose name ends in one of these, in any case.
fn with_ending<'a>(binder: &'a GameBinder, endings: &[&str]) -> Option<&'a BinderFileHeader> {
    let has = |name: &[u8], ending: &str| {
        let start = name.len().checked_sub(ending.len());
        start.is_some_and(|start| name[start..].eq_ignore_ascii_case(ending.as_bytes()))
    };
    let name = |file: &'a BinderFileHeader| file.name.as_deref().unwrap_or_default().as_bytes();
    binder.files().iter().find(|file| endings.iter().any(|ending| has(name(file), ending)))
}

/// `None` unless it has 24 bits for each pixel, and all of them.
fn read_bmp(data: &[u8]) -> Option<Image> {
    let int = |at: usize| Some(i32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    if data.len() < 54 || !data.starts_with(b"BM") || data[28..30] != [24, 0] {
        return None;
    }
    let (start, width, height) = (usize::try_from(int(10)?).ok()?, u32::try_from(int(18)?).ok()?, int(22)?);
    let (row_length, rows) = (usize::try_from(width).ok()?.checked_mul(3)?, height.unsigned_abs() as usize);
    let stride = row_length.checked_next_multiple_of(4)?;
    data.len().checked_sub(start).filter(|length| rows == 0 || (rows - 1) * stride + row_length <= *length)?;
    let mut rgb = Vec::with_capacity(row_length * rows);
    for y in 0..rows {
        // A positive height is from the bottom up
        let row = start + stride * if height > 0 { rows - 1 - y } else { y };
        rgb.extend(
            data[row..row + row_length].as_chunks::<3>().0.iter().flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]),
        );
    }
    Some(Image { width, height: height.unsigned_abs(), rgb })
}
