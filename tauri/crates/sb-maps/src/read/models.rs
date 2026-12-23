//! The models of a map. The editor doesn't manage them: they follow from the names that parts use.

use std::collections::HashSet;

use sb_contract::Result;
use sb_fields::{ObjectValue, Value};
use sb_msb::{Entry, Param};
use sb_project::project_model::names::culture_key;

use super::file::with_map;
use super::MapFile;

/// The path of the file a model was made from, by the names of the map and the model.
type Source = fn(&str, &str) -> String;

/// Which model to make for a name (`ModelRule`).
struct Rule {
    /// How the name begins, in any case.
    prefix: &'static str,
    /// The C# class.
    kind: &'static str,
    source: Option<Source>,
}

const fn rule(prefix: &'static str, kind: &'static str, source: Source) -> Rule {
    Rule { prefix, kind, source: Some(source) }
}

const DES: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"N:\DemonsSoul\data\Model\map\{map}\sib\{name}.sib")),
    rule("h", "Collision", |map, name| format!(r"N:\DemonsSoul\data\Model\map\{map}\hkxwin\{name}.hkxwin")),
    rule("o", "Object", |_, name| format!(r"N:\DemonsSoul\data\Model\obj\{name}\sib\{name}.sib")),
    rule("c", "Enemy", |_, name| format!(r"N:\DemonsSoul\data\Model\chr\{name}\sib\{name}.sib")),
    rule("n", "Navmesh", |map, name| format!(r"N:\DemonsSoul\data\Model\map\{map}\navimesh\{name}.SIB")),
];

const DS1: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"N:\FRPG\data\Model\map\{map}\sib\{name}.sib")),
    rule("h", "Collision", |map, name| format!(r"N:\FRPG\data\Model\map\{map}\hkxwin\{name}.hkxwin")),
    rule("o", "Object", |_, name| format!(r"N:\FRPG\data\Model\obj\{name}\sib\{name}.sib")),
    rule("c", "Enemy", |_, name| format!(r"N:\FRPG\data\Model\chr\{name}\sib\{name}.sib")),
    rule("n", "Navmesh", |map, name| format!(r"N:\FRPG\data\Model\map\{map}\navimesh\{name}.sib")),
];

/// Its models have no path.
const DS2: &[Rule] = &[
    Rule { prefix: "m", kind: "MapPiece", source: None },
    Rule { prefix: "h", kind: "Collision", source: None },
    Rule { prefix: "o", kind: "Object", source: None },
    Rule { prefix: "n", kind: "Navmesh", source: None },
];

const BB: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"N:\SPRJ\data\Model\map\{map}\sib\{name}A{}.sib", area(map))),
    rule("h", "Collision", |map, name| format!(r"N:\SPRJ\data\Model\map\{map}\hkt\{name}A{}.hkt", area(map))),
    rule("o", "Object", |_, name| format!(r"N:\SPRJ\data\Model\obj\{}\{name}\sib\{name}.sib", part(name, 0, 3))),
    // The game's own maps have this one in upper case
    rule("c", "Enemy", |_, name| {
        let extension = if name == "c0000" { "SIB" } else { "sib" };
        format!(r"N:\SPRJ\data\Model\chr\{name}\sib\{name}.{extension}")
    }),
    rule("n", "Navmesh", |map, name| format!(r"N:\SPRJ\data\Model\map\{map}\navimesh\{name}A{}.sib", area(map))),
];

/// Dark Souls III and Sekiro.
const FDP: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"N:\FDP\data\Model\map\{map}\sib\{name}.sib")),
    rule("h", "Collision", |map, name| format!(r"N:\FDP\data\Model\map\{map}\hkt\{name}.hkt")),
    rule("o", "Object", |_, name| format!(r"N:\FDP\data\Model\obj\{name}\sib\{name}.sib")),
    rule("c", "Enemy", |_, name| format!(r"N:\FDP\data\Model\chr\{name}\sib\{name}.sib")),
];

const ER: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"N:\GR\data\Model\map\{map}\sib\{name}.sib")),
    rule("h", "Collision", |map, name| format!(r"N:\GR\data\Model\map\{map}\hkt\{name}.hkt")),
    rule("aeg", "Asset", |_, name| asset(r"N:\GR", name)),
    rule("c", "Enemy", |_, name| format!(r"N:\GR\data\Model\chr\{name}\sib\{name}.sib")),
];

const NR: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"W:\CL\data\Model\map\{map}\sib\{name}.sib")),
    rule("h", "Collision", |map, name| format!(r"W:\CL\data\Model\map\{map}\hkt\{name}.hkt")),
    rule("aeg", "Asset", |_, name| asset(r"W:\CL", name)),
    rule("c", "Enemy", |_, name| format!(r"W:\CL\data\Model\chr\{name}\sib\{name}.sib")),
];

const AC6: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"N:\FNR\data\Model\map\{map}\sib\{name}.sib")),
    rule("h", "Collision", |map, name| format!(r"N:\FNR\data\Model\map\{map}\hkt\{name}.hkt")),
    rule("aeg", "Asset", |_, name| asset(r"N:\FNR", name)),
    rule("c", "Enemy", |_, name| format!(r"N:\FNR\data\Model\chr\{name}\sib\{name}.sib")),
];

