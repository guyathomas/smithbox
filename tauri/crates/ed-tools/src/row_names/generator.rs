//! Names for rows from what they are linked to (`RowNameGeneratorCore.cs`).

use std::cell::OnceCell;
use std::collections::HashMap;

use ed_param::assets::ParamAssets;
use ed_param::bank::{ParamBanks, ParamDoc};
use ed_param::references::RowTexts;
use ed_text::text_core::find_text;
use indexmap::{IndexMap, IndexSet};
use sb_contract::{DocId, Project, ProjectType, Result};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{AliasType, FileKind, ProjectModel};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::animations::{Character, Characters};
use super::links::{column, number, Condition, Labels, Link, RowLink};
use super::text::{clean, cut};

/// How often names that were just generated are used for others.
const ROUNDS: usize = 8;

const NPC_BEHAVIOR: &str = "BehaviorParam";
const PLAYER_BEHAVIOR: &str = "BehaviorParam_PC";
const PLAYER: &str = "c0000";
const NPC_BASE: i32 = 200_000_000;
const PLAYER_BASE: i32 = 100_000_000;
const VARIATION_SCALE: i32 = 1000;

/// Where names may come from and how they are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "RowNameOptions")]
pub struct Options {
    /// Some params have a rule of their own instead of the other sources.
    pub param_rules: bool,
    pub row_text: bool,
    pub animations: bool,
    pub incoming: bool,
    pub text_refs: bool,
    pub param_refs: bool,
    pub aliases: bool,
    /// Rows with a name keep it.
    pub only_unnamed: bool,
    /// A name that was generated can name the rows that are linked to its row.
    pub chain: bool,
    /// The rows that lead to a row are asked before those that it leads to.
    pub prefer_incoming: bool,
    /// The name has behind it where it is from.
    pub source_label: bool,
    pub animation_id: bool,
    /// Item lots begin with the name of their map.
    pub item_lot_map: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "RowNameSource")]
pub enum Source {
    RowText,
    Animation,
    ParamRule,
    Incoming,
    TextRef,
    ParamRef,
    Alias,
}

impl Source {
    pub fn key(self) -> &'static str {
        match self {
            Self::RowText => "PARAM_RowNameGen_Source_Short_Row_Text",
            Self::Animation => "PARAM_RowNameGen_Source_Short_Animation",
            Self::ParamRule => "PARAM_RowNameGen_Source_Short_Param_Rule",
            Self::Incoming => "PARAM_RowNameGen_Source_Short_Incoming",
            Self::TextRef => "PARAM_RowNameGen_Source_Short_Text_Ref",
            Self::ParamRef => "PARAM_RowNameGen_Source_Short_Param_Ref",
            Self::Alias => "PARAM_RowNameGen_Source_Short_Alias",
        }
    }
}

/// A new name for a row.
#[derive(Debug, Clone)]
pub struct Generated {
    pub doc: DocId,
    pub param: String,
    /// The `uid` of the row.
    pub row: u32,
    pub id: i32,
    pub old: String,
    pub new: String,
    pub source: Source,
    /// How the name was found, as a sentence.
    pub detail: String,
}

/// A name that was found, before it is known whether it is new.
#[derive(Debug, Clone)]
pub(super) struct Named {
    pub name: String,
    pub source: Source,
    pub detail: String,
}

/// The index of a param, and that of a row in it.
pub(super) type RowAt = (usize, usize);

/// Rows to name, by the index of their param.
pub(super) type Targets = Vec<(usize, Vec<usize>)>;

/// A row that leads to another.
#[derive(Debug, Clone, Copy)]
pub(super) struct Incoming<'a> {
    pub row: RowAt,
    pub label: &'a str,
}

/// What was looked up for a param.
struct OfParam<'a> {
    links: OnceCell<Vec<Link<'a>>>,
    texts: OnceCell<RowTexts<'a>>,
}

/// The indices of rows by a number that they have.
type ByVariation<T> = IndexMap<i32, Vec<T>>;

