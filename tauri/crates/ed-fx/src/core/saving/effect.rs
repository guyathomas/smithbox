use crate::core::entry::{FxEntry, ResourceList};
use crate::core::format::Content;
use crate::core::{fxr3_stem, EffectSource, FxBank, Packed};
use sb_contract::{DocId, Result, VanillaStatus};
use sb_fx::fxr3::{FxrGame, FxrSchema};
use sb_fxmodel::fx_model::{FxEffect, FxrEffect};
use sb_project::vfs::Text;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

/// An effect as it was when the save began.
pub struct SavedEffect {
    pub doc: DocId,
    pub effect_id: i32,
    pub stem: Arc<str>,
    pub resource_list: ResourceList,
    /// Whether the lists of the binders are written over with that one.
    pub is_replacing_list: bool,
    /// The stem of the effect that a new list is a copy of.
    pub list_from: Option<String>,
    source: EffectSource,
    packed: Option<Packed>,
    vanilla: VanillaStatus,
    vanilla_packed: Option<Packed>,
    /// That of the entry.
    pub is_uneven: Arc<AtomicBool>,
    file: OnceLock<Result<EffectFile>>,
}

/// What a save writes for an effect, and what the bank knows of it afterwards.
#[derive(Clone)]
pub struct EffectFile {
    pub bytes: Vec<u8>,
    /// What the resource list has to have: `s88610_a.tif`, `s88300.sib`.
    pub resources: Vec<String>,
    pub packed: Packed,
    pub vanilla: VanillaStatus,
    pub vanilla_packed: Option<Packed>,
}

impl SavedEffect {
    /// None for an entry without content, which can't be.
    pub fn new(bank: &FxBank, entry: &FxEntry) -> Option<Self> {
        Some(Self {
            doc: entry.id,
            effect_id: entry.effect_id,
            stem: entry.stem.clone(),
            resource_list: entry.resource_list.clone(),
            is_replacing_list: entry.resource_list.is_replacing || entry.is_list_replaced,
            list_from: entry.resource_list.copy_of.map(fxr3_stem),
            source: bank.source(entry.id).ok()?,
            packed: entry.packed.clone(),
            vanilla: entry.vanilla,
            vanilla_packed: entry.vanilla_packed.clone(),
            is_uneven: entry.is_uneven.clone(),
            file: OnceLock::new(),
        })
    }

    /// Made when the first binder needs it. Tells also whether this was the first time.
    pub fn file(&self, text: &Text) -> (&Result<EffectFile>, bool) {
        let mut is_new = false;
        let file = self.file.get_or_init(|| {
            is_new = true;
            self.make(text)
        });
        (file, is_new)
    }

    fn make(&self, text: &Text) -> Result<EffectFile> {
        let (bytes, resources) = match &self.source.content {
            Content::Open(effect) => {
                // The one that is open stays as it is, as an undo step may put parts of it back
                let mut effect = FxEffect::clone(effect);
                self.complete_lists(&mut effect, text);
                (effect.to_bytes()?, resources(&effect))
            }
            Content::Packed(packed) => {
                // Nothing in it changed. An effect that can't be read is still written as it was
                let is_fxr3 = matches!(*self.source.format, crate::core::GameFormat::Fxr { .. });
                let read = is_fxr3.then(|| self.source.read().ok()).flatten();
                (packed.unpack()?, read.map(|effect| resources(&effect)).unwrap_or_default())
            }
        };
        let packed = Packed::new(&bytes);
        let (vanilla, vanilla_packed) = self.compare(&packed);
        Ok(EffectFile { bytes, resources, packed, vanilla, vanilla_packed })
    }

    fn complete_lists(&self, effect: &mut FxEffect, text: &Text) {
        let FxEffect::Dlse(dlse) = effect else { return effect.update_lists() };
        let count = dlse.complete_lists();
        if count > 0 {
            tracing::info!("{}", text("FX_Data_Resources_Appended", &[&self.stem, &count.to_string()]));
        }
    }

    /// An effect that was the game's until now has the game's bytes as those it was read from.
    fn compare(&self, saved: &Packed) -> (VanillaStatus, Option<Packed>) {
        let game = match self.vanilla {
            VanillaStatus::Unchanged => self.vanilla_packed.as_ref().or(self.packed.as_ref()),
            VanillaStatus::Modified => self.vanilla_packed.as_ref(),
            VanillaStatus::Added | VanillaStatus::NoVanilla | VanillaStatus::None => None,
        };
        match game {
            None => (self.vanilla, None),
            Some(game) if game == saved => (VanillaStatus::Unchanged, None),
            Some(game) => (VanillaStatus::Modified, Some(game.clone())),
        }
    }
}

/// The names that the resource list of an effect of the newer games must have.
fn resources(effect: &FxEffect) -> Vec<String> {
    match effect {
        FxEffect::Fxr(effect) => listed_resources(effect, effect.schema(), effect.game()),
        FxEffect::Dlse(_) | FxEffect::Fxr1(_) => Vec::new(),
    }
}

fn listed_resources(effect: &FxrEffect, schema: &FxrSchema, game: FxrGame) -> Vec<String> {
    // A value of a kind that the schema doesn't expect is in a damaged effect, whose list then stays as it is
    let resources = effect.fxr().resources(schema, game).unwrap_or_default();
    let name = |resource: &sb_fx::fxr3::FxrResource| {
        let id = resource.id;
        match resource.kind {
            _ if id <= 0 => None,
            "texture" => Some(format!("s{id:05}_{}.tif", resource.texture_type.unwrap_or("a"))),
            "model" => Some(format!("s{id:05}.sib")),
            _ => None,
        }
    };
    resources.iter().filter_map(name).collect()
}
