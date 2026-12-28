use std::collections::{BTreeSet, HashMap, HashSet};

use sb_contract::{AppError, Result};
use sb_havok::{HavokDocument, HavokSdk, HavokSource, ObjectGraph, ObjectId, Record};
use sb_settings::Localization;

use super::animations::AnimationName;
use super::edit::{BehaviorEdit, Operation};
use super::paste::with_label;
use super::variables::VariableSnapshot;
use crate::behavior_core::{int, text, Behavior, Copier};
use crate::doc_model::{gone, Draft, HavokMeta, IndexRole, Order, Place, Step, Walk};

/// A generator as it was when it was copied, for pasting into another file, or into the same one when that isn't open any more
/// (`HavokGeneratorSnapshot`). It needs neither the file nor its project.
#[derive(Debug, Clone)]
pub struct GeneratorSnapshot {
    /// What the outline called it.
    pub label: String,
    /// Has only the generator, which is the root, and what is below it.
    document: HavokDocument,
    names: Vec<NamedField>,
    /// The variables that it uses, by name.
    variables: HashMap<String, VariableSnapshot>,
}

/// A field with the number of an event, a variable or a character property (`HavokSnapshotRef`).
#[derive(Debug, Clone)]
struct NamedField {
    at: Place,
    role: IndexRole,
    /// `None` when the file had nothing with the number.
    name: Option<String>,
    /// Which one of several with the same name.
    occurrence: usize,
}

/// What a paste into another file would add to it (`HavokCrossPastePlan`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PastePlan {
    /// The events that the file lacks. Fields that name one that isn't added name none after the paste.
    pub events: Vec<String>,
    /// The variables that it lacks. Bindings to one that isn't added are left out.
    pub variables: Vec<String>,
    /// The character properties that it lacks. They can't be added, so bindings to them are left out.
    pub character_properties: Vec<String>,
    /// How many animations no clip of the file plays yet.
    pub animations: usize,
    /// How many of the transition effects the file has already, by their class and name.
    pub effects: usize,
}

impl PastePlan {
    /// What happens besides the events and variables, a line for each.
    pub fn notes(&self, words: &Localization) -> Vec<String> {
        let properties = self.character_properties.len();
        let lost = (properties > 0).then(|| words.format("HAVOK_CrossPaste_Character_Properties", &[&properties]));
        let animations = words.format("HAVOK_CrossPaste_Animations", &[&self.animations]);
        let effects = words.format("HAVOK_CrossPaste_Effects", &[&self.effects]);
        lost.into_iter().chain([animations, effects]).collect()
    }
}

/// A document that has only a copy of an object and of what is below it.
pub(super) fn detached(source: &HavokDocument, object: &Place) -> Result<HavokDocument> {
    let mut document = HavokDocument {
        profile: source.profile,
        info: source.info.clone(),
        objects: ObjectGraph::new(source.objects.registry()),
        root: ObjectId(0),
        compendium: None,
        source: HavokSource::Tagfile(None),
    };
    let mut copier = Copier::to_other_file(source, |_| None);
    let mut draft = Draft::new(&document);
    copier.copy(&mut draft, object)?;
    draft.finish()?.apply_to(&mut document)?;
    document.root = copier.copy_of(object).and_then(|copy| copy.as_object()).ok_or_else(gone)?;
    Ok(document)
}

/// The class and the name of a transition effect. `None` for one without a name, which is never the same as another.
fn effect(record: &Record) -> Option<(&'static str, &str)> {
    let name = Some(text(record, "name")).filter(|name| !name.is_empty())?;
    record.ty().is_a("hkbTransitionEffect").then_some((&*record.ty().data().identity, name))
}

fn is_clip(record: &Record) -> bool {
    &*record.ty().identity == "hkbClipGenerator"
}

/// What the C# app calls the classes of a version of Havok.
fn class_set(sdk: HavokSdk) -> String {
    match sdk {
        HavokSdk::Hk5x => "Havok.hk55".to_owned(),
        sdk => format!("Havok.{sdk:?}").replace(".Hk", ".hk"),
    }
}

impl<'a> Behavior<'a> {
    /// Copies a generator with all that is below it, transition effects too.
    pub fn snapshot(&self, generator: &Place, meta: &HavokMeta) -> Result<GeneratorSnapshot> {
        let document = detached(self.document, generator)?;
        let (mut names, mut variables) = (Vec::new(), HashMap::new());
        for (owner, record) in Walk::new(&document, document.root, Order::Declared) {
            for (field, role) in &*meta.index_fields(document.profile.sdk, record.ty()) {
                let role = match role {
                    IndexRole::Variable if int(record, "bindingType") == Some(1) => IndexRole::CharacterProperty,
                    IndexRole::Event | IndexRole::Variable => *role,
                    _ => continue,
                };
                let index = int(record, &record.ty().fields()[*field].name).unwrap_or(-1);
                let known = self.names(role).unwrap_or_default();
                let name = known.get(index).map(str::to_owned);
                if let (IndexRole::Variable, Some(name)) = (role, &name) {
                    if let (false, Some(variable)) = (variables.contains_key(name), self.snapshot_variable(index)) {
                        variables.insert(name.clone(), variable);
                    }
                }
                let at = owner.then(Step::Field(*field as u16));
                names.push(NamedField { at, role, name, occurrence: known.occurrence_of(index) });
            }
        }
        Ok(GeneratorSnapshot { label: self.outline_label(generator), document, names, variables })
    }