pub(super) struct Generator<'a> {
    pub project: &'a Project,
    pub model: &'a ProjectModel,
    pub words: &'a Localization,
    pub labels: Labels<'a>,
    pub options: Options,
    pub docs: Vec<&'a ParamDoc>,
    by_name: HashMap<&'a str, usize>,
    of_param: Vec<OfParam<'a>>,
    /// The names of the rounds before. Those of a round only count in the next, so that the order of rows doesn't matter.
    settled: HashMap<RowAt, String>,
    pub incoming: HashMap<RowAt, Vec<Incoming<'a>>>,
    aliases: [OnceCell<HashMap<String, &'a str>>; 7],
    pub(super) map_names: OnceCell<HashMap<String, String>>,
    characters: Option<&'a Characters>,
    with_time_acts: OnceCell<IndexSet<String>>,
    npc_variations: OnceCell<ByVariation<String>>,
    weapon_variations: OnceCell<ByVariation<usize>>,
}

/// The lists that names are taken from.
const ALIASES: [AliasType; 7] = [
    AliasType::Characters,
    AliasType::EventFlags,
    AliasType::Movies,
    AliasType::Cutscenes,
    AliasType::Particles,
    AliasType::Sounds,
    AliasType::Assets,
];

impl<'a> Generator<'a> {
    pub fn new(
        project: &'a Project,
        words: &'a Localization,
        settings: &'a Settings,
        options: Options,
    ) -> Result<Self> {
        let assets: &ParamAssets = project.parts.get()?;
        let docs: Vec<_> = project.parts.get::<ParamBanks>()?.primary.docs().collect();
        Ok(Self {
            project,
            model: project.parts.get()?,
            words,
            labels: Labels { assets, language: &settings.param_editor.ParamEditor_Annotation_Language },
            options,
            by_name: docs.iter().enumerate().map(|(at, doc)| (&*doc.name, at)).collect(),
            of_param: docs.iter().map(|_| OfParam { links: OnceCell::new(), texts: OnceCell::new() }).collect(),
            docs,
            settled: HashMap::new(),
            incoming: HashMap::new(),
            aliases: Default::default(),
            map_names: OnceCell::new(),
            characters: project.parts.get::<Characters>().ok(),
            with_time_acts: OnceCell::new(),
            npc_variations: OnceCell::new(),
            weapon_variations: OnceCell::new(),
        })
    }

    /// Those of the rows that may get a name.
    pub fn targets(&self, rows: impl IntoIterator<Item = (usize, Vec<usize>)>) -> Targets {
        let only_unnamed = self.options.only_unnamed;
        let of_param = |(param, rows): (usize, Vec<usize>)| {
            let is_wanted = |row: &usize| !only_unnamed || self.own_name((param, *row)).trim().is_empty();
            (param, rows.into_iter().filter(is_wanted).collect::<Vec<_>>())
        };
        rows.into_iter().map(of_param).filter(|(_, rows)| !rows.is_empty()).collect()
    }

    /// The new names. Those that are the same as the old ones are left out.
    pub fn generate(mut self, targets: &Targets, check: &dyn Fn() -> Result<()>) -> Result<Vec<Generated>> {
        // Some rules use it too
        if self.options.incoming || self.options.param_rules {
            self.find_incoming(targets, check)?;
        }
        let mut results = Vec::new();
        for _ in 0..if self.options.chain { ROUNDS } else { 1 } {
            let mut found = Vec::new();
            for (param, rows) in targets {
                check()?;
                let open = rows.iter().map(|row| (*param, *row)).filter(|row| !self.settled.contains_key(row));
                found.extend(open.filter_map(|row| Some((row, self.name(row)?))));
            }
            if found.is_empty() {
                break;
            }
            for ((param, row), named) in found {
                let doc = self.docs[param];
                self.settled.insert((param, row), named.name.clone());
                let old = self.own_name((param, row)).to_owned();
                if named.name == old {
                    continue;
                }
                results.push(Generated {
                    doc: doc.id,
                    param: doc.name.clone(),
                    row: doc.row_uid(row),
                    id: self.id((param, row)),
                    old,
                    new: named.name,
                    source: named.source,
                    detail: named.detail,
                });
            }
        }
        Ok(results)
    }

