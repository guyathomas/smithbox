//! Names used as identities across files. Display text is never parsed back into a path or key.
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::behavior_core::{int, text, Behavior};
use crate::doc_model::{class_of, IndexRole, Place};

pub(super) const DATA: [&str; 2] = ["hkbBehaviorGraphData", "hkbBehaviorGraphStringData"];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Key {
    pub class: &'static str,
    pub name: Arc<str>,
    pub copy: usize,
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} {}", self.class, self.name)?;
        if self.copy > 0 {
            write!(f, " [{}]", self.copy + 1)?;
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub(super) struct Index {
    pub objects: Vec<Key>,
    pub named: HashMap<Place, Key>,
    pub places: HashMap<Key, Place>,
    names: HashMap<IndexRole, Vec<Name>>,
    pub events: HashMap<Arc<str>, usize>,
    pub vars: HashMap<Arc<str>, i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Name(pub Arc<str>, pub usize);

/// State names are local to a machine and can repeat. Resolve references with
/// the same ordinal as the corresponding entry in the machine's states list.
pub(super) fn state_key(file: Behavior, machine: &Place, id: i32) -> Option<Name> {
    let name = file.state_name(machine, id)?;
    let occurrence =
        file.state_names(machine).take_while(|(state, _)| *state != id).filter(|(_, other)| *other == name).count();
    Some(Name(name.into(), occurrence))
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)?;
        if self.1 > 0 {
            write!(f, " [{}]", self.1 + 1)?;
        }
        Ok(())
    }
}

impl Index {
    pub fn new(file: Behavior) -> Self {
        let mut me = Self::default();
        for role in [IndexRole::Event, IndexRole::Variable, IndexRole::CharacterProperty] {
            let mut counts = HashMap::<Arc<str>, usize>::new();
            let mut names = Vec::new();
            for (i, name) in file.names(role).unwrap_or_default().iter().enumerate() {
                let name = Arc::<str>::from(name);
                let count = counts.entry(name.clone()).or_default();
                if role == IndexRole::Variable && *count == 0 {
                    me.vars.insert(name.clone(), i as i32);
                }
                names.push(Name(name, *count));
                *count += 1;
            }
            me.names.insert(role, names);
            if role == IndexRole::Event {
                me.events = counts;
            }
        }
        let mut counts = HashMap::new();
        for place in file.symbols.objects() {
            let Some(record) = file.record(place) else { continue };
            let class = &*class_of(record.ty()).name;
            if DATA.contains(&class) {
                continue;
            }
            let Some(name) = record.str("name").ok().flatten() else { continue };
            let copy = counts.entry((class, name)).or_insert(0);
            let key = Key { class, name: name.into(), copy: *copy };
            *copy += 1;
            me.places.insert(key.clone(), place.clone());
            me.named.insert(place.clone(), key.clone());
            me.objects.push(key);
        }
        me
    }

    pub fn name(&self, role: IndexRole, i: i32) -> Option<&Name> {
        self.names.get(&role)?.get(usize::try_from(i).ok()?)
    }

    pub fn distinct(&self, role: IndexRole) -> impl Iterator<Item = &Arc<str>> {
        self.names[&role].iter().filter_map(|Name(name, n)| (*n == 0).then_some(name))
    }
}

/// An entry of a list that can be matched independently of position. The occurrence makes duplicate
/// keys distinct even when names contain punctuation such as | or ~2.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Entry(Tag, usize);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Tag {
    Named(&'static str, Arc<str>),
    Transition(Result<Name, i32>, Result<Name, i32>, Option<i32>, Option<i32>),
    Binding(Arc<str>, Option<i32>),
    Event(Result<Name, i32>),
    Child(&'static str, &'static str, Arc<str>),
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let event = |value: &Result<Name, i32>| match value {
            Ok(name) => name.to_string(),
            Err(n) if *n < 0 => "-".into(),
            Err(n) => format!("#{n}"),
        };
        match &self.0 {
            Tag::Named(class, name) => write!(f, "{class} {name}")?,
            Tag::Transition(to, ev, a, b) => {
                let to = to.as_ref().map(ToString::to_string).unwrap_or_else(|n| format!("#{n}"));
                write!(f, "→ {to} | {}", event(ev))?;
                for n in [a, b].into_iter().flatten() {
                    write!(f, " | {n}")?;
                }
            }
            Tag::Binding(path, bit) => {
                f.write_str(path)?;
                if let Some(n) = bit {
                    write!(f, " | {n}")?;
                }
            }
            Tag::Event(ev) => write!(f, "event {}", event(ev))?,
            Tag::Child(kind, class, name) => write!(f, "{kind} {class} {name}")?,
        }
        if self.1 > 0 {
            write!(f, " ~{}", self.1 + 1)?;
        }
        Ok(())
    }
}

fn tag(file: Behavior, list: &Place, i: usize, machine: Option<&Place>) -> Option<Tag> {
    let place = list.item(i).target(file.document)?;
    let record = file.record(&place)?;
    let class = file.class_name(&place);
    if let Some(name) = record.str("name").ok().flatten().filter(|_| !DATA.contains(&class)) {
        return Some(Tag::Named(class, name.into()));
    }
    let event = |field| {
        let i = int(record, field).unwrap_or(-1);
        let names = file.names(IndexRole::Event).unwrap_or_default();
        names.get(i).map(|name| Name(name.into(), names.occurrence_of(i))).ok_or(i)
    };
    if let (Some(to), Some(_)) = (int(record, "toStateId"), record.get("eventId")) {
        let state = machine.and_then(|m| state_key(file, m, to)).ok_or(to);
        Some(Tag::Transition(state, event("eventId"), int(record, "toNestedStateId"), int(record, "fromNestedStateId")))
    } else if record.get("memberPath").is_some() {
        Some(Tag::Binding(text(record, "memberPath").into(), int(record, "bitIndex")))
    } else if class == "hkbEventProperty" {
        Some(Tag::Event(event("id")))
    } else {
        let child = place.target_in(file.document, "generator")?;
        let name = file.record(&child)?.str("name").ok().flatten()?;
        Some(Tag::Child(class, file.class_name(&child), name.into()))
    }
}

pub(super) fn entries(file: Behavior, list: &Place, machine: Option<&Place>) -> Option<Vec<Entry>> {
    let mut seen = HashMap::new();
    (0..list.items(file.document)?.len())
        .map(|i| {
            let key = tag(file, list, i, machine)?;
            let count = seen.entry(key.clone()).or_insert(0);
            let entry = Entry(key, *count);
            *count += 1;
            Some(entry)
        })
        .collect()
}
