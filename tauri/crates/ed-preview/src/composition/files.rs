use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_assets::flver::Dummy;
use sb_containers::ReadOptions;
use sb_contract::Part;
use sb_project::locators::models;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_resources::animation_data::{Model, ModelRig};

use super::character::COMPOSITE_MODEL;
use super::facegen::{FaceGenFiles, SliderTable};

/// What was found out about the files of a project, so that it isn't looked for again for each character. The skeleton and the
/// FaceGen files are read when they are first needed.
#[derive(Default)]
pub struct CharacterFiles {
    /// With how many files it was made of, as the lists of a project can grow.
    parts: Mutex<Option<(usize, Arc<PartNames>)>>,
    body: Arc<OnceLock<Arc<Body>>>,
    facegen: Arc<OnceLock<Arc<FaceGenFiles>>>,
    sliders: OnceLock<Option<Arc<SliderTable>>>,
}

impl Part for CharacterFiles {}

/// The models in the parts folder, in lower case.
#[derive(Debug, Default)]
pub(super) struct PartNames {
    pub all: HashSet<String>,
    /// Those of faces, hair and bodies (`fg`, `hr`, `fc`), by the number in their names.
    families: HashMap<&'static str, Family>,
}

pub(super) type Family = BTreeMap<i32, Vec<String>>;

pub(super) const BODY: &str = "fc";
const FAMILIES: [&str; 3] = ["fg", "hr", BODY];

impl PartNames {
    fn of(model: &ProjectModel) -> Self {
        let mut names = Self::default();
        for file in model.locator.list(FileKind::Parts) {
            let name = file.name.to_lowercase();
            if let Some((prefix, number)) = FAMILIES.into_iter().find_map(|f| Some((f, model_number(&name, f)?))) {
                let models = names.families.entry(prefix).or_default().entry(number).or_default();
                if !models.contains(&name) {
                    models.push(name.clone());
                }
            }
            names.all.insert(name);
        }
        names
    }

    pub fn has(&self, name: &str) -> bool {
        self.all.contains(name)
    }

    /// The models of a face or hair (`fg`, `hr`) or of bodies (`fc`).
    pub fn family(&self, prefix: &str) -> &Family {
        static EMPTY: Family = Family::new();
        self.families.get(prefix).unwrap_or(&EMPTY)
    }
}

/// The number of a model such as `hd_m_1000`. `None` if the name isn't of that form.
pub(super) fn model_number(name: &str, prefix: &str) -> Option<i32> {
    let [b'_', letter, b'_', digits @ ..] = name.strip_prefix(prefix)?.as_bytes() else { return None };
    let is_number = digits.len() == 4 && digits.iter().all(u8::is_ascii_digit);
    (letter.is_ascii_lowercase() && is_number).then(|| name[name.len() - 4..].parse().ok())?
}

/// The model of `c0000`, which has only bones.
#[derive(Debug, Default)]
pub(super) struct Body {
    pub rig: ModelRig,
    pub dummies: Vec<Dummy>,
}

impl Body {
    /// Empty if there is none. That is also so for one that can't be read, which is logged.
    fn read(model: &ProjectModel, options: &ReadOptions) -> Self {
        let read = || -> sb_contract::Result<Option<Self>> {
            let Some(path) = models::character(model, COMPOSITE_MODEL).container(model) else { return Ok(None) };
            let Some(data) = model.files.fs().try_read(&path)? else { return Ok(None) };
            let game = model.descriptor.project_type;
            Ok(match Model::read(game, data.to_vec(), COMPOSITE_MODEL, options)? {
                Some(Model::Flver2(flver)) => {
                    Some(Self { rig: ModelRig::from_flver2(&flver)?, dummies: flver.dummies })
                }
                Some(Model::Flver0(flver)) => {
                    Some(Self { rig: ModelRig::from_flver0(&flver)?, dummies: flver.dummies })
                }
                None => None,
            })
        };
        match read() {
            Ok(body) => body.unwrap_or_default(),
            Err(error) => {
                tracing::error!("Failed to read the skeleton of {COMPOSITE_MODEL}: {error}");
                Self::default()
            }
        }
    }
}

impl CharacterFiles {
    pub(super) fn parts(&self, model: &ProjectModel) -> Arc<PartNames> {
        let count = model.locator.list(FileKind::Parts).len();
        let mut parts = self.parts.lock();
        match &*parts {
            Some((known, names)) if *known == count => names.clone(),
            _ => parts.insert((count, Arc::new(PartNames::of(model)))).1.clone(),
        }
    }

    pub(super) fn body(&self, model: &ProjectModel, options: &ReadOptions) -> &Body {
        self.body.get_or_init(|| Arc::new(Body::read(model, options)))
    }

    /// A weapon needs the default body's rig and dummy points. Read those on the calling task
    /// without holding the lock on the open project.
    pub fn prepare_body(cx: &sb_contract::TaskContext) -> sb_contract::Result<()> {
        let (body, model, options) = cx.read(|project| {
            let characters = super::Characters::of(project)?;
            Ok((characters.files.body.clone(), characters.model.clone(), characters.options))
        })?;
        body.get_or_init(|| Arc::new(Body::read(&model, &options)));
        cx.check()
    }

    /// Start a face viewport without reading the bundle under the project lock.
    pub fn prepare_facegen(cx: &sb_contract::TaskContext) -> sb_contract::Result<()> {
        let (bundle, model, options) = cx.read(|project| {
            let characters = super::Characters::of(project)?;
            Ok((characters.files.facegen.clone(), characters.model.clone(), characters.options))
        })?;
        bundle.get_or_init(|| Arc::new(FaceGenFiles::read(model.files.fs(), &options)));
        cx.check()
    }

    /// The FaceGen files of the project's game. They stay as they were when they were first asked for.
    pub fn facegen(&self, model: &ProjectModel, options: &ReadOptions) -> &Arc<FaceGenFiles> {
        self.facegen.get_or_init(|| Arc::new(FaceGenFiles::read(model.files.fs(), options)))
    }

    /// The sliders of the game's character creator.
    pub fn sliders(&self, model: &ProjectModel) -> Option<&Arc<SliderTable>> {
        self.sliders.get_or_init(|| SliderTable::load(model.descriptor.project_type).map(Arc::new)).as_ref()
    }
}
