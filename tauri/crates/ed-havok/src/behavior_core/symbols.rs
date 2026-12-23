use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_havok::{HavokDocument, ObjectId, Record};

use crate::doc_model::{carry, class_of, for_each_child, Edits, HavokDoc, Place};

/// The objects of a behavior file, and which of them lead to which (`HavokBehaviorSymbols.cs`).
///
/// Made for one structure of a document. Names and other values are read from the document each time, so that a change of one
/// needs no new symbols.
#[derive(Debug)]
pub struct Symbols {
    /// The `hkbBehaviorGraphStringData`: the names of events, variables, character properties and animations.
    pub string_data: Place,
    /// The `hkbBehaviorGraphData`: what kinds the variables are of, their bounds and their first values.
    pub graph_data: Option<Place>,
    /// Every `hkbVariableBindingSet`.
    pub binding_sets: Vec<Place>,
    /// Every `CustomManualSelectorGenerator`.
    pub selectors: Vec<Place>,
    /// Every `hkbClipGenerator`.
    pub clips: Vec<Place>,
    /// Everything that is an `hkbModifier`, lists of them included.
    pub modifiers: Vec<Place>,
    /// Every `hkbBehaviorGraph`: the roots of the outline.
    pub graphs: Vec<Place>,
    objects: Vec<Place>,
    /// Where each is in `objects`.
    numbers: HashMap<Place, u32>,
    /// For each of `objects`, those that lead to it.
    parents: Vec<Vec<u32>>,
}

impl Symbols {
    /// `None` when the file has no `hkbBehaviorGraphStringData`, so that it is no behavior file.
    pub fn new(document: &HavokDocument) -> Option<Self> {
        let root = Place::from(document.root);
        let mut symbols = Self {
            string_data: root.clone(),
            graph_data: None,
            binding_sets: Vec::new(),
            selectors: Vec::new(),
            clips: Vec::new(),
            modifiers: Vec::new(),
            graphs: Vec::new(),
            objects: Vec::new(),
            numbers: HashMap::new(),
            parents: Vec::new(),
        };
        let mut string_data = None;
        // With what leads there
        let mut stack: Vec<(Place, &Record, Option<u32>)> = vec![(root, document.root(), None)];
        let mut children = Vec::new();
        let mut seen: HashSet<ObjectId> = HashSet::new();
        while let Some((place, record, parent)) = stack.pop() {
            if let Some(number) = symbols.numbers.get(&place) {
                symbols.parents[*number as usize].extend(parent);
                continue;
            }
            let number = symbols.objects.len() as u32;
            symbols.numbers.insert(place.clone(), number);
            symbols.objects.push(place.clone());
            symbols.parents.push(parent.into_iter().collect());

            let ty = record.ty();
            match &*ty.identity {
                "hkbBehaviorGraphStringData" => drop(string_data.get_or_insert_with(|| place.clone())),
                "hkbBehaviorGraphData" => drop(symbols.graph_data.get_or_insert_with(|| place.clone())),
                "hkbVariableBindingSet" => symbols.binding_sets.push(place.clone()),
                "hkbBehaviorGraph" => symbols.graphs.push(place.clone()),
                "CustomManualSelectorGenerator" => symbols.selectors.push(place.clone()),
                "hkbClipGenerator" => symbols.clips.push(place.clone()),
                _ => {}
            }
            if is_modifier(record) {
                symbols.modifiers.push(place.clone());
            }

            for_each_child(document, &place, record, |place, record| children.push((place, record)));
            // An object that is there more than once counts where it is found first, which is the last one
            seen.clear();
            let start = stack.len();
            for (place, record) in children.drain(..).rev() {
                if place.as_object().is_none_or(|object| seen.insert(object)) {
                    stack.push((place, record, Some(number)));
                }
            }
            stack[start..].reverse();
        }
        symbols.string_data = string_data?;
        Some(symbols)
    }

    /// Those of an open file, if [`of`](Self::of) has made them already.
    pub(super) fn known(doc: &HavokDoc) -> Option<Option<Arc<Self>>> {
        doc.known_by_structure::<Option<Arc<Self>>>().map(|symbols| Option::clone(&symbols))
    }

    /// Those of an open file.
    pub fn of(doc: &HavokDoc) -> Option<Arc<Self>> {
        let symbols = doc.by_structure(|document| Self::new(document).map(Arc::new));
        Option::clone(&symbols)
    }