    /// What a paste into this file would add (`PlanCrossPaste`). Refuses copies from files of another version of Havok.
    pub fn plan_paste(&self, snapshots: &[GeneratorSnapshot], words: &Localization) -> Result<PastePlan> {
        self.check_classes(snapshots, words)?;
        let missing = |role| {
            let known: HashSet<_> = self.names(role).unwrap_or_default().iter().collect();
            let fields = snapshots.iter().flat_map(|snapshot| &snapshot.names).filter(|field| field.role == role);
            let names: BTreeSet<_> = fields.filter_map(|field| field.name.as_ref()).collect();
            let mut names: Vec<_> = names.into_iter().filter(|name| !known.contains(&***name)).cloned().collect();
            // As .NET sorts them
            names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            names
        };
        let animation = |clip: &Record| Some(clip.str("animationName").ok()??.to_uppercase());
        let clips = self.symbols.clips.iter().filter_map(|clip| self.record(clip));
        let played: HashSet<_> = clips.filter_map(animation).collect();
        let objects =
            || snapshots.iter().flat_map(|snapshot| snapshot.document.objects.iter()).map(|(_, object)| object);
        let animations: HashSet<_> = objects().filter(|object| is_clip(object)).filter_map(animation).collect();
        let effects = self.effects();
        Ok(PastePlan {
            events: missing(IndexRole::Event),
            variables: missing(IndexRole::Variable),
            character_properties: missing(IndexRole::CharacterProperty),
            animations: animations.difference(&played).count(),
            effects: objects().filter_map(effect).filter(|effect| effects.contains_key(effect)).count(),
        })
    }

    fn check_classes(&self, snapshots: &[GeneratorSnapshot], words: &Localization) -> Result<()> {
        let ours = self.document.profile.sdk;
        let theirs = snapshots.iter().map(|snapshot| snapshot.document.profile.sdk).find(|theirs| *theirs != ours);
        theirs.map_or(Ok(()), |theirs| {
            let arguments = [class_set(theirs), class_set(ours)];
            let [theirs, ours] = &arguments;
            Err(AppError::refused(words.format("HAVOK_CrossPaste_Error_Version", &[theirs, ours])))
        })
    }

    /// The transition effects of the file by class and name, of several the first.
    fn effects(&self) -> HashMap<(&'static str, &'a str), ObjectId> {
        let mut effects = HashMap::new();
        for place in self.symbols.objects() {
            if let (Some(object), Some(effect)) = (place.as_object(), self.record(place).and_then(effect)) {
                effects.entry(effect).or_insert(object);
            }
        }
        effects
    }
}

/// What a paste into another file made.
#[derive(Debug, Default)]
pub struct Pasted {
    /// The copies.
    pub objects: Vec<Place>,
    /// Why some of the copies, events or variables could not be added. The others were.
    pub errors: Vec<AppError>,
}

impl BehaviorEdit<'_> {
    /// Pastes generators that were copied from another file, or from this one some time ago (`CrossPaste`): next to the target, or
    /// into it when they are clips, as [`Operation::paste`] does. Before them it adds those events and variables of the
    /// [`PastePlan`] that are given.
    pub fn paste_snapshots(
        &mut self,
        snapshots: &[GeneratorSnapshot],
        target: Option<&Place>,
        events: &[String],
        variables: &[String],
    ) -> Pasted {
        let mut pasted = Pasted::default();
        if let Err(error) = self.run(|op| op.behavior.check_classes(snapshots, &op.context.words)) {
            pasted.errors.push(error);
            return pasted;
        }
        for event in events {
            pasted.errors.extend(self.run(|op| op.add_event(event)).err());
        }
        for name in variables {
            if let Some(variable) = snapshots.iter().find_map(|snapshot| snapshot.variables.get(name)) {
                pasted.errors.extend(self.run(|op| op.paste_variable(variable)).err());
            }
        }
        for snapshot in snapshots {
            let target = target.and_then(|target| self.now(target));
            match self.run(|op| op.paste_snapshot(snapshot, target.as_ref())) {
                Ok(object) => pasted.objects.push(object),
                Err(error) => pasted.errors.push(error),
            }
        }
        pasted
    }
}

