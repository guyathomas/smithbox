//! What the effects start and draw with, and what starts them (`FxUsage.cs`).

use sb_contract::{DocId, Part, Project, Result, TaskContext};

use sb_fx::fxr3::FxrAction;
use sb_fxmodel::fx_model::{usage, DlseTemplates, FxEffect, Fxr1Templates};
use sb_project::vfs::Text;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use ts_rs::TS;

use super::text_of;
use crate::core::{EffectSource, FxBank, FxEntry, GameFormat};

/// How many effects are held in memory at a time.
const STEP: usize = 64;

/// What was found in all effects of the project. Those that are open have changed since, and are looked at when somebody
/// asks.
#[derive(Debug)]
pub struct FxLookups {
    /// That of the bank whose effects they are.
    format: Arc<GameFormat>,
    scanned: HashMap<DocId, Used>,
    examples: HashMap<i32, Example>,
    templates: ActionTemplates,
}

impl Part for FxLookups {}

#[derive(Debug, Default)]
struct Used {
    starts: Vec<i32>,
    resources: BTreeSet<String>,
}

impl Used {
    fn by(effect: &FxEffect) -> Self {
        Self { starts: usage::targets(effect), resources: usage::resources(effect) }
    }
}

/// The first action of its type, which a slot that is set to the type gets.
#[derive(Debug)]
pub struct Example {
    pub action: FxrAction,
    /// The effect that has it.
    pub effect: i32,
}

/// What new actions and exits of the older games start as.
#[derive(Debug, Default)]
pub enum ActionTemplates {
    #[default]
    None,
    Dlse(DlseTemplates),
    Fxr1(Fxr1Templates),
}

impl ActionTemplates {
    fn add(&mut self, effect: &FxEffect) -> sb_io::Result<()> {
        match (&mut *self, effect) {
            (Self::Dlse(templates), FxEffect::Dlse(effect)) => templates.add(effect.file()),
            (Self::Fxr1(templates), FxEffect::Fxr1(effect)) => templates.add(effect.file()),
            (Self::None, FxEffect::Dlse(effect)) => {
                *self = Self::Dlse(DlseTemplates::new(effect.file().format));
                self.add(&FxEffect::Dlse(effect.clone()))
            }
            (Self::None, FxEffect::Fxr1(effect)) => {
                *self = Self::Fxr1(Fxr1Templates::new());
                self.add(&FxEffect::Fxr1(effect.clone()))
            }
            _ => Ok(()),
        }
    }

    /// The types with the number of actions that have each, the commonest first.
    fn choices(&self, format: &GameFormat) -> Vec<ActionChoice> {
        let counts = match self {
            Self::None => return Vec::new(),
            Self::Dlse(templates) => templates.actions(),
            Self::Fxr1(templates) => templates.actions(),
        };
        let name = |action_type| match format {
            GameFormat::Fxr { .. } => None,
            GameFormat::Dlse { schema, .. } | GameFormat::Fxr1 { schema, .. } => {
                Some(schema.actions.get(&action_type)?.name.clone())
            }
        };
        let choice = |(action_type, uses)| ActionChoice { action_type, uses, name: name(action_type) };
        counts.into_iter().map(choice).collect()
    }
}

/// A type of action that a state of an older game's effect can get.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxActionChoice")]
pub struct ActionChoice {
    pub action_type: i32,
    pub uses: usize,
    /// None for a type that the schema doesn't have.
    pub name: Option<String>,
}

