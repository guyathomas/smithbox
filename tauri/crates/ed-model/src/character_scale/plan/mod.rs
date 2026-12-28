//! Build an immutable work list from the active model, its borrowed animation
//! rig and the Param Editor. The token covers both the view and the inputs.
mod files;
use super::{
    params::{self, Inputs},
    rename::{number, Rename},
};
use crate::model_core::{ModelBank, ModelContainer, ModelViews, Reading, Source};
pub use files::{member, File, Kind};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;
use sb_resources::animation_data::AnimationReader;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use ts_rs::TS;

#[derive(Debug, Serialize, Deserialize, TS, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CharacterScaleRequest {
    pub view: u32,
    pub doc: DocId,
    /// None means in place. A blank ID asks for the next free one.
    pub target: Option<String>,
    pub scale: f32,
    pub scale_mass: bool,
    pub models: bool,
    pub skeleton: bool,
    pub clips: bool,
    pub behavior: bool,
    pub time_acts: bool,
    pub ragdoll: bool,
    pub cloth: bool,
    pub groups: params::Groups,
}

#[derive(Debug, Serialize, TS, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    pub models: usize,
    pub clips: usize,
    pub physics: usize,
    pub cloth: usize,
    pub behavior: usize,
    pub time_acts: usize,
    pub skeleton: bool,
}
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CharacterScalePreview {
    pub token: String,
    pub source: String,
    pub character: String,
    pub animations: String,
    pub contents: Contents,
    pub files: Vec<(String, String)>,
    pub has_params: bool,
    pub params: params::Stats,
    pub shared: Vec<String>,
    pub notes: Vec<String>,
    pub refusals: Vec<String>,
}

pub struct Active {
    pub source: Source,
    pub model: ModelContainer,
    pub name: String,
    pub version: u32,
    pub character: String,
    pub reading: Reading,
    pub animation: AnimationReader,
}

fn changed() -> AppError {
    AppError::conflict("The active character changed. Open Scale Character again.")
}
pub fn supported(game: ProjectType) -> bool {
    matches!(
        game,
        ProjectType::ER | ProjectType::NR | ProjectType::BB | ProjectType::SDT | ProjectType::DS3 | ProjectType::AC6
    )
}
pub fn character(path: &str) -> Option<i32> {
    let key = path.strip_prefix("/chr/")?;
    number(key.strip_suffix(".chrbnd.dcx").or_else(|| key.strip_suffix(".chrbnd"))?).ok()
}

impl Active {
    pub fn of(p: &Project, view: u32, doc: DocId) -> Result<Self> {
        let source = Source::of(p)?;
        let bank = p.parts.get::<ModelBank>()?;
        let model = bank.open(doc)?;
        let file = bank.container(model.container)?.clone();
        let id = character(file.path.key()).ok_or_else(changed)?;
        let character = format!("c{id:04}");
        if !supported(source.game()) {
            return Err(AppError::unsupported((source.text)("CHRSCALE_Refuse_Game", &[&source.game().to_string()])));
        }
        let reading = Reading::new(source.game(), &source.settings)?;
        let animation = AnimationReader::new(source.game(), reading.options())?;
        let active = Self {
            source,
            model: file,
            name: model.name.clone(),
            version: p.documents().version(doc).ok_or_else(changed)?,
            character,
            reading,
            animation,
        };
        active.check(p, view, doc)?;
        Ok(active)
    }
    pub fn check(&self, p: &Project, view: u32, doc: DocId) -> Result<()> {
        let shown = p.parts.get::<ModelViews>()?.get(view)?;
        if shown.model() != Some(doc) || shown.loading().is_some() {
            return Err(changed());
        }
        let bank = p.parts.get::<ModelBank>()?;
        if bank.open(doc)?.container != self.model.id {
            return Err(changed());
        }
        if p.documents().is_unsaved(doc) {
            return Err(AppError::refused((self.source.text)("CHRSCALE_Unsaved", &[&self.character])));
        }
        p.check_version(doc, self.version)
    }
    // Only CHRBNDs identify real models for NpcParam lookup. Animation
    // splits and behavior binders also reserve a destination ID, since the
    // game would load them alongside a new character of that name.
    fn binders(&self) -> Result<impl Iterator<Item = (i32, Kind, String)>> {
        let folder = VfsPath::new("/chr")?;
        let listed = self.source.model.files.fs().list(&folder)?;
        Ok(listed.into_iter().filter(|f| !f.is_folder).filter_map(|file| {
            let name = file.name.to_ascii_lowercase();
            let plain = name.strip_suffix(".dcx").unwrap_or(&name);
            let (stem, kind) = if let Some(stem) = plain.strip_suffix(".chrbnd") {
                (stem, Kind::Models)
            } else if let Some(stem) = plain.strip_suffix(".anibnd") {
                (stem.split('_').next()?, Kind::Animations)
            } else {
                (plain.strip_suffix(".behbnd")?, Kind::Behavior)
            };
            Some((number(stem).ok()?, kind, name))
        }))
    }

    pub(super) fn check_binders(&self, target: &str, installed: &BTreeSet<VfsPath>) -> Result<()> {
        let id = number(target)?;
        for (n, _, name) in self.binders()? {
            if n == id && !installed.contains(&VfsPath::new(&format!("/chr/{name}"))?) {
                return Err(AppError::conflict(format!("The destination character already has {name}.")));
            }
        }
        Ok(())
    }
}

