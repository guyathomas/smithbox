//! Infusions from the infused rows that a param has (`WeaponGeneratorCore.cs`, `Learn`).
//!
//! Each distance between the IDs of a weapon and of enough infused ones is an infusion. For each field the pairs of rows are
//! compared, and the simplest rule that gives enough of the infused values is kept.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use indexmap::IndexMap;
use sb_params::{format_f64, Column, DefType, Param};

use super::rules::{index_by_id, number, source_rows, INFUSION, NAME};
use super::store::{Group, Infusion, Rule, RuleOp, Settings};

/// So many IDs belong to a weapon: 10000 in Dark Souls III and Elden Ring, 1000 in Dark Souls.
const BLOCKS: [i32; 2] = [10000, 1000];
/// In the games it goes up by as much as the ID of the infusion.
const REINFORCE: &str = "reinforceTypeId";

// Shares of the pairs of rows
/// A field that is the same in so many isn't changed by the infusion.
const SAME: f64 = 0.9;
/// A rule has to be right for so many.
const RULE: f64 = 0.6;
/// The same for damage and scaling, which the games set for each weapon.
const STAT_RULE: f64 = 0.3;
/// And for so many more than no rule at all.
const BETTER_THAN_NONE: f64 = 0.1;
/// Values by group have to be right for so many more than one for all.
const BETTER_BY_GROUP: f64 = 0.05;
/// An infusion has at least this share of the weapons of the most frequent one.
const OFFSET: f64 = 0.25;
/// A pattern has to fit so many of the names.
const NAMES: f64 = 0.3;
/// A decimal field has whole numbers when so many are. Some scaling values in Dark Souls are 21.6 among whole ones.
const WHOLE: f64 = 0.9;

/// A field with more values than this doesn't divide the weapons into kinds.
const MOST_GROUPS: usize = 100;

/// What was found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Learned {
    pub id_block: i32,
    pub infusions: Vec<Infusion>,
    /// How many weapons have an infusion.
    pub bases: usize,
    /// Distances that too few weapons have.
    pub ignored: Vec<i32>,
}

/// The indexes of a weapon and of the same one infused.
#[derive(Debug, Clone, Copy)]
struct Pair {
    source: usize,
    target: usize,
}

/// A number as a key: 0 is also -0, and NaN is itself.
fn key(value: f64) -> u64 {
    if value.is_nan() { f64::NAN } else { value + 0.0 }.to_bits()
}

/// The first of those that are there most often.
fn most_common(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut counts: IndexMap<u64, (f64, usize)> = IndexMap::new();
    values.for_each(|value| counts.entry(key(value)).or_insert((value, 0)).1 += 1);
    first_most(counts.into_values())
}

fn first_most<T>(counts: impl Iterator<Item = (T, usize)>) -> Option<T> {
    counts.min_by_key(|(_, count)| Reverse(*count)).map(|(value, _)| value)
}

