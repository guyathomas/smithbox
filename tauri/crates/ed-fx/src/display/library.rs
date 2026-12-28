//! Effect definitions and their dependent files are loaded on a task thread.
//! Views over the same snapshots can share the immutable CPU and GPU resources.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

use sb_contract::{AppError, DocId, Part, Project, Result, TaskContext};
use sb_fxmodel::fx_runtime::{FxAppearance, FxBillboardKind, FxEffectDef, FxProxyTarget};
use sb_render::editor::Assets;
use sb_render::viewport_host::{Card, Stage};

use super::resources::Resources;
use crate::core::{FxBank, FxEntry, GameFormat};

#[derive(Default)]
pub(super) struct Requests {
    pub textures: BTreeSet<(i32, char)>,
    pub models: BTreeSet<i32>,
    pub animations: BTreeSet<super::models::AnimationKey>,
    pub proxies: Vec<i32>,
}

impl Requests {
    fn collect(&mut self, def: &FxEffectDef) {
        let mut nodes = vec![&def.root];
        while let Some(node) = nodes.pop() {
            nodes.extend(&node.children);
            match &node.proxy {
                Some(FxProxyTarget::Effect(id)) if *id > 0 => self.proxies.push(*id),
                Some(FxProxyTarget::Inline(effect)) => nodes.push(&effect.root),
                _ => {}
            }
            for look in node.configs.iter().flat_map(|config| &config.appearances) {
                let mut texture = |id, kind| {
                    if id > 0 {
                        self.textures.insert((id, kind));
                    }
                };
                match &look.content {
                    FxAppearance::Billboard(def) => {
                        texture(def.textures[0], 'a');
                        if def.kind == FxBillboardKind::Distortion {
                            texture(def.textures[1], 'n');
                        }
                        if def.kind == FxBillboardKind::MultiTexture {
                            texture(def.textures[1], 'a');
                            texture(def.textures[2], 'a');
                        }
                    }
                    FxAppearance::LensFlare(d) => {
                        for layer in d.layers.iter().flatten() {
                            texture(layer.texture, 'a');
                        }
                    }
                    FxAppearance::LightShaft(d) => texture(d.texture, 'a'),
                    FxAppearance::Tracer(d) => texture(d.texture, 'a'),
                    FxAppearance::GpuParticles(d) if !d.is_spark => texture(d.texture, 'a'),
                    FxAppearance::Model(d) if d.model > 0 => {
                        self.models.insert(d.model);
                        if d.anibnd > 0 {
                            self.animations.insert((d.model, d.anibnd, d.animation));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[derive(Default)]
struct Libraries(Vec<Weak<Library>>);
impl Part for Libraries {}

/// The main version of each requested effect, optionally substituting one
/// specific version for the FX editor. Proxies may refer back to the root.
pub struct Library {
    pub(super) card: Arc<Card>,
    format: Arc<GameFormat>,
    resources: u32,
    saves: u32,
    selected: Option<(i32, DocId)>,
    entries: BTreeMap<i32, Option<(DocId, u32)>>,
    pub(crate) effects: BTreeMap<i32, Arc<FxEffectDef>>,
    pub(super) files: Resources,
    pub(super) failed: Vec<String>,
}

impl Library {
    /// Prepare the effects and their transitive dependencies on a worker.
    /// Missing dependencies are reported by the player. A canceled or stale
    /// request can never replace a current library.
    pub fn load(cx: &TaskContext, stage: &Stage, assets: &Assets, ids: &[i32]) -> Result<Arc<Self>> {
        Self::prepare(cx, stage, assets, ids, None, false)
    }

    pub(crate) fn selected(
        cx: &TaskContext,
        stage: &Stage,
        assets: &Assets,
        doc: DocId,
        reload: bool,
    ) -> Result<Arc<Self>> {
        let id = cx.read(|p| Ok(p.parts.get::<FxBank>()?.entry(doc)?.effect_id()))?;
        Self::prepare(cx, stage, assets, &[id], Some((id, doc)), reload)
    }

    fn prepare(
        cx: &TaskContext,
        stage: &Stage,
        assets: &Assets,
        ids: &[i32],
        selected: Option<(i32, DocId)>,
        reload: bool,
    ) -> Result<Arc<Self>> {
        if !Arc::ptr_eq(&stage.card, &assets.card) {
            return Err(AppError::conflict("The graphics device changed."));
        }
        if !cx.read(|p| Ok(p.parts.get::<FxBank>()?.is_indexed()))? {
            crate::ui_list::index(cx)?;
        }
        let cached = |project: &Project| {
            if reload {
                return None;
            }
            project.parts.get::<Libraries>().ok()?.0.iter().rev().filter_map(Weak::upgrade).find(|library| {
                Arc::ptr_eq(&library.card, &stage.card)
                    && library.selected == selected
                    && ids.iter().all(|id| library.entries.contains_key(id))
                    && library.is_current(project)
            })
        };
        if let Some(previous) = cx.read(|p| Ok(cached(p)))? {
            return Ok(previous);
        }
        let (format, resources, saves, previous) = cx.read(|p| {
            let bank = p.parts.get::<FxBank>()?;
            // A map's active set changes with the camera. Preserve the identity
            // of definitions still in range, so their running instances keep
            // their clocks and particles. Validate the entire proxy chain first.
            let previous = p
                .parts
                .get::<Libraries>()
                .ok()
                .filter(|_| !reload)
                .into_iter()
                .flat_map(|cache| cache.0.iter().rev())
                .filter_map(Weak::upgrade)
                .filter(|lib| lib.selected == selected && Arc::ptr_eq(&lib.card, &stage.card) && lib.is_current(p))
                .collect::<Vec<_>>();
            Ok((bank.format().clone(), bank.resource_version(), bank.saves(), previous))
        })?;
        let mut requests = Requests { proxies: ids.to_vec(), ..Default::default() };
        let mut entries = BTreeMap::new();
        let mut effects = BTreeMap::new();
        let mut failed = Vec::new();
        while let Some(id) = requests.proxies.pop() {
            if entries.contains_key(&id) {
                continue;
            }
            if let Some((stamp, def)) =
                previous.iter().find_map(|lib| Some((lib.entries.get(&id).copied()?, lib.effect(id)?)))
            {
                entries.insert(id, stamp);
                requests.collect(def);
                effects.insert(id, def.clone());
                continue;
            }
            let effect = cx.read(|p| {
                let bank = p.parts.get::<FxBank>()?;
                let Some(entry) = entry(bank, id, selected) else { return Ok(None) };
                Ok(Some(((entry.id(), entry.revision()), bank.source(entry.id()))))
            })?;
            let Some((stamp, source)) = effect else {
                entries.insert(id, None);
                failed.push(format!("f{id}"));
                continue;
            };
            entries.insert(id, Some(stamp));
            let effect = match source.and_then(|s| s.read()) {
                Ok(effect) => effect,
                Err(e) => {
                    failed.push(format!("f{id} ({})", e.message));
                    continue;
                }
            };
            cx.check()?;
            let def = Arc::new(FxEffectDef::from_effect(&effect));
            requests.collect(&def);
            effects.insert(id, def);
        }
        let files = Resources::load(cx, stage, assets, &requests, &mut failed)?;
        let library = Arc::new(Self {
            card: stage.card.clone(),
            format,
            resources,
            saves,
            selected,
            entries,
            effects,
            files,
            failed,
        });
        cx.edit(|p| {
            if !library.is_current(p) {
                return Err(AppError::conflict("Effects changed while the preview was loading."));
            }
            if let Some(previous) = cached(p) {
                return Ok(previous);
            }
            let cache = &mut p.parts.get_or_default::<Libraries>().0;
            cache.retain(|v| v.strong_count() != 0);
            cache.push(Arc::downgrade(&library));
            Ok(library)
        })
    }

    /// Edits, undo, reloads, and resource staging invalidate cached data.
    pub fn is_current(&self, project: &Project) -> bool {
        let Ok(bank) = project.parts.get::<FxBank>() else { return false };
        Arc::ptr_eq(bank.format(), &self.format)
            && bank.saves() == self.saves
            && bank.resource_version() == self.resources
            && self
                .entries
                .iter()
                .all(|(&id, &stamp)| entry(bank, id, self.selected).map(|e| (e.id(), e.revision())) == stamp)
    }

    pub fn effect(&self, id: i32) -> Option<&Arc<FxEffectDef>> {
        self.effects.get(&id)
    }

    pub fn missing(&self) -> &[String] {
        &self.failed
    }
}

fn entry(bank: &FxBank, id: i32, selected: Option<(i32, DocId)>) -> Option<&FxEntry> {
    match selected {
        Some((number, doc)) if number == id => bank.entry(doc).ok().filter(|e| e.effect_id() == id),
        _ => bank.get(id),
    }
}
