use std::cmp::Ordering;

/// .NET's `PriorityQueue` with a `float` as the priority. Which of several equal ones comes first follows from how its heap
/// moves them, and the order that bullets are fired in decides which random numbers they get.
#[derive(Debug)]
pub struct Queue<T> {
    /// A heap in which each node has four children.
    nodes: Vec<(f32, T)>,
}

/// `float.CompareTo`: NaN comes first.
fn compare(a: f32, b: f32) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self { nodes: Vec::new() }
    }
}

impl<T> Queue<T> {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn push(&mut self, priority: f32, value: T) {
        let mut at = self.nodes.len();
        self.nodes.push((priority, value));
        while at > 0 {
            let parent = (at - 1) / 4;
            if compare(self.nodes[at].0, self.nodes[parent].0).is_ge() {
                break;
            }
            self.nodes.swap(at, parent);
            at = parent;
        }
    }

    /// The lowest priority.
    pub fn first(&self) -> Option<f32> {
        self.nodes.first().map(|(priority, _)| *priority)
    }

    /// Takes the value with the lowest priority.
    pub fn pop(&mut self) -> Option<T> {
        if self.nodes.is_empty() {
            return None;
        }
        // The last one takes the place of the first and moves down from there
        let (_, value) = self.nodes.swap_remove(0);
        let mut at = 0;
        loop {
            let children = at * 4 + 1..(at * 4 + 5).min(self.nodes.len());
            // Of equal ones the first
            let Some(lowest) = children.min_by(|a, b| compare(self.nodes[*a].0, self.nodes[*b].0)) else { break };
            if compare(self.nodes[at].0, self.nodes[lowest].0).is_le() {
                break;
            }
            self.nodes.swap(at, lowest);
            at = lowest;
        }
        Some(value)
    }
}