impl Operation<'_> {
    /// Pastes one generator that was copied from another file (`BuildCrossPaste`).
    fn paste_snapshot(&mut self, snapshot: &GeneratorSnapshot, target: Option<&Place>) -> Result<Place> {
        let behavior = self.behavior;
        let source = &snapshot.document;
        let effects = behavior.effects();
        // C# copies one that is in a list, though its plan counts that too
        let ours = |object| effect(source.objects.get(object)?).and_then(|effect| effects.get(&effect).copied());
        let mut copier = Copier::to_other_file(source, ours);
        let root = Place::from(source.root);
        let new = copier.copy(&mut self.draft, &root)?;
        let copy = copier.copy_of(&root).ok_or_else(gone)?;
        self.number_again(snapshot, &copier)?;

        if is_clip(source.root()) {
            let selector = self.selector_for(target, &snapshot.label)?;
            self.fit_clip(source.root(), &copy, &selector).map_err(with_label(&snapshot.label))?;
            let list = self.list(&selector, "generators").ok_or_else(gone)?;
            self.draft.push(&list, new)?;
            return Ok(copy);
        }
        for (clip, record) in Walk::new(source, root, Order::DeclaredBackwards).filter(|(_, record)| is_clip(record)) {
            let animation = text(record, "animationName");
            // None below an effect that the file has already. C# adds the animations of those too, which nothing plays then
            if let (Some(name), Some(clip)) = (AnimationName::parse(animation), copier.copy_of(&clip)) {
                self.play(&clip, &format!("a{}", &animation[1..]), name.category)
                    .map_err(with_label(&snapshot.label))?;
            }
        }
        let placement = self.placement_for(target, &snapshot.label)?;
        self.place_generator(&copy, &placement).map_err(with_label(&snapshot.label))?;
        Ok(copy)
    }

    /// Makes a clip one for a selector: the animation of that, for the category of the clip or the next free one.
    fn fit_clip(&mut self, clip: &Record, copy: &Place, selector: &Place) -> Result<()> {
        let old = text(clip, "animationName");
        let Some(AnimationName { category, category_digits, id_digits }) = AnimationName::parse(old) else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Clip_Animation_Name", &[&old]));
        };
        let category = self.behavior.category_in(selector, Some(category));
        // First only the category, as C#, so that the name of the clip is always a text of its own
        let (_, id) = old.split_at(old.len() - id_digits);
        self.rename_clip(copy, &format!("a{category:0>category_digits$}_{id}"))?;
        let id = self.behavior.int(selector, "animId");
        self.play(copy, &format!("a{category:0>category_digits$}_{id:0>id_digits$}"), category)
    }

    /// Gives the fields of a copy the numbers that the events, variables and character properties have in this file.
    fn number_again(&mut self, snapshot: &GeneratorSnapshot, copier: &Copier) -> Result<()> {
        let mut lost = HashSet::new();
        for field in &snapshot.names {
            // None below an effect that the file has already
            let Some(at) = copier.copy_of(&field.at) else { continue };
            let names = self.behavior.names(field.role).unwrap_or_default();
            let number = field.name.as_ref().and_then(|name| names.index_of(name, field.occurrence));
            let (owner, _) = at.split_last().ok_or_else(gone)?;
            let is_binding = || self.record(&owner).is_some_and(|owner| owner.get("memberPath").is_some());
            if number.is_none() && field.role != IndexRole::Event && is_binding() {
                lost.insert(owner);
            } else {
                self.draft.set(&at, number.unwrap_or(-1))?;
            }
        }
        match lost.is_empty() {
            true => Ok(()),
            false => self.leave_out_bindings(copier, &lost),
        }
    }

    /// Takes bindings out of a copy, and sets that have none left, because the game's files have no empty ones (`DropBindings`).
    pub(super) fn leave_out_bindings(&mut self, copier: &Copier, lost: &HashSet<Place>) -> Result<()> {
        let copies: Vec<Place> = copier.copies().map(|(_, copy)| copy.into()).collect();
        let mut empty = HashSet::new();
        for set in &copies {
            let record = self.record(set).filter(|record| &*record.ty().identity == "hkbVariableBindingSet");
            let Some(enabling) = record.map(|record| int(record, "indexOfBindingToEnable")) else { continue };
            let bindings = set.targets_in(&self.draft, "bindings");
            let is_left = |index: &usize| bindings[*index].as_ref().is_none_or(|binding| !lost.contains(binding));
            let left: Vec<_> = (0..bindings.len()).filter(is_left).collect();
            let list = self.list(set, "bindings").ok_or_else(gone)?;
            for index in (0..bindings.len()).rev().filter(|index| !is_left(index)) {
                self.draft.remove(&list, index)?;
            }
            if let Some(old) = enabling {
                let now = left.iter().position(|index| usize::try_from(old) == Ok(*index));
                self.draft.set_field(set, "indexOfBindingToEnable", now.map_or(-1, |index| index as i64))?;
            }
            if left.is_empty() {
                empty.extend(set.as_object());
            }
        }
        for copy in copies {
            if let Some(object) = self.draft.new_mut(&copy) {
                object.visit_pointers_mut(&mut |pointer| *pointer = pointer.filter(|set| !empty.contains(set)));
            }
        }
        Ok(())
    }
}
