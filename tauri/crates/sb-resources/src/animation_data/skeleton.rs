//! The bones of a Havok skeleton.

use sb_anim::QsTransform;

/// The bones and float slots of an hkaSkeleton, apart from the file they were read from.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkeletonData {
    /// In a cutscene cut, the name of what the skeleton moves (`cam0010`, `c4750_0000`).
    pub name: String,
    pub bones: Vec<Bone>,
    pub float_slots: Vec<FloatSlot>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    /// `None` for a root. It can come after the bone, and in a damaged file the parents can form a loop:
    /// [`parents_first`] copes with both.
    pub parent: Option<usize>,
    /// Where the bone is relative to its parent when no clip moves it.
    pub reference_pose: QsTransform,
}

/// A named value beside the bones, such as a cutscene camera's field of view (`cam0010_FOV`).
#[derive(Debug, Clone, PartialEq)]
pub struct FloatSlot {
    pub name: String,
    /// The value when no track drives it.
    pub reference: f32,
}

impl SkeletonData {
    /// The bones in an order in which parents come before their children.
    pub fn order(&self) -> Vec<usize> {
        parents_first(self.bones.iter().map(|bone| bone.parent))
    }
}

/// An order in which parents come before their children, and which otherwise keeps to the one given. Of a loop of
/// parents, the first one given comes last.
pub fn parents_first(parents: impl IntoIterator<Item = Option<usize>>) -> Vec<usize> {
    let parents: Vec<_> = parents.into_iter().collect();
    let mut order = Vec::with_capacity(parents.len());
    let mut visited = vec![false; parents.len()];
    let mut path = Vec::new();
    for start in 0..parents.len() {
        let mut next = Some(start);
        while let Some(at) = next.filter(|&at| visited.get(at) == Some(&false)) {
            visited[at] = true;
            path.push(at);
            next = parents[at];
        }
        order.extend(path.drain(..).rev());
    }
    order
}
