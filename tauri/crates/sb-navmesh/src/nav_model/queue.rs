use super::compare_floats;

/// .NET's `PriorityQueue`, a heap with four children a node. Which of two items with the same priority comes first follows
/// from that.
#[derive(Debug, Default)]
pub(crate) struct PriorityQueue<T> {
    nodes: Vec<(T, f32)>,
}

impl<T: Copy> PriorityQueue<T> {
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    pub fn push(&mut self, item: T, priority: f32) {
        let mut at = self.nodes.len();
        self.nodes.push((item, priority));
        while at > 0 {
            let parent = (at - 1) / 4;
            if compare_floats(priority, self.nodes[parent].1).is_ge() {
                break;
            }
            self.nodes[at] = self.nodes[parent];
            at = parent;
        }
        self.nodes[at] = (item, priority);
    }

    /// The item with the lowest priority.
    pub fn pop(&mut self) -> Option<(T, f32)> {
        let last = self.nodes.pop()?;
        let Some(&first) = self.nodes.first() else { return Some(last) };
        let mut at = 0;
        while 4 * at + 1 < self.nodes.len() {
            let mut lowest = 4 * at + 1;
            for child in lowest + 1..self.nodes.len().min(lowest + 4) {
                if compare_floats(self.nodes[child].1, self.nodes[lowest].1).is_lt() {
                    lowest = child;
                }
            }
            if compare_floats(last.1, self.nodes[lowest].1).is_le() {
                break;
            }
            self.nodes[at] = self.nodes[lowest];
            at = lowest;
        }
        self.nodes[at] = last;
        Some(first)
    }
}