    fn name(&self, row: RowAt) -> Option<Named> {
        // The other sources give the rows of a param with a rule poor names
        if self.options.param_rules {
            if let Some(named) = self.by_rule(row) {
                return named;
            }
        }
        let options = &self.options;
        let text = || {
            let name = self.row_text(row).filter(|_| options.row_text)?;
            Some(self.named(name, "", Source::RowText, self.words.get("PARAM_RowNameGen_Detail_Row_Text").to_owned()))
        };
        let incoming = || if options.incoming { self.by_incoming(row, None) } else { None };
        text().or_else(|| self.by_animation(row).filter(|_| options.animations)).or_else(|| {
            match options.prefer_incoming {
                true => incoming().or_else(|| self.by_outgoing(row)),
                false => self.by_outgoing(row).or_else(incoming),
            }
        })
    }

    fn by_outgoing(&self, row: RowAt) -> Option<Named> {
        let by = |is_on: bool, source, resolve: &dyn Fn(&Link<'a>) -> Option<(String, String)>| {
            let links = is_on.then(|| self.links(row.0))?;
            links.iter().find_map(|link| {
                let (name, detail) = resolve(link)?;
                Some(self.named(name, link.label, source, detail))
            })
        };
        by(self.options.text_refs, Source::TextRef, &|link| self.text_of(link, row))
            .or_else(|| by(self.options.param_refs, Source::ParamRef, &|link| self.row_of(link, row)))
            .or_else(|| by(self.options.aliases, Source::Alias, &|link| self.alias_of(link, row)))
    }

    /// `label` is what the name is from, for behind it.
    pub(super) fn named(&self, name: String, label: &str, source: Source, detail: String) -> Named {
        let is_labelled = self.options.source_label && !label.is_empty();
        let name = if is_labelled { format!("{name} ({label})") } else { name };
        Named { name: cut(name), source, detail }
    }

    pub(super) fn say(&self, key: &str, arguments: &[&dyn Argument]) -> String {
        self.words.format(key, arguments)
    }
}

/// Rows, fields and what they are called.
impl<'a> Generator<'a> {
    pub(super) fn param(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub(super) fn id(&self, (param, row): RowAt) -> i32 {
        self.docs[param].param().rows()[row].id
    }

    fn own_name(&self, (param, row): RowAt) -> &'a str {
        self.docs[param].param().rows()[row].name.as_deref().unwrap_or_default()
    }

    /// Of the row itself, or the one that it got.
    pub(super) fn name_of(&self, row: RowAt) -> Option<String> {
        clean(self.settled.get(&row).map_or_else(|| self.own_name(row), String::as_str))
    }

    /// Also by the text that belongs to the row.
    pub(super) fn any_name_of(&self, row: RowAt) -> Option<String> {
        self.name_of(row).or_else(|| self.row_text(row))
    }

    pub(super) fn number(&self, (param, row): RowAt, column: &sb_params::Column) -> Option<i32> {
        number(self.docs[param].param(), row, column)
    }

    fn holds(&self, condition: Option<&Condition>, (param, row): RowAt) -> bool {
        Condition::holds(condition, self.docs[param].param(), row)
    }

    pub(super) fn links(&self, param: usize) -> &[Link<'a>] {
        self.of_param[param].links.get_or_init(|| self.labels.links(self.docs[param], &self.by_name))
    }

    /// The text with the ID of the row, such as the name of a weapon.
    fn row_text(&self, (param, row): RowAt) -> Option<String> {
        let name = &self.docs[param].name;
        let texts = self.of_param[param].texts.get_or_init(|| RowTexts::of_param(self.project, name));
        texts.all(self.id((param, row))).find_map(clean)
    }

