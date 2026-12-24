//! What a script calls machines and commands: `x3` for a sub-machine and `m<ID>` for any other, `GiveSpEffect` or `c1_49` for a
//! command. A name that two commands have is given to neither. The old name of a command is read as well.

use std::collections::{HashMap, HashSet};

use crate::esd_core::catalog::KindCatalog;
use crate::esd_core::expr_text::is_identifier;
use crate::esd_core::layout::{sub_machine, SUB_MACHINES, SUB_MACHINE_TOP};

const KEYWORDS: [&str; 12] =
    ["def", "state", "if", "elif", "else", "always", "goto", "stop", "pass", "return", "while", "exit"];

pub(super) fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

/// A bank and an ID.
type Key = (i32, i32);

/// The names of the commands of a kind of script.
#[derive(Debug, Default)]
pub struct CodeNames<'a> {
    pub(super) catalog: Option<&'a KindCatalog>,
    own: HashMap<&'a str, Key>,
    ambiguous: HashSet<&'a str>,
    old: HashMap<&'a str, Key>,
}

/// Why a name is no command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoCommand {
    /// Its number is out of range.
    BadNumber,
    Ambiguous,
    Unknown,
}

fn can_name(name: &str) -> bool {
    is_identifier(name) && !is_keyword(name) && !is_machine_name(name) && numbered(name).is_none()
}

impl<'a> CodeNames<'a> {
    pub fn new(catalog: Option<&'a KindCatalog>) -> Self {
        let mut names = Self { catalog, ..Self::default() };
        let commands = || catalog.into_iter().flat_map(|catalog| &catalog.commands);
        for (key, def) in commands() {
            let Some(name) = def.name.as_deref().filter(|name| can_name(name)) else { continue };
            if names.own.insert(name, *key).is_some() {
                names.ambiguous.insert(name);
            }
        }
        for name in &names.ambiguous {
            names.own.remove(name);
        }
        let mut of_several = HashSet::new();
        for (key, def) in commands() {
            for name in def.old_names.iter().map(String::as_str).filter(|name| can_name(name)) {
                let is_taken = names.own.contains_key(name) || names.ambiguous.contains(name);
                if !is_taken && *names.old.entry(name).or_insert(*key) != *key {
                    of_several.insert(name);
                }
            }
        }
        names.old.retain(|name, _| !of_several.contains(name));
        names
    }

    pub fn name(&self, bank: i32, id: i32) -> String {
        let key = (bank, id);
        let own = self.catalog.and_then(|catalog| catalog.command(bank, id)?.name.as_deref());
        match own.filter(|name| self.own.get(name) == Some(&key)) {
            Some(name) => name.to_owned(),
            None if id < 0 => format!("c{bank}_n{}", id.unsigned_abs()),
            None => format!("c{bank}_{id}"),
        }
    }

    /// The commands that have a name of their own, in the order of the catalogue.
    pub(super) fn named(&self) -> impl Iterator<Item = (&'a str, Key)> + '_ {
        let commands = self.catalog.into_iter().flat_map(|catalog| &catalog.commands);
        commands.filter_map(|(key, def)| {
            let name = def.name.as_deref()?;
            (self.own.get(name) == Some(key)).then_some((name, *key))
        })
    }

    pub fn find(&self, name: &str) -> Result<Key, NoCommand> {
        if let Some((bank, is_negative, id)) = numbered(name) {
            let id = id.parse().ok().and_then(|id: i64| i32::try_from(if is_negative { -id } else { id }).ok());
            return bank.parse().ok().zip(id).ok_or(NoCommand::BadNumber);
        }
        let of_name = self.own.get(name).or_else(|| self.old.get(name)).copied();
        let why = if self.ambiguous.contains(name) { NoCommand::Ambiguous } else { NoCommand::Unknown };
        of_name.ok_or(why)
    }
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `c<bank>_<ID>`, with an `n` before the ID of a negative one.
fn numbered(name: &str) -> Option<(&str, bool, &str)> {
    let (bank, id) = name.strip_prefix('c')?.split_once('_')?;
    let positive = id.strip_prefix('n');
    let number = positive.unwrap_or(id);
    (is_number(bank) && is_number(number)).then_some((bank, positive.is_some(), number))
}

pub fn machine_name(id: i64) -> String {
    match sub_machine(id) {
        Some(number) => format!("x{number}"),
        None if id < 0 => format!("m_n{}", id.unsigned_abs()),
        None => format!("m{id}"),
    }
}

/// The three ways to write a machine, each with its number.
fn machine_number(name: &str) -> Option<(&'static str, &str)> {
    let start = ["x", "m_n", "m"].into_iter().find(|start| name.starts_with(start))?;
    let number = &name[start.len()..];
    is_number(number).then_some((start, number))
}

fn is_machine_name(name: &str) -> bool {
    machine_number(name).is_some()
}

pub fn machine_id(name: &str) -> Option<i64> {
    let (start, number) = machine_number(name)?;
    let number: i64 = number.parse().ok()?;
    match start {
        "x" => (number < SUB_MACHINES).then(|| SUB_MACHINE_TOP - number),
        "m" => Some(number),
        _ => Some(-number),
    }
}
