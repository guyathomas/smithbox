use super::*;
use ed_havok::behavior_core::Behavior;
use std::collections::{HashMap, HashSet, VecDeque};

pub(in super::super) struct Node {
    pub key: String,
    pub name: Option<String>,
    pub class: &'static str,
    pub place: Place,
}

pub(in super::super) struct References {
    pub all: Vec<Node>,
    lookup: HashMap<Place, usize>,
    behavior: bool,
}

fn class(data: &HavokDocument, place: &Place) -> &'static str {
    place.record(data).map_or("", |r| class_of(r.ty()).name.as_ref())
}

impl References {
    pub fn outline(data: &HavokDocument, outline: &Outline) -> Self {
        let root = outline.root().clone();
        let mut seen = HashSet::from([root.clone()]);
        let mut queue = VecDeque::from([root]);
        let mut nodes = Vec::with_capacity(outline.len());
        while let Some(place) = queue.pop_front() {
            let class = class(data, &place);
            let label = outline.label(data, &place);
            let name = (!label.trim().is_empty() && label != class).then_some(label);
            for child in outline.children(data, &place) {
                if seen.insert(child.clone()) {
                    queue.push_back(child)
                }
            }
            nodes.push(Node { key: String::new(), class, name, place });
        }
        Self::new(nodes, false)
    }

    pub fn behavior(graph: Behavior<'_>) -> Self {
        let nodes = graph
            .symbols
            .objects()
            .iter()
            .map(|place| {
                let text = graph.text(place, "name");
                let name = (!text.trim().is_empty()).then(|| text.to_owned());
                Node { key: String::new(), name, class: graph.class_name(place), place: place.clone() }
            })
            .collect();
        Self::new(nodes, true)
    }

    fn new(mut all: Vec<Node>, behavior: bool) -> Self {
        // A name gets a class prefix only if several classes use that
        // exact name. Unnamed records always carry their zero-based ordinal.
        let mut names = HashMap::<String, HashSet<&str>>::new();
        for node in &all {
            if let Some(name) = &node.name {
                names.entry(name.clone()).or_default().insert(node.class);
            }
        }
        let mut seen = HashMap::<String, usize>::new();
        let mut lookup = HashMap::new();
        let mut used = HashSet::new();
        for (i, node) in all.iter_mut().enumerate() {
            let base = match &node.name {
                None => node.class.to_owned(),
                Some(name) if names[name].len() > 1 => format!("{}:{}", node.class, name.trim()),
                Some(name) => name.trim().to_owned(),
            };
            let count = seen.entry(base.clone()).or_default();
            // A literal name such as foo#1 may already be the ordinal
            // assigned to another node. Never emit an ambiguous key.
            loop {
                let key = if node.name.is_none() || *count > 0 { format!("{base}#{count}") } else { base.clone() };
                *count += 1;
                if used.insert(key.clone()) {
                    node.key = key;
                    break;
                }
            }
            lookup.insert(node.place.clone(), i);
        }
        Self { all, lookup, behavior }
    }

    pub fn key(&self, place: &Place) -> Option<&str> {
        Some(self.all[*self.lookup.get(place)?].key.as_str())
    }

    pub fn display(&self, data: &HavokDocument, place: &Place) -> String {
        self.key(place).unwrap_or_else(|| class(data, place)).to_owned()
    }

    pub fn find(&self, text: &str) -> ToolResult<&Node> {
        let (tool, where_) = if self.behavior { ("list_behavior_nodes", "graph") } else { ("get_havok_file", "file") };
        let wanted = text.trim();
        if wanted.is_empty() {
            return Err(ToolError::new(format!("A node reference is required. Use {tool} to see them.")));
        }
        if let Some(node) = self.all.iter().find(|n| n.key == wanted) {
            return Ok(node);
        }
        let mut similar = self.all.iter().filter(|n| n.key.eq_ignore_ascii_case(wanted));
        if let Some(node) = similar.next() {
            if similar.next().is_some() {
                return Err(ToolError::new(format!("'{wanted}' is ambiguous. Match the exact spelling from {tool}.")));
            }
            return Ok(node);
        }
        let name = wanted.split_once(':').map_or(wanted, |(_, part)| part);
        let name = name
            .rsplit_once('#')
            .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .map_or(name, |(base, _)| base);
        let near = self
            .all
            .iter()
            .filter(|r| r.name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(name)))
            .take(10)
            .map(|n| n.key.as_str())
            .collect::<Vec<_>>();
        Err(ToolError::new(if near.is_empty() {
            format!("No object '{wanted}' in this {where_}. Use {tool} to see them.")
        } else {
            format!("'{wanted}' is ambiguous or not found. Did you mean: {}?", near.join(", "))
        }))
    }
}

#[test]
fn ordinal_looking_names_remain_addressable() {
    use sb_havok::ObjectId;
    let nodes = [Some("A#1"), Some("A"), Some("A"), Some("C#0"), None, Some(" a ")]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Node {
            key: String::new(),
            name: name.map(str::to_string),
            class: "C",
            place: ObjectId(i as u32).into(),
        })
        .collect();
    let refs = References::new(nodes, true);
    for n in &refs.all {
        assert_eq!(refs.find(&n.key).unwrap().place, n.place);
    }
}