    /// The row that a value leads to, and what is behind its name when the value has an offset in its last digits.
    fn resolve(&self, link: &RowLink, value: i32) -> Option<(RowAt, String)> {
        let doc = self.docs[link.param];
        let meta = doc.param().applied_paramdef().and_then(|def| self.labels.assets.meta(&def.param_type));
        let find = |id| doc.rows_with_id(id).next().map(|row| (link.param, row));
        let mut id = value.wrapping_add(link.offset);
        if id == 0 && meta.is_some_and(|meta| meta.row0_dummy) {
            return None;
        }
        if let Some(row) = find(id) {
            return Some((row, String::new()));
        }
        let meta = meta.filter(|_| id > 0)?;
        let mut hint = String::new();
        if meta.fixed_offset != 0 {
            id = value.wrapping_add(meta.fixed_offset);
        }
        if meta.offset_size > 0 {
            id -= id % meta.offset_size;
            let rest = value % meta.offset_size;
            if rest != 0 {
                hint = format!(" +{rest}");
            }
        }
        Some((find(id)?, hint))
    }

    /// The name of what a field leads to, by any kind of link, and how it was found.
    pub(super) fn target_of(&self, link: &Link<'a>, row: RowAt) -> Option<(String, String)> {
        self.text_of(link, row).or_else(|| self.row_of(link, row)).or_else(|| self.alias_of(link, row))
    }

    fn row_of(&self, link: &Link<'a>, row: RowAt) -> Option<(String, String)> {
        let value = self.number(row, &link.column).filter(|value| *value > 0 && !link.rows.is_empty())?;
        link.rows.iter().filter(|to| self.holds(to.condition.as_ref(), row)).find_map(|to| {
            let (target, hint) = self.resolve(to, value).filter(|(target, _)| *target != row)?;
            let name = self.any_name_of(target)? + &hint;
            let param = &self.docs[to.param].name;
            let detail = self.say("PARAM_RowNameGen_Detail_Param_Ref", &[&link.label, param, &self.id(target)]);
            Some((name, detail))
        })
    }

    fn text_of(&self, link: &Link<'a>, row: RowAt) -> Option<(String, String)> {
        let value = self.number(row, &link.column).filter(|value| *value > 0)?;
        self.text_with(link, row, value)
    }

    pub(super) fn text_with(&self, link: &Link<'a>, row: RowAt, value: i32) -> Option<(String, String)> {
        let texts = link.texts.iter().filter(|(_, condition)| self.holds(condition.as_ref(), row));
        texts.map(|(to, _)| to).find_map(|to| {
            let name = clean(find_text(self.project, &to.fmg, value, to.offset)?.text()?)?;
            let id = value.wrapping_add(to.offset);
            Some((name, self.say("PARAM_RowNameGen_Detail_Text_Ref", &[&link.label, &to.fmg, &id])))
        })
    }

    fn alias_of(&self, link: &Link<'a>, row: RowAt) -> Option<(String, String)> {
        let (kind, condition) = link.alias.as_ref()?;
        let value = self.number(row, &link.column).filter(|value| *value > 0)?;
        if !self.holds(condition.as_ref(), row) {
            return None;
        }
        let name = clean(self.alias(*kind, &value.to_string())?)?;
        Some((name, self.say("PARAM_RowNameGen_Detail_Alias", &[&link.label, &kind.name(), &value])))
    }