/// `Math.Round` with four decimals.
fn round4(value: f64) -> f64 {
    match value.abs() < 1e16 {
        true => (value * 1e4).round_ties_even() / 1e4,
        false => value,
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or_default()
}

fn is_decimal(column: &Column) -> bool {
    matches!(column.display_type(), DefType::F32 | DefType::Angle32 | DefType::F64)
}

fn is_number(column: &Column) -> bool {
    !matches!(column.display_type(), DefType::Dummy8 | DefType::FixStr | DefType::FixStrW)
}

fn is_same(a: &Column, b: &Column) -> bool {
    a.field_index() == b.field_index()
}

/// The value of a field that [`is_number`].
fn read(param: &Param, row: usize, column: &Column) -> f64 {
    param.value(row, column).ok().and_then(|value| number(&value)).unwrap_or_default()
}

/// Learns with the settings: their fields, and the size of the blocks if the param doesn't tell it. `title` gives the text for
/// the ID of a row; without texts to learn from it is `None`.
pub fn learn(param: &Param, settings: &Settings, title: Option<&dyn Fn(i32) -> Option<String>>) -> Learned {
    let by_id = index_by_id(param);
    let id_block = id_block(param, &by_id, settings.id_block);
    let mut learned = Learned { id_block, ..Learned::default() };

    // Those of the weapons tell what is an infusion, and with their upgrades what its rules are
    let mut pairs: BTreeMap<i32, (Vec<Pair>, Vec<Pair>)> = BTreeMap::new();
    let mut bases = HashSet::new();
    for (base, row) in param.rows().iter().enumerate() {
        if row.id % id_block != 0 || by_id[&row.id] != base {
            continue;
        }
        let sources = source_rows(param, &by_id, base, true);
        for offset in (100..id_block).step_by(100) {
            let infused = |source: usize| {
                let target = by_id.get(&param.rows()[source].id.checked_add(offset)?);
                target.map(|target| Pair { source, target: *target })
            };
            let Some(pair) = infused(base) else { continue };
            bases.insert(row.id);
            let (of_bases, all) = pairs.entry(offset).or_default();
            of_bases.push(pair);
            all.extend(sources.iter().filter_map(|source| infused(*source)));
        }
    }
    learned.bases = bases.len();

    let most = pairs.values().map(|(of_bases, _)| of_bases.len()).max().unwrap_or_default();
    let learner = Learner {
        param,
        title,
        stats: match_fields(param, &settings.stat_fields),
        with_stats: settings.learn_stats,
        groups: listed_fields(param, &settings.group_fields),
    };
    for (offset, (of_bases, all)) in pairs {
        match (of_bases.len() as f64) < most as f64 * OFFSET {
            true => learned.ignored.push(offset),
            false => learned.infusions.push(learner.infusion(offset, &of_bases, &all)),
        }
    }
    learned
}

/// The larger block if there are infusions that the smaller one has no room for. In Elden Ring those for blood come 100 after
/// those for poison, so with blocks of 1000 poison would look like a weapon that has infusions itself.
fn id_block(param: &Param, by_id: &HashMap<i32, usize>, fallback: i32) -> i32 {
    let [large, small] = BLOCKS;
    let Some(column) = param.column(REINFORCE).filter(|column| is_number(column)) else {
        return if fallback > 0 { fallback } else { large };
    };
    let mut matches: HashMap<i32, usize> = HashMap::new();
    let whole = |row: usize| read(param, row, column).round_ties_even();
    for (base, row) in param.rows().iter().enumerate() {
        if row.id % large != 0 || by_id[&row.id] != base {
            continue;
        }
        for offset in (100..large).step_by(100) {
            let target = row.id.checked_add(offset).and_then(|id| by_id.get(&id));
            if target.is_some_and(|target| whole(*target) - whole(base) == f64::from(offset)) {
                *matches.entry(offset).or_default() += 1;
            }
        }
    }
    let most = |least: i32| matches.iter().filter(|(offset, _)| **offset >= least).map(|(_, count)| *count).max();
    match (most(0), most(small)) {
        (Some(all), Some(beyond)) if beyond as f64 >= all as f64 * OFFSET => large,
        _ => small,
    }
}

/// The numbers whose names match the patterns, each with the place of its pattern. Those of one pattern can be added up.
pub fn match_fields<'a>(param: &'a Param, patterns: &str) -> Vec<(&'a Column, usize)> {
    let (mut wanted, mut unwanted) = (Vec::new(), Vec::new());
    for pattern in patterns.split(',').map(str::trim) {
        let (list, pattern) = match pattern.strip_prefix('!') {
            Some(pattern) => (&mut unwanted, pattern.trim()),
            None => (&mut wanted, pattern),
        };
        if !pattern.is_empty() {
            list.push(pattern);
        }
    }
    if param.rows().is_empty() {
        return Vec::new();
    }
    let family = |column: &'a Column| {
        let name = &param.field(column)?.internal_name;
        let is_left_out = !is_number(column) || unwanted.iter().any(|pattern| is_like(name, pattern));
        let family = wanted.iter().position(|pattern| is_like(name, pattern)).filter(|_| !is_left_out)?;
        Some((column, family))
    };
    param.columns().iter().filter_map(family).collect()
}

/// `*` in the pattern is any text.
fn is_like(name: &str, pattern: &str) -> bool {
    let Some((first, rest)) = pattern.split_once('*') else { return name == pattern };
    let Some(mut name) = name.strip_prefix(first) else { return false };
    let mut parts: Vec<_> = rest.split('*').collect();
    let last = parts.pop().unwrap_or_default();
    for part in parts {
        let Some(at) = name.find(part) else { return false };
        name = &name[at + part.len()..];
    }
    name.ends_with(last)
}

/// The numbers that are listed.
fn listed_fields<'a>(param: &'a Param, fields: &str) -> Vec<&'a Column> {
    let names = fields.split(',').map(str::trim).filter(|name| !name.is_empty() && !param.rows().is_empty());
    let is_usable =
        |column: &&Column| is_number(column) || column.display_type() == DefType::Dummy8 && column.is_bit_field();
    names.filter_map(|name| param.column(name)).filter(is_usable).collect()
}