    /// Those from before an edit, with the places that they have after it. What the edit removes from a list isn't there any more, but
    /// an object that nothing leads to now still is, and one that it adds isn't yet. `None` when they all stay right.
    pub fn after(&self, edits: &Edits) -> Option<Self> {
        let moves = edits.moves();
        let moves_of = |place: &Place| moves.get(&place.object).filter(|_| place.as_object().is_none());
        let now = |place: &Place| match moves_of(place) {
            Some(moves) => carry(moves, place),
            None => Some(place.clone()),
        };
        let stays = |place: &Place| moves_of(place).is_none_or(|moves| carry(moves, place).as_ref() == Some(place));
        if moves.values().all(Vec::is_empty) || self.objects.iter().all(stays) {
            return None;
        }
        let list = |places: &[Place]| places.iter().filter_map(now).collect();
        let mut numbers = vec![None; self.objects.len()];
        let mut objects = Vec::with_capacity(self.objects.len());
        for (number, place) in self.objects.iter().enumerate() {
            if let Some(place) = now(place) {
                numbers[number] = Some(objects.len() as u32);
                objects.push(place);
            }
        }
        let parents = self.parents.iter().zip(&numbers).filter(|(_, number)| number.is_some());
        Some(Self {
            string_data: now(&self.string_data)?,
            graph_data: self.graph_data.as_ref().and_then(now),
            binding_sets: list(&self.binding_sets),
            selectors: list(&self.selectors),
            clips: list(&self.clips),
            modifiers: list(&self.modifiers),
            graphs: list(&self.graphs),
            numbers: objects.iter().cloned().zip(0..).collect(),
            parents: parents
                .map(|(parents, _)| parents.iter().filter_map(|parent| numbers[*parent as usize]).collect())
                .collect(),
            objects,
        })
    }

    /// Every object and record in the file, in the order that they are found.
    pub fn objects(&self) -> &[Place] {
        &self.objects
    }

    /// Whether the file has the object or record. One that was selected can have gone.
    pub fn contains(&self, object: &Place) -> bool {
        self.numbers.contains_key(object)
    }

    /// The objects and records that lead to one. None for the root, or for one that isn't in the file.
    pub fn parents(&self, object: &Place) -> impl ExactSizeIterator<Item = &Place> + Clone {
        let parents = self.numbers.get(object).map_or(&[][..], |number| &self.parents[*number as usize]);
        parents.iter().map(|number| &self.objects[*number as usize])
    }
}

/// A behavior file with its symbols. Most of `HavokBehaviorSymbols.cs` are questions about the two.
#[derive(Debug, Clone, Copy)]
pub struct Behavior<'a> {
    pub document: &'a HavokDocument,
    pub symbols: &'a Symbols,
}

impl<'a> Behavior<'a> {
    /// The symbols must be those of the document.
    pub fn new(document: &'a HavokDocument, symbols: &'a Symbols) -> Self {
        Self { document, symbols }
    }

    /// The object or record at a place of the file.
    pub fn record(&self, place: &Place) -> Option<&'a Record> {
        place.record(self.document)
    }

    /// The class that C# gives an object: `StateInfo`. Nothing for one that isn't there.
    pub fn class_name(&self, place: &Place) -> &'static str {
        self.record(place).map_or("", |record| &class_of(record.ty()).name)
    }

    /// What a field of an object has as a text. Nothing when the object has none.
    pub fn text(&self, place: &Place, field: &str) -> &'a str {
        self.record(place).map_or("", |record| text(record, field))
    }

    /// What a field of an object has as a number, or -1.
    pub fn int(&self, place: &Place, field: &str) -> i32 {
        self.record(place).map_or(-1, |record| int(record, field).unwrap_or(-1))
    }

    /// A short name for an object: its own with its class, or only its class.
    pub fn label(&self, place: &Place) -> String {
        self.record(place).map_or_else(|| "null".to_owned(), label)
    }
}

/// A field as a text. Nothing when it is null or there is no such field.
pub fn text<'a>(record: &'a Record, field: &str) -> &'a str {
    record.str(field).ok().flatten().unwrap_or_default()
}

/// A field as a number. `None` when there is no such field, or when it doesn't fit.
pub fn int(record: &Record, field: &str) -> Option<i32> {
    match record.int(field) {
        Ok(value) => Some(value),
        // C# converts these too
        Err(_) => record.bool(field).ok().map(i32::from),
    }
}

/// A short name for an object: its own with its class, or only its class.
pub fn label(record: &Record) -> String {
    let class = &class_of(record.ty()).name;
    match text(record, "name") {
        "" => class.to_string(),
        name => format!("{name} ({class})"),
    }
}

pub fn is_modifier(record: &Record) -> bool {
    record.ty().is_a("hkbModifier")
}

pub fn is_state_machine(record: &Record) -> bool {
    &*record.ty().identity == "hkbStateMachine"
}

/// Whether it is a state of a state machine. Its class is written differently in each version of Havok.
pub fn is_state(record: &Record) -> bool {
    matches!(&*class_of(record.ty()).name, "StateInfo" | "hkbStateMachineStateInfo")
}
