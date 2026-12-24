use std::collections::{HashMap, HashSet};

use sb_havok::{HavokDocument, Record};

use super::classes::class_of;
use super::place::Place;
use super::walk::{for_children, Order, Walk, Wanted};

/// What an outline shows, besides the root: the objects that a Havok file stores on their own.
const NODE: &str = "hkReferencedObject";

/// How many records deep the nodes below a node are looked for. A named variant and its object is one.
const MAX_DEPTH: usize = 4;

/// Any Havok file as a tree of its objects (`HavokFileOutline.cs`): the root, then every `hkReferencedObject` below it, with the
/// records between them left out. Made for one state of a document: [`HavokDoc::structure`](super::HavokDoc::structure) says
/// when it has to be made again.
#[derive(Debug)]
pub struct Outline {
    root: Place,
    nodes: HashSet<Place>,
    /// The names that the root's variants give their objects.
    variants: HashMap<Place, Box<str>>,
}

impl Outline {
    pub fn new(document: &HavokDocument) -> Self {
        let root = Place::from(document.root);
        let mut outline = Self { nodes: HashSet::from([root.clone()]), root, variants: HashMap::new() };
        let walk = Walk::new(document, document.root, Order::Backwards).only(NODE).without_nested_lists();
        for (place, record) in walk {
            if is_variant(record) {
                let target = place.target_in(document, "variant");
                if let (Some(target), Ok(Some(name))) = (target, record.str("name")) {
                    if !name.is_empty() {
                        outline.variants.entry(target).or_insert_with(|| name.into());
                    }
                }
            }
            if record.ty().is_a(NODE) {
                outline.nodes.insert(place);
            }
        }
        outline
    }

    pub fn root(&self) -> &Place {
        &self.root
    }

    /// Whether the file has this node. One that was selected can have gone.
    pub fn contains(&self, node: &Place) -> bool {
        self.nodes.contains(node)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Never: the root is always there.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The nodes right below a node.
    pub fn children(&self, document: &HavokDocument, node: &Place) -> Vec<Place> {
        let mut search = Search { outline: self, document, wanted: Some(Wanted::new(NODE)), found: Vec::new() };
        let mut seen = HashSet::from([node.clone()]);
        if let Some(record) = node.record(document) {
            search.collect(node, record, 0, &mut seen);
        }
        search.found
    }

    /// The name of a node: its own, or the one that the root gives it, or its class.
    pub fn label(&self, document: &HavokDocument, node: &Place) -> String {
        let record = node.record(document);
        let name = record.and_then(|record| record.str("name").ok().flatten()).filter(|name| !name.is_empty());
        let name = name.or_else(|| self.variants.get(node).map(|name| &**name));
        name.map_or_else(
            || record.map_or_else(String::new, |record| class_of(record.ty()).name.to_string()),
            str::to_owned,
        )
    }
}

/// Whether the record is one of the root's, that gives an object a name.
fn is_variant(record: &Record) -> bool {
    &*class_of(record.ty()).name == "NamedVariant"
}

struct Search<'a> {
    outline: &'a Outline,
    document: &'a HavokDocument,
    wanted: Option<Wanted<'static>>,
    found: Vec<Place>,
}

impl<'a> Search<'a> {
    fn collect(&mut self, place: &Place, record: &'a Record, depth: usize, seen: &mut HashSet<Place>) {
        let mut children = Vec::new();
        let links = &class_of(record.ty()).links;
        for_children(self.document, place, record, links, false, &mut self.wanted, &mut |place, record| {
            children.push((place, record));
        });
        for (place, record) in children {
            if !seen.insert(place.clone()) {
                continue;
            }
            if self.outline.contains(&place) {
                self.found.push(place);
            } else if depth < MAX_DEPTH {
                self.collect(&place, record, depth + 1, seen);
            }
        }
    }
}