/// The pattern with `{name}` that makes most of the second names out of the first ones, if it makes enough of them.
fn learn_template(names: impl Iterator<Item = (Option<String>, Option<String>)>) -> Option<String> {
    let mut counts: IndexMap<String, usize> = IndexMap::new();
    let mut named = 0;
    for (source, target) in names {
        let (source, target) = (source.unwrap_or_default(), target.unwrap_or_default());
        let (source, target) = (source.trim(), target.trim());
        if source.is_empty() || target.is_empty() {
            continue;
        }
        named += 1;
        let before = target.strip_suffix(source).map(|before| format!("{before}{NAME}"));
        let template = before.or_else(|| target.strip_prefix(source).map(|after| format!("{NAME}{after}")));
        if let Some(template) = template.filter(|_| source != target) {
            *counts.entry(template).or_default() += 1;
        }
    }
    let count = counts.values().copied().max().unwrap_or_default();
    first_most(counts.into_iter()).filter(|_| count as f64 >= f64::from(named) * NAMES)
}

/// What the pattern adds to a name, without brackets: `Crystal` for `{name} [Crystal]`.
fn label(template: &str) -> String {
    let text = template.replace(NAME, "");
    text.trim().trim_matches(['[', ']', '(', ')', '<', '>']).trim().to_owned()
}

/// With `{infusion}` in place of the name of the infusion, so that another name for it is also in the new rows.
fn with_token(template: &str, infusion: &str) -> String {
    if infusion.is_empty() || infusion.starts_with('+') {
        return template.to_owned();
    }
    // Not within `{name}`
    let mut parts: Vec<_> = template.split(NAME).map(str::to_owned).collect();
    if let Some(part) = parts.iter_mut().find(|part| part.contains(infusion)) {
        *part = part.replacen(infusion, INFUSION, 1);
    }
    parts.join(NAME)
}

struct Learner<'a> {
    param: &'a Param,
    title: Option<&'a dyn Fn(i32) -> Option<String>>,
    stats: Vec<(&'a Column, usize)>,
    /// Without them the stats only get the rules that need no factor.
    with_stats: bool,
    groups: Vec<&'a Column>,
}

/// The value for each group, with that of the group itself.
type GroupValues = IndexMap<u64, (f64, f64)>;

/// A rule that may be the one for a field.
struct Candidate<'a> {
    op: RuleOp,
    value: f64,
    sources: Vec<&'a Column>,
    group: Option<(&'a Column, GroupValues)>,
    hits: usize,
}

impl<'a> Learner<'a> {
    fn infusion(&self, offset: i32, of_bases: &[Pair], pairs: &[Pair]) -> Infusion {
        let param = self.param;
        let learn_names = |name: &dyn Fn(usize) -> Option<String>| {
            learn_template(of_bases.iter().map(|pair| (name(pair.source), name(pair.target))))
        };
        let row_name = learn_names(&|row| param.rows()[row].name.clone());
        let title = self.title.and_then(|title| learn_names(&|row| title(param.rows()[row].id)));
        // Players see the title
        let mut labels = [&title, &row_name].into_iter().flatten().map(|template| label(template));
        let name = labels.find(|label| !label.is_empty()).unwrap_or_else(|| format!("+{offset}"));
        let title = title.as_deref().or(row_name.as_deref()).unwrap_or(NAME);

        let is_stat = |column: &&Column| self.stats.iter().any(|(stat, _)| is_same(stat, column));
        let numbers = param.columns().iter().filter(|column| is_number(column));
        let (stats, others): (Vec<_>, Vec<_>) = numbers.partition(is_stat);
        let mut rules = self.rules(pairs, &others, &[], &self.groups, RULE);
        rules.extend(match self.with_stats {
            true => self.rules(pairs, &stats, &self.stats, &self.groups, STAT_RULE),
            false => self.rules(pairs, &stats, &[], &[], RULE),
        });
        Infusion {
            offset,
            row_name: with_token(row_name.as_deref().unwrap_or(NAME), &name),
            title: with_token(title, &name),
            name,
            rules,
            ..Infusion::default()
        }
    }