    /// The alias of a number, or of another ID as it is written.
    pub(super) fn alias(&self, kind: AliasType, id: &str) -> Option<&'a str> {
        let at = ALIASES.iter().position(|other| *other == kind)?;
        let names = self.aliases[at].get_or_init(|| {
            let mut names = HashMap::new();
            for entry in self.model.aliases.list(kind) {
                // The IDs of characters have a letter that the fields don't
                let id = if kind == AliasType::Characters { entry.id.replace('c', "") } else { entry.id.clone() };
                // `0100` is 100
                let id = id.trim().parse::<i64>().map_or(id, |number| number.to_string());
                names.entry(id).or_insert(&*entry.name);
            }
            names
        });
        names.get(id).copied()
    }

    /// Fills `incoming` for the targets.
    fn find_incoming(&mut self, targets: &Targets, check: &dyn Fn() -> Result<()>) -> Result<()> {
        let mut wanted: Vec<Option<Vec<bool>>> = self.docs.iter().map(|_| None).collect();
        for (param, rows) in targets {
            let is_wanted = wanted[*param].insert(vec![false; self.docs[*param].rows().len()]);
            rows.iter().for_each(|row| is_wanted[*row] = true);
        }
        let mut incoming: HashMap<RowAt, Vec<Incoming<'a>>> = HashMap::new();
        for from in 0..self.docs.len() {
            check()?;
            let rows = self.docs[from].rows().len();
            for link in self.links(from) {
                for to in link.rows.iter().filter(|to| wanted[to.param].is_some()) {
                    for row in (0..rows).map(|row| (from, row)) {
                        let Some(value) = self.number(row, &link.column).filter(|value| *value > 0) else { continue };
                        if !self.holds(to.condition.as_ref(), row) {
                            continue;
                        }
                        let Some((target, _)) = self.resolve(to, value) else { continue };
                        if target != row && wanted[target.0].as_ref().is_some_and(|rows| rows[target.1]) {
                            incoming.entry(target).or_default().push(Incoming { row, label: link.label });
                        }
                    }
                }
            }
        }
        self.incoming = incoming;
        Ok(())
    }

    /// The name that most of the rows have which lead to this one. With `groups` of params, only those of the first group with
    /// a name count.
    pub(super) fn by_incoming(&self, row: RowAt, groups: Option<&[&[&str]]>) -> Option<Named> {
        let all = self.incoming.get(&row)?;
        let of = |group: Option<&[&str]>| {
            let is_in = |from: &&Incoming| group.is_none_or(|group| group.contains(&&*self.docs[from.row.0].name));
            let rows: Vec<_> = all.iter().filter(is_in).collect();
            let mut counts: HashMap<String, usize> = HashMap::new();
            let mut best: Option<(String, &Incoming)> = None;
            let mut most = 0;
            for from in &rows {
                let Some(name) = self.name_of(from.row) else { continue };
                let count = counts.entry(name.clone()).or_default();
                *count += 1;
                if *count > most {
                    most = *count;
                    best = Some((name, from));
                }
            }
            let (name, from) = best?;
            let param = &self.docs[from.row.0].name;
            let mut detail = self.say("PARAM_RowNameGen_Detail_Incoming", &[param, &self.id(from.row), &from.label]);
            if rows.len() > 1 {
                detail += " ";
                detail += &self.say("PARAM_RowNameGen_Detail_Incoming_Count", &[&rows.len()]);
            }
            Some(self.named(name, param, Source::Incoming, detail))
        };
        match groups {
            Some(groups) => groups.iter().find_map(|group| of(Some(group))),
            None => of(None),
        }
    }
}

