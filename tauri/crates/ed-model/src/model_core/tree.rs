//! What is under what in the contents of a model (`ModelContainer.Load`): bones under their parent bone, dummies under the
//! bone they are placed by, everything else under the model.

use std::collections::HashMap;

use super::{ModelDoc, ObjectKind};

/// The objects of a model by what they are under.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    /// Directly under the model.
    pub roots: Vec<u32>,
    children: HashMap<u32, Vec<u32>>,
}

impl Tree {
    /// A bone or dummy whose parent doesn't exist is under the model, and so is the first bone of a circle. C# leaves both
    /// out, so that they can't be seen or repaired.
    pub fn of(doc: &ModelDoc) -> Self {
        let mut tree = Self::default();
        let in_circle = in_circle(doc);
        for object in doc.all_objects() {
            let parent = parent(doc, object).filter(|_| {
                let node = doc.index(ObjectKind::Node, object);
                !node.is_some_and(|index| in_circle.contains(&index))
            });
            match parent {
                Some(parent) => tree.children.entry(parent).or_default().push(object),
                None => tree.roots.push(object),
            }
        }
        tree
    }

    pub fn children(&self, object: u32) -> &[u32] {
        self.children.get(&object).map_or(&[], Vec::as_slice)
    }

    /// The object, and before it everything it is under, the outermost first.
    pub fn path(&self, object: u32) -> Vec<u32> {
        let parents: HashMap<u32, u32> =
            self.children.iter().flat_map(|(parent, all)| all.iter().map(|child| (*child, *parent))).collect();
        let mut path = vec![object];
        while let Some(parent) = path.last().and_then(|last| parents.get(last)) {
            path.push(*parent);
        }
        path.reverse();
        path
    }
}

/// The bone that a bone or dummy is under. `None` under the model, or when the bone doesn't exist.
pub fn parent(doc: &ModelDoc, object: u32) -> Option<u32> {
    let flver = doc.flver();
    let parent = match doc.place(object)? {
        (ObjectKind::Node, index) => flver.nodes.get(index)?.parent_index,
        (ObjectKind::Dummy, index) => flver.dummies.get(index)?.parent_bone_index,
        _ => return None,
    };
    doc.objects(ObjectKind::Node).get(usize::try_from(parent).ok()?).copied()
}

/// The first bone of every circle.
fn in_circle(doc: &ModelDoc) -> Vec<usize> {
    let nodes = &doc.flver().nodes;
    let parent = |index: usize| usize::try_from(nodes[index].parent_index).ok().filter(|parent| *parent < nodes.len());
    // The walk that came by a bone first, from 1
    let mut seen = vec![0; nodes.len()];
    let mut found = Vec::new();
    for start in 0..nodes.len() {
        let mut next = Some(start);
        while let Some(index) = next {
            if seen[index] == start + 1 {
                let mut circle = vec![index];
                while let Some(after) = circle.last().and_then(|last| parent(*last)).filter(|after| *after != index) {
                    circle.push(after);
                }
                found.extend(circle.into_iter().min());
            }
            if seen[index] != 0 {
                break;
            }
            seen[index] = start + 1;
            next = parent(index);
        }
    }
    found
}