    /// The best rule for each field that the infusion changes: a value, or a difference, or a value by group. With `stats` also
    /// the value times a factor, and that of another stat or the sum of those of its pattern. A value or difference has to give
    /// the very number, as it is as often an ID; a factor one within 1, or 1%.
    fn rules(
        &self,
        pairs: &[Pair],
        fields: &[&'a Column],
        stats: &[(&'a Column, usize)],
        groups: &[&'a Column],
        least: f64,
    ) -> Vec<Rule> {
        let count = pairs.len() as f64;
        let of_sources =
            |column: &Column| -> Vec<f64> { pairs.iter().map(|pair| read(self.param, pair.source, column)).collect() };
        let is_kind = |(_, values): &(&Column, Vec<f64>)| {
            let distinct = values.iter().map(|value| key(*value)).collect::<HashSet<_>>().len();
            (2..=MOST_GROUPS).contains(&distinct)
        };
        let groups: Vec<_> = groups.iter().map(|column| (*column, of_sources(column))).filter(is_kind).collect();
        let stat_values: Vec<_> = stats.iter().map(|(column, _)| of_sources(column)).collect();

        let mut rules = Vec::new();
        for &field in fields {
            let old = of_sources(field);
            let new: Vec<_> = pairs.iter().map(|pair| read(self.param, pair.target, field)).collect();
            let same = old.iter().zip(&new).filter(|(old, new)| old == new).count() as f64;
            if pairs.is_empty() || same >= count * SAME {
                continue;
            }
            let wholes = new.iter().filter(|value| **value == value.round_ties_even()).count() as f64;
            let has_wholes = is_decimal(field) && wholes >= count * WHOLE;
            let values = Values { old: &old, new: &new, groups: &groups, is_whole: has_wholes || !is_decimal(field) };
            let mut best = Best::default();
            values.constants(&mut best);
            for model in models(field, stats, &stat_values) {
                values.factors(&model, &mut best);
            }
            let Some(best) = best.choose(count) else { continue };
            let hits = best.hits as f64;
            if hits < count * least || hits < same + count * BETTER_THAN_NONE {
                continue;
            }
            // A value and a difference are whole by themselves
            let round = has_wholes && matches!(best.op, RuleOp::Multiply | RuleOp::ScaleFrom);
            rules.push(Rule { round, ..self.rule(field, best, count) });
        }
        rules
    }

    fn rule(&self, field: &Column, from: Candidate, count: f64) -> Rule {
        let name = |column: &Column| self.param.field(column).map_or_else(String::new, |f| f.internal_name.clone());
        let mut rule = Rule {
            field: name(field),
            op: from.op,
            value: format_f64(from.value),
            accuracy: Some(from.hits as f64 / count),
            ..Rule::default()
        };
        if from.op == RuleOp::ScaleFrom {
            rule.sources = from.sources.iter().map(|column| name(column)).collect::<Vec<_>>().join(" + ");
        }
        if let Some((column, values)) = from.group {
            let mut values: Vec<_> = values.into_values().collect();
            values.sort_by(|(a, _), (b, _)| a.total_cmp(b));
            rule.group_field = name(column);
            let group = |(key, value)| Group::new(0, format_f64(key), format_f64(value));
            rule.groups = values.into_iter().map(group).collect();
        }
        rule
    }
}

/// The best candidates so far. Of equally good ones it is the first.
#[derive(Default)]
struct Best<'a> {
    plain: Option<Candidate<'a>>,
    grouped: Option<Candidate<'a>>,
}

impl<'a> Best<'a> {
    fn consider(&mut self, new: Candidate<'a>) {
        let best = if new.group.is_some() { &mut self.grouped } else { &mut self.plain };
        if best.as_ref().is_none_or(|best| new.hits > best.hits) {
            *best = Some(new);
        }
    }

    fn choose(self, count: f64) -> Option<Candidate<'a>> {
        let Some(plain) = self.plain else { return self.grouped };
        let least = plain.hits as f64 + count * BETTER_BY_GROUP;
        Some(self.grouped.filter(|grouped| grouped.hits as f64 >= least).unwrap_or(plain))
    }
}

/// What a factor is for: the field itself, another stat, or the sum of those that belong together.
struct Model<'a> {
    sources: Vec<&'a Column>,
    is_self: bool,
    /// For each pair.
    sums: Vec<f64>,
}

fn models<'a>(field: &'a Column, stats: &[(&'a Column, usize)], values: &[Vec<f64>]) -> Vec<Model<'a>> {
    let Some(own) = stats.iter().position(|(column, _)| is_same(column, field)) else { return Vec::new() };
    let one = |at: usize| Model { sources: vec![stats[at].0], is_self: at == own, sums: values[at].clone() };
    let others = (0..stats.len()).filter(|at| *at != own);
    let mut models: Vec<_> = std::iter::once(own).chain(others).map(one).collect();
    let family: Vec<_> = (0..stats.len()).filter(|at| stats[*at].1 == stats[own].1).collect();
    if family.len() > 1 {
        let sum = |pair: usize| family.iter().map(|at| values[*at][pair]).fold(0.0, |sum, value| sum + value);
        let sums = (0..values[own].len()).map(sum).collect();
        models.push(Model { sources: family.iter().map(|at| stats[*at].0).collect(), is_self: false, sums });
    }
    models
}

fn is_exact(value: f64, new: f64) -> bool {
    (value - new).abs() <= 1e-4
}

fn is_near(value: f64, new: f64) -> bool {
    (value - new).abs() <= (new.abs() * 0.01).max(1.0)
}

/// What a field is in each pair of rows.
struct Values<'v, 'a> {
    old: &'v [f64],
    new: &'v [f64],
    /// The fields to group by, with their values.
    groups: &'v [(&'a Column, Vec<f64>)],
    is_whole: bool,
}

impl<'a> Values<'_, 'a> {
    fn hits(&self, is_hit: impl Fn(f64, f64) -> bool, value: impl Fn(usize) -> f64) -> usize {
        self.new.iter().enumerate().filter(|(at, new)| is_hit(value(*at), **new)).count()
    }