/// Behaviors: the row of an NPC is a base with the variation of the character and the judge ID of an event.
impl Generator<'_> {
    /// The characters whose files the rows need.
    pub fn characters_for(&self, targets: &Targets) -> Vec<String> {
        let mut characters = IndexSet::new();
        for (param, rows) in targets.iter().filter(|_| self.options.animations) {
            match &*self.docs[*param].name {
                PLAYER_BEHAVIOR if self.has_time_act(PLAYER) => drop(characters.insert(PLAYER.to_owned())),
                NPC_BEHAVIOR => {
                    let variations = rows.iter().filter_map(|row| npc_behavior(self.id((*param, *row))));
                    let of = variations.filter_map(|(variation, _)| self.npc_variations().get(&variation));
                    characters.extend(of.flatten().cloned());
                }
                _ => {}
            }
        }
        characters.into_iter().collect()
    }

    pub(super) fn by_animation(&self, row: RowAt) -> Option<Named> {
        match &*self.docs[row.0].name {
            NPC_BEHAVIOR => self.by_npc_animation(self.id(row)),
            PLAYER_BEHAVIOR => self.by_player_animation(self.id(row)),
            _ => None,
        }
    }

    fn character(&self, name: &str) -> Option<&Character> {
        self.characters?.get(name).map(|character| &**character)
    }

    fn by_npc_animation(&self, id: i32) -> Option<Named> {
        if let Some((variation, judge)) = npc_behavior(id) {
            return self.npc_variations().get(&variation)?.iter().find_map(|name| {
                let character = self.character(name)?;
                let animations = character.of_variation.get(&judge)?;
                Some(self.animation(Some(self.character_name(name)), character, animations, judge))
            });
        }
        // Behaviors that any character can use as they are
        let names: IndexSet<_> = self.npc_variations().values().flatten().collect();
        let users = names.into_iter().filter_map(|name| {
            let character = self.character(name)?;
            Some((character, character.common.get(&id)?))
        });
        let users: Vec<_> = users.collect();
        let (character, animations) = users.first()?;
        // Of several characters only the state counts
        let prefix = (users.len() == 1).then(|| self.character_name(&character.name));
        Some(self.animation(prefix, character, animations, id))
    }

    fn by_player_animation(&self, id: i32) -> Option<Named> {
        let character = self.character(PLAYER)?;
        player_behaviors(self.model.descriptor.project_type, id).into_iter().find_map(|(variation, judge)| {
            let common = character.common.get(&judge).filter(|_| variation.is_none());
            let animations = common.or_else(|| character.of_variation.get(&judge))?;
            let weapon = variation.filter(|variation| *variation > 0).and_then(|variation| self.weapon_name(variation));
            Some(self.animation(weapon, character, animations, judge))
        })
    }

    /// `animations` has at least one.
    fn animation(&self, prefix: Option<String>, character: &Character, animations: &[i64], judge: i32) -> Named {
        let with_state = animations.iter().find(|animation| character.state(**animation).is_some());
        let animation = *with_state.unwrap_or(&animations[0]);
        let id = character.animation_name(animation);
        let label = match character.state(animation).and_then(clean) {
            None => id.clone(),
            Some(state) if self.options.animation_id => format!("{state} [{id}]"),
            Some(state) => state,
        };
        let name = match prefix {
            Some(prefix) => format!("{prefix} - {label}"),
            None => label,
        };
        let mut detail = self.say("PARAM_RowNameGen_Detail_Animation", &[&character.name, &id, &judge]);
        if animations.len() > 1 {
            detail += " ";
            detail += &self.say("PARAM_RowNameGen_Detail_Animation_Count", &[&animations.len()]);
        }
        self.named(name, "", Source::Animation, detail)
    }

    /// The characters with a time act that have a behavior variation, by it.
    fn npc_variations(&self) -> &ByVariation<String> {
        self.npc_variations.get_or_init(|| {
            let mut variations = ByVariation::<String>::new();
            self.each_variation("NpcParam", |variation, row| {
                let Some(character) = self.character_with_time_act(self.id(row)) else { return };
                let characters = variations.entry(variation).or_default();
                if !characters.contains(&character) {
                    characters.push(character);
                }
            });
            variations
        })
    }

    fn each_variation(&self, param: &str, mut act: impl FnMut(i32, RowAt)) {
        let Some(param) = self.param(param) else { return };
        let Some(column) = column(self.docs[param].param(), "behaviorVariationId") else { return };
        for row in (0..self.docs[param].rows().len()).map(|row| (param, row)) {
            if let Some(variation) = self.number(row, &column).filter(|variation| *variation > 0) {
                act(variation, row);
            }
        }
    }

    fn character_with_time_act(&self, npc: i32) -> Option<String> {
        characters_of_id(npc).find(|name| self.has_time_act(name))
    }

    pub(super) fn has_time_act(&self, name: &str) -> bool {
        let names = self.with_time_acts.get_or_init(|| {
            let files = self.model.locator.list(FileKind::TimeActs).iter();
            files
                .filter(|entry| entry.path.key().starts_with("/chr"))
                .map(|entry| to_lower_invariant(&entry.name))
                .collect()
        });
        names.contains(&to_lower_invariant(name))
    }

    /// The alias of `c1234`, or that name itself.
    pub(super) fn character_name(&self, character: &str) -> String {
        let number = character.trim_start_matches(['c', 'C']).parse::<i64>().ok();
        let alias = number.and_then(|number| self.alias(AliasType::Characters, &number.to_string()));
        alias.and_then(clean).unwrap_or_else(|| character.to_owned())
    }

    /// The first weapon with a name that has the variation. One in full hundreds is also that of the variations in them.
    fn weapon_name(&self, variation: i32) -> Option<String> {
        let param = self.param("EquipParamWeapon")?;
        let weapons = self.weapon_variations.get_or_init(|| {
            let mut weapons = ByVariation::<usize>::new();
            self.each_variation("EquipParamWeapon", |variation, (_, row)| {
                weapons.entry(variation).or_default().push(row);
            });
            weapons
        });
        let name = |rows: &Vec<usize>| rows.iter().find_map(|row| self.any_name_of((param, *row)));
        weapons.get(&variation).and_then(name).or_else(|| {
            let of_hundred =
                weapons.iter().filter(|(other, _)| variation % 100 == 0 && *other / 100 * 100 == variation);
            of_hundred.map(|(_, rows)| rows).find_map(name)
        })
    }
}