/// Looks through all effects. An effect that can't be read is in the log and left out. Does nothing if it is done.
pub fn scan(cx: &TaskContext) -> Result<()> {
    let begin = |project: &Project| {
        let bank = project.parts.get::<FxBank>()?;
        if FxLookups::of(project).is_some() {
            return Ok(None);
        }
        // Without the index there would be nothing, and it would stay so
        bank.check_indexed()?;
        let sources: Vec<_> = (bank.sources().into_iter())
            .map(|(doc, source)| Ok((doc, bank.entry(doc)?.effect_id(), source)))
            .collect::<Result<_>>()?;
        Ok(Some((bank.format().clone(), sources, text_of(project))))
    };
    let Some((format, sources, text)) = cx.read(begin)? else { return Ok(()) };
    let mut found =
        FxLookups { format, scanned: HashMap::new(), examples: HashMap::new(), templates: ActionTemplates::None };
    for (step, sources) in sources.chunks(STEP).enumerate() {
        cx.progress(step * STEP, step * STEP + sources.len())?;
        found.add(sources, &text);
    }
    cx.edit(|project| {
        if Arc::ptr_eq(project.parts.get::<FxBank>()?.format(), &found.format) {
            project.parts.insert(found);
        }
        Ok(())
    })
}

impl FxLookups {
    /// None until [`scan`] is done for the effects that are there now.
    pub fn of(project: &Project) -> Option<&Self> {
        let bank = project.parts.get::<FxBank>().ok()?;
        project.parts.get::<Self>().ok().filter(|lookups| Arc::ptr_eq(&lookups.format, bank.format()))
    }

    /// Reads a few effects on all cores, and notes them in their order, so that the first example is always the same.
    fn add(&mut self, sources: &[(DocId, i32, EffectSource)], text: &Text) {
        let read: Vec<_> = sources.iter().map(|_| OnceLock::<Result<_>>::new()).collect();
        let next = AtomicUsize::new(0);
        let work = || {
            while let Some((read, (_, _, source))) = {
                let at = next.fetch_add(1, Ordering::Relaxed);
                read.get(at).zip(sources.get(at))
            } {
                let _ = read.set(source.read().map(|effect| (Used::by(&effect), effect)));
            }
        };
        thread::scope(|scope| {
            for _ in 0..thread::available_parallelism().map_or(1, usize::from).min(sources.len()) {
                scope.spawn(work);
            }
        });
        for ((doc, id, _), read) in sources.iter().zip(read) {
            let Some(read) = read.into_inner() else { continue };
            let done = read.and_then(|(used, effect)| {
                self.scanned.insert(*doc, used);
                self.note_actions(*id, &effect);
                Ok(self.templates.add(&effect)?)
            });
            if let Err(error) = done {
                tracing::error!("{}", text("FX_Usage_Scan_Entry_Failed", &[&id.to_string(), &error.to_string()]));
            }
        }
    }

    fn note_actions(&mut self, id: i32, effect: &FxEffect) {
        let FxEffect::Fxr(effect) = effect else { return };
        for action in effect.fxr().root.walk().flat_map(|node| node.all_actions()) {
            if action.r#type != 0 {
                let example = || Example { action: action.as_new(), effect: id };
                self.examples.entry(action.r#type.into()).or_insert_with(example);
            }
        }
    }

    /// An action of a type as the project's effects have it. None if no effect has one.
    pub fn example(&self, action_type: i32) -> Option<&Example> {
        self.examples.get(&action_type)
    }

    pub fn templates(&self) -> &ActionTemplates {
        &self.templates
    }
}

/// What the page can offer for a new action in a state of an older game's effect. None before the scan.
pub fn action_choices(project: &Project) -> Option<Vec<ActionChoice>> {
    FxLookups::of(project).map(|lookups| lookups.templates.choices(&lookups.format))
}

/// What an effect uses: as it is now if it is open, else from the scan. None if it isn't in that.
fn used<R>(project: &Project, entry: &FxEntry, take: impl Fn(&Used) -> R) -> Option<R> {
    match entry.effect() {
        Some(effect) => Some(take(&Used::by(effect))),
        None => FxLookups::of(project)?.scanned.get(&entry.id()).map(take),
    }
}