    /// One value, one difference, and a value for each group.
    fn constants(&self, best: &mut Best<'a>) {
        let candidate = |op, value, group, hits| Candidate { op, value, sources: Vec::new(), group, hits };
        let Some(set) = most_common(self.new.iter().copied()) else { return };
        best.consider(candidate(RuleOp::Set, set, None, self.hits(is_exact, |_| set)));
        let differences = self.old.iter().zip(self.new).map(|(old, new)| round4(new - old));
        if let Some(add) = most_common(differences).filter(|add| *add != 0.0) {
            let added = |at: usize| if self.old[at] == -1.0 { -1.0 } else { self.old[at] + add };
            best.consider(candidate(RuleOp::Add, add, None, self.hits(is_exact, added)));
        }
        for (column, keys) in self.groups {
            let value = |places: &[usize]| most_common(places.iter().map(|at| self.new[*at])).unwrap_or(set);
            let values = by_group(0..self.new.len(), keys, value);
            let hits = self.hits(is_exact, |at| values[&key(keys[at])].1);
            best.consider(candidate(RuleOp::Set, set, Some((*column, values)), hits));
        }
    }

    /// A factor for all, and one for each group.
    fn factors(&self, model: &Model<'a>, best: &mut Best<'a>) {
        let Model { sources, is_self, sums } = model;
        let places: Vec<_> = (0..self.new.len()).filter(|at| sums[*at] > 0.0).collect();
        if (places.len() as f64) < self.new.len() as f64 * STAT_RULE {
            return;
        }
        let factor_of = |places: &[usize]| round4(median(places.iter().map(|at| self.new[*at] / sums[*at]).collect()));
        let value = |at: usize, factor: f64| match *is_self && self.old[at] == -1.0 {
            // As `Multiply` leaves it
            true => -1.0,
            false if self.is_whole => (sums[at] * factor).round(),
            false => sums[at] * factor,
        };
        let op = if *is_self { RuleOp::Multiply } else { RuleOp::ScaleFrom };
        let factor = factor_of(&places);
        let candidate = |group, hits| Candidate { op, value: factor, sources: sources.clone(), group, hits };
        best.consider(candidate(None, self.hits(is_near, |at| value(at, factor))));
        for (column, keys) in self.groups {
            let values = by_group(places.iter().copied(), keys, factor_of);
            let of = |at: usize| values.get(&key(keys[at])).map_or(factor, |(_, factor)| *factor);
            let hits = self.hits(is_near, |at| value(at, of(at)));
            best.consider(candidate(Some((*column, values)), hits));
        }
    }
}

/// What `value` gives for the places of the pairs in each group.
fn by_group(places: impl Iterator<Item = usize>, keys: &[f64], value: impl Fn(&[usize]) -> f64) -> GroupValues {
    let mut groups: IndexMap<u64, Vec<usize>> = IndexMap::new();
    places.for_each(|at| groups.entry(key(keys[at])).or_default().push(at));
    groups.into_iter().map(|(id, places)| (id, (keys[places[0]], value(&places)))).collect()
}