/// The character that the ID of a row of NpcParam begins with, and those that it could be a variant of.
pub(super) fn characters_of_id(id: i32) -> impl Iterator<Item = String> {
    let numbers =
        [10_000, 1000, 100].map(|scale| id / scale).into_iter().filter(|number| (1000..=9999).contains(number));
    numbers.flat_map(|number| [number, number / 10 * 10, number / 100 * 100]).map(|number| format!("c{number:04}"))
}

/// The variation and the judge ID in the ID of a row for NPCs. `None` for one that is used as it is.
fn npc_behavior(id: i32) -> Option<(i32, i32)> {
    let rest = id.checked_sub(NPC_BASE).filter(|rest| *rest >= 0)?;
    Some((rest / VARIATION_SCALE, rest % VARIATION_SCALE))
}

/// What a row for the player can be: the variation of a weapon with a judge ID, or the judge ID as it is.
fn player_behaviors(game: ProjectType, id: i32) -> Vec<(Option<i32>, i32)> {
    let mut found = Vec::new();
    if id >= PLAYER_BASE {
        let (category, rest) = (id / PLAYER_BASE, id % PLAYER_BASE);
        let (variation, judge) = (Some(rest / VARIATION_SCALE), rest % VARIATION_SCALE);
        // These keep a category in the thousands of the judge ID
        let has_categories = matches!(game, ProjectType::ER | ProjectType::NR);
        if category == 1 {
            found.push((variation, judge));
        }
        if has_categories && category <= 9 {
            found.push((variation, category * 1000 + judge));
        }
    }
    found.push((None, id));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ids_are_made_of() {
        assert_eq!(npc_behavior(234_510_300), Some((34_510, 300)));
        assert_eq!(npc_behavior(5000), None);
        let er = |id| player_behaviors(ProjectType::ER, id);
        assert_eq!(er(100_200_030), [(Some(200), 30), (Some(200), 1030), (None, 100_200_030)]);
        assert_eq!(er(300_200_030), [(Some(200), 3030), (None, 300_200_030)]);
        assert_eq!(player_behaviors(ProjectType::DS3, 300_200_030), [(None, 300_200_030)]);
        assert_eq!(player_behaviors(ProjectType::DS3, 100_200_030)[0], (Some(200), 30));
        assert_eq!(characters_of_id(34_510_065).collect::<Vec<_>>(), ["c3451", "c3450", "c3400"]);
        assert_eq!(characters_of_id(123_456).collect::<Vec<_>>(), ["c1234", "c1230", "c1200"]);
    }
}