const DB_NT: &[Rule] = &[
    rule("m", "MapPiece", |map, name| format!(r"W:\PHX\data\Model\map\{map}\sib\{name}.sib")),
    rule("h", "Collision", |map, name| format!(r"W:\PHX\data\Model\map\{map}\hkt\{name}.hkt")),
    rule("aeg", "Asset", |_, name| asset(r"W:\PHX", name)),
    rule("c", "Enemy", |_, name| format!(r"W:\PHX\data\Model\chr\{name}\sib\{name}.sib")),
    // A guess in the C# too
    rule("aep", "PrefabAsset", |_, name| asset(r"W:\PHX", name)),
];

fn asset(root: &str, name: &str) -> String {
    format!(r"{root}\data\Asset\Environment\geometry\{}\{name}\sib\{name}.sib", part(name, 0, 6))
}

/// The area of a map in the paths of Bloodborne: `24` of `m24_01_00_00`.
fn area(map: &str) -> String {
    part(map, 1, 2)
}

/// `Substring`, but as much as there is of a text that is too short for it. The C# can't save a map then.
fn part(text: &str, start: usize, length: usize) -> String {
    text.chars().skip(start).take(length).collect()
}

impl MapFile {
    fn model_rules(&self) -> &'static [Rule] {
        match self {
            Self::DES(_) => DES,
            Self::DS1(_) => DS1,
            Self::DS2(_) => DS2,
            Self::BB(_) => BB,
            Self::DS3(_) | Self::SDT(_) => FDP,
            Self::ER(_) => ER,
            Self::NR(_) => NR,
            Self::AC6(_) => AC6,
            Self::DB_NT(_) => DB_NT,
        }
    }

    /// Adds a model for every name, in .NET's order of the names. One that the map had when it was read is added as it
    /// is, so that a map without changes is written as it was. Without one it is made from how the name begins. A name
    /// can be given more than once.
    ///
    /// Returns the names that say nothing about the kind of model. They get none, and a part that uses one keeps the
    /// map from being written ([`Msb::missing_references`](sb_msb::Msb::missing_references) has those parts).
    pub fn add_models(
        &mut self,
        map_name: &str,
        models: impl IntoIterator<Item = (String, Option<ObjectValue>)>,
    ) -> Result<Vec<String>> {
        let rules = self.model_rules();
        with_map!(self, msb => add_values(&mut msb.models, rules, map_name, models))
    }

    /// Makes the models of a map that was edited in place those that a save writes: all it has, and one for every other
    /// name that a part uses. Returns the names that get none, as [`add_models`](Self::add_models) does.
    pub fn rebuild_models(&mut self, map_name: &str) -> Vec<String> {
        let rules = self.model_rules();
        with_map!(self, msb => {
            let loaded = std::mem::take(&mut msb.models.entries).into_iter();
            let loaded = loaded.map(|model| (model.name.clone(), Some(model)));
            let used = msb.parts.entries.iter().filter_map(|part| part.model_name());
            let used = used.map(|name| (name.to_owned(), None));
            add(&mut msb.models, rules, map_name, loaded.chain(used).collect())
        })
    }
}

fn add_values<M: Entry>(
    param: &mut Param<M>,
    rules: &[Rule],
    map: &str,
    models: impl IntoIterator<Item = (String, Option<ObjectValue>)>,
) -> Result<Vec<String>> {
    let read = |(name, value): (String, Option<ObjectValue>)| {
        Ok((name, value.map(|value| M::from_value(&value)).transpose()?))
    };
    Ok(add(param, rules, map, models.into_iter().map(read).collect::<Result<_>>()?))
}

fn add<M: Entry>(param: &mut Param<M>, rules: &[Rule], map: &str, mut models: Vec<(String, Option<M>)>) -> Vec<String> {
    let is_loaded = |(_, model): &&(String, Option<M>)| model.is_some();
    let mut known: HashSet<_> = models.iter().filter(is_loaded).map(|(name, _)| name.clone()).collect();
    models.retain(|(name, model)| model.is_some() || known.insert(name.clone()));
    models.sort_by_cached_key(|(name, _)| culture_key(name));

    let mut skipped = Vec::new();
    for (name, loaded) in models {
        // The C# drops a loaded one that no rule fits, and then can't write the parts that use it
        match loaded.or_else(|| make(rules, map, &name)) {
            Some(model) => param.entries.push(model),
            // A part with a blank name has no model
            None if name.is_empty() => {}
            None => skipped.push(name),
        }
    }
    skipped
}

fn make<M: Entry>(rules: &[Rule], map: &str, name: &str) -> Option<M> {
    let begins_with = |prefix: &str| name.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix));
    let rule = rules.iter().find(|rule| begins_with(rule.prefix))?;
    let mut model = M::new_of(M::KINDS.iter().position(|kind| kind.name == rule.kind)?);
    model.set_name(name.to_owned());
    if let Some(source) = rule.source {
        let ty = model.object_type();
        let field = ty.position("SibPath").or_else(|| ty.position("SourcePath"))?;
        model.set_at(field, Value::String(source(map, name))).ok()?;
    }
    Some(model)
}