/// The ids of the effects that an effect starts.
pub fn starts(project: &Project, doc: DocId) -> Result<Vec<i32>> {
    let bank = project.parts.get::<FxBank>()?;
    match used(project, bank.entry(doc)?, |used| used.starts.clone()) {
        Some(starts) => Ok(starts),
        None => Ok(usage::targets(&*bank.source(doc)?.read()?)),
    }
}

/// The ids of the other effects that start this one, in their order. Before the scan only open ones are known.
pub fn started_by(project: &Project, id: i32) -> Result<Vec<i32>> {
    let bank = project.parts.get::<FxBank>()?;
    let does_start = |entry: &&FxEntry| {
        entry.effect_id() != id
            && match entry.effect() {
                Some(effect) => usage::targets(effect).contains(&id),
                None => used(project, entry, |used| used.starts.contains(&id)).unwrap_or(false),
            }
    };
    let mut hosts: Vec<i32> = bank.all().filter(does_start).map(FxEntry::effect_id).collect();
    hosts.dedup();
    Ok(hosts)
}

/// The names of an effect's textures and models. Without the scan only those of an open effect are known.
pub fn resources(project: &Project, doc: DocId) -> Result<BTreeSet<String>> {
    let entry = project.parts.get::<FxBank>()?.entry(doc)?;
    Ok(used(project, entry, |used| used.resources.clone()).unwrap_or_default())
}

/// The effects with a texture or model whose number starts with a text: `88610` and `s088610` both find `s88610`. None
/// for a text without a number, which every effect fits.
pub fn using_resource(project: &Project, text: &str) -> Result<Option<Vec<DocId>>> {
    let number = |name: &str| name.trim_start_matches(['s', 'S']).trim_start_matches('0').to_ascii_lowercase();
    let wanted = number(text.trim());
    if wanted.is_empty() {
        return Ok(None);
    }
    let has = |used: &Used| used.resources.iter().any(|name| number(name).starts_with(&wanted));
    let bank = project.parts.get::<FxBank>()?;
    let found = bank.all().filter(|entry| used(project, entry, has).unwrap_or(false));
    Ok(Some(found.map(FxEntry::id).collect()))
}

// ---- Params ----

/// A field of a param row that has the id of an effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxParamUse")]
pub struct ParamUse {
    pub effect: i32,
    pub param: String,
    pub row: i32,
    pub row_name: String,
    pub field: String,
    /// Opens the row.
    pub command: String,
}

/// Where the params have the ids of effects, by the fields that are known to be such. None while the params aren't
/// loaded.
pub fn param_uses(project: &Project, ids: &[i32]) -> Result<Option<Vec<ParamUse>>> {
    let (Ok(banks), Ok(assets)) =
        (project.parts.get::<ed_param::bank::ParamBanks>(), project.parts.get::<ed_param::assets::ParamAssets>())
    else {
        return Ok(None);
    };
    let wanted: HashSet<i32> = ids.iter().copied().filter(|id| *id > 0).collect();
    let mut uses = Vec::new();
    for doc in banks.primary.docs() {
        let param = doc.param();
        let Some(def) = param.applied_paramdef() else { continue };
        let Some(meta) = assets.meta(&def.param_type) else { continue };
        let is_effect = |index: usize| meta.fields.get(index).is_some_and(|field| field.particle_alias);
        let columns: Vec<_> = param.columns().iter().filter(|column| is_effect(column.field_index())).collect();
        for (index, row) in param.rows().iter().enumerate().filter(|_| !columns.is_empty()) {
            for column in &columns {
                let id = param.value(index, column)?.to_i32().ok();
                let Some(effect) = id.filter(|id| wanted.contains(id)) else { continue };
                uses.push(ParamUse {
                    effect,
                    param: doc.name.clone(),
                    row: row.id,
                    row_name: row.name.clone().unwrap_or_default(),
                    field: column.field(def).map(|field| field.internal_name.clone()).unwrap_or_default(),
                    command: format!("param/select/-1/{}/{}", doc.name, row.id),
                });
            }
        }
    }
    Ok(Some(uses))
}