pub struct Plan {
    pub active: Active,
    pub request: CharacterScaleRequest,
    pub preview: CharacterScalePreview,
    pub files: Vec<File>,
    pub params: params::Plan,
    pub revision: params::Revision,
}

pub fn valid_scale(scale: f32) -> bool {
    // The same plan may scale inverse areas and moments of inertia.
    scale > 0.0 && scale.powi(-2).is_finite() && scale.powi(5).is_finite() && scale.powi(5) > 0.
}

pub fn prepare(cx: &TaskContext, request: CharacterScaleRequest) -> Result<Plan> {
    let active = cx.read(|p| Active::of(p, request.view, request.doc))?;
    let text = &active.source.text;
    let source = number(&active.character)?;
    let mut characters = BTreeSet::from([source]);
    let mut occupied = BTreeSet::from([source]);
    for (id, kind, _) in active.binders()? {
        occupied.insert(id);
        if kind == Kind::Models {
            characters.insert(id);
        }
    }
    let mut notes = vec![(text)("CHRSCALE_Not_Scaled_Params", &[])];
    if source == 0 {
        notes.push(text("CHRSCALE_Not_Scaled_Parts", &[]));
    }
    let mut refusals = vec![];
    if !valid_scale(request.scale) {
        return Err(AppError::invalid(text("CHRSCALE_Refuse_Scale_Invalid", &[])));
    }
    if (request.scale - 1.).abs() < 1e-6 {
        refusals.push(text("CHRSCALE_Refuse_Scale_One", &[]));
    }
    if !(0.05..=20.).contains(&request.scale) {
        refusals.push(text("CHRSCALE_Scale_Extreme", &[]));
    }
    let (has_params, shared, animation, copy, revision, params) = cx.read(|p| {
        active.check(p, request.view, request.doc)?;
        let input = Inputs::of(p, &characters);
        let copy = if let Some(target) = &request.target {
            let target = target.trim().to_ascii_lowercase();
            let blocks = input.blocks(source);
            let id = if target.is_empty() {
                (source + 1..=9999)
                    .find(|n| !occupied.contains(n) && blocks.free(*n))
                    .ok_or_else(|| AppError::conflict("No free character ID after this one."))?
            } else {
                number(&target).map_err(|_| AppError::invalid(text("CHRSCALE_Copy_Bad_Id", &[&target])))?
            };
            if id == source {
                return Err(AppError::conflict(text("CHRSCALE_Copy_Same_Id", &[])));
            }
            if occupied.contains(&id) {
                return Err(AppError::conflict(text("CHRSCALE_Copy_Taken", &[&target])));
            }
            if !blocks.free(id) {
                return Err(AppError::conflict(text("CHRSCALE_Copy_Rows_Taken", &[&target])));
            }
            Some(id)
        } else {
            None
        };
        let params = input.plan(source, copy, request.scale, request.groups)?;
        Ok((
            input.params.contains_key("NpcParam"),
            input.shared(source),
            input.animation_source(source),
            copy,
            params::Revision::of(p),
            params,
        ))
    })?;
    let character = format!("c{:04}", copy.unwrap_or(source));
    let animations = format!("c{:04}", if copy.is_some() { animation } else { source });
    if copy.is_some() {
        notes.push(text("CHRSCALE_Copy_Textures_Note", &[&active.character]));
        if animations != active.character {
            notes.push(text("CHRSCALE_Copy_Borrowed_Note", &[&animations, &character]));
        }
    } else if !shared.is_empty() && (request.clips || request.time_acts) {
        refusals.push(text("CHRSCALE_Refuse_Shared", &[&shared.join(", ")]));
    }
    let mut token = Sha256::new();
    token.update(
        serde_json::to_vec(&(&request, &revision, active.version, &active.character, &character, &animations))
            .map_err(|e| AppError::invalid(e.to_string()))?,
    );
    let mut contents = Contents::default();
    let mut files = files::collect(cx, &active, &character, &animations, &mut contents, &mut token)?;
    if copy.is_none() && contents.skeleton && contents.clips == 0 && request.clips {
        refusals.push(text("CHRSCALE_Refuse_Borrows_Clips", &[]));
    }
    // A changed animation library also needs the active character reloaded.
    // Keep the CHRBND as a checked input in this case, never a write target.
    let reload = files.iter().any(|f| f.needed(&request));
    files.retain(|f| f.needed(&request) || reload && f.kind == Kind::Models);
    let groups = request.groups;
    let any_selected = request.models
        || request.ragdoll
        || request.cloth
        || request.behavior
        || request.time_acts
        || request.skeleton
        || request.clips
        || has_params && (groups.body || groups.spacing || groups.camera || groups.attacks);
    if !any_selected || (files.is_empty() && params.rows.is_empty()) {
        refusals.push(text("CHRSCALE_Refuse_Nothing", &[]));
    }
    let preview = CharacterScalePreview {
        token: {
            use std::fmt::Write;
            let mut value = String::with_capacity(64);
            for b in token.finalize() {
                write!(&mut value, "{b:02x}").unwrap();
            }
            value
        },
        source: active.character.clone(),
        character,
        animations,
        contents,
        files: files
            .iter()
            .filter(|f| f.needed(&request))
            .map(|f| (f.path.to_string(), f.target.to_string()))
            .collect(),
        has_params,
        params: params.stats.clone(),
        shared,
        notes,
        refusals,
    };
    Ok(Plan { active, request, preview, files, params, revision })
}
