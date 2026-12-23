use super::LoopType;
use crate::luadec_core::ir::{BlockRef, Ir};
use crate::luadec_core::{Exception, NetDictionary, NetHashSet, NetKey, Result};
use std::cmp::Reverse;
use std::collections::HashSet;

/// How many nodes a graph may have together with all the graphs it is reduced to. The C# has no limit, but needs
/// gigabytes of memory for this many.
const MAX_NODES: usize = 2_000_000;

/// A node of an [`AbstractGraph`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeRef(u32);

impl NetKey for NodeRef {
    fn key_hash(self) -> u32 {
        self.0.key_hash()
    }
}

#[derive(Debug)]
struct Node {
    successors: Vec<NodeRef>,
    predecessors: Vec<NodeRef>,
    /// The interval head in the parent graph that collapses into this node
    interval_graph_parent: Option<NodeRef>,
    /// The interval that this node belongs to, as an index into `intervals`
    interval: Option<usize>,
    original_block: BlockRef,
    reverse_postorder_number: usize,
}

#[derive(Debug)]
struct Interval {
    head: NodeRef,
    nodes: Vec<NodeRef>,
}

/// A small graph for interval analysis, by which the loops of a function are found.
#[derive(Debug)]
pub struct AbstractGraph {
    begin_node: NodeRef,
    nodes: Vec<Node>,
    /// The intervals in the order they were found. Each node is in one at most.
    intervals: Vec<Interval>,
    /// The heads of the loops that each latch belongs to
    pub loop_latches: NetDictionary<NodeRef, Vec<NodeRef>>,
    /// The type and the follow node of the loop with each head
    pub loops: NetDictionary<NodeRef, (LoopType, Option<NodeRef>)>,
}

impl AbstractGraph {
    /// Builds the graph of a function's blocks.
    pub fn new(ir: &Ir, blocks: &[BlockRef], begin_block: BlockRef) -> Result<Self> {
        // The nodes are in the order of the blocks
        let node_of = |block: &BlockRef| {
            let index = ir[*block].block_index;
            if blocks.get(index) == Some(block) {
                Ok(NodeRef(index as u32))
            } else {
                Err(Exception::key_not_found(ir[*block].name()))
            }
        };
        let nodes = blocks.iter().map(|&block| {
            Ok(Node {
                successors: ir[block].successors().iter().map(node_of).collect::<Result<_>>()?,
                predecessors: ir[block].predecessors().iter().map(node_of).collect::<Result<_>>()?,
                interval_graph_parent: None,
                interval: None,
                original_block: block,
                reverse_postorder_number: 0,
            })
        });
        let mut graph = Self::from_nodes(nodes.collect::<Result<_>>()?, node_of(&begin_block)?);
        graph.calculate_intervals();
        graph.label_reverse_postorder_numbers(ir);
        Ok(graph)
    }

    fn from_nodes(nodes: Vec<Node>, begin_node: NodeRef) -> Self {
        Self {
            begin_node,
            nodes,
            intervals: Vec::new(),
            loop_latches: NetDictionary::new(),
            loops: NetDictionary::new(),
        }
    }

    fn node(&self, node: NodeRef) -> &Node {
        &self.nodes[node.0 as usize]
    }

    pub fn original_block(&self, node: NodeRef) -> BlockRef {
        self.node(node).original_block
    }

    fn number(&self, node: NodeRef) -> usize {
        self.node(node).reverse_postorder_number
    }

    fn label_reverse_postorder_numbers(&mut self, ir: &Ir) {
        // Visits the successors with a higher block id first
        let successors = |node: NodeRef| {
            let mut successors = self.node(node).successors.clone();
            successors.sort_by_key(|&successor| Reverse(ir[self.original_block(successor)].block_id));
            successors.into_iter()
        };
        let mut visited = vec![false; self.nodes.len()];
        visited[self.begin_node.0 as usize] = true;
        let mut postorder = Vec::with_capacity(self.nodes.len());
        let mut stack = vec![(self.begin_node, successors(self.begin_node))];
        while let Some((node, rest)) = stack.last_mut() {
            match rest.next() {
                Some(successor) => {
                    if !std::mem::replace(&mut visited[successor.0 as usize], true) {
                        stack.push((successor, successors(successor)));
                    }
                }
                None => {
                    postorder.push(*node);
                    stack.pop();
                }
            }
        }
        for (i, node) in postorder.iter().rev().enumerate() {
            self.nodes[node.0 as usize].reverse_postorder_number = i;
        }
    }

    /// Splits the graph into intervals. An interval starts with its head and takes in all nodes that can only be
    /// reached from the interval, in rounds: a node comes in one round after its last predecessor.
    fn calculate_intervals(&mut self) {
        let mut headers = NetHashSet::new();
        headers.insert(self.begin_node);
        let mut is_head = vec![false; self.nodes.len()];
        // How many edges lead from the current interval to each node, and the place of each node in its interval
        let mut edges = vec![(usize::MAX, 0); self.nodes.len()];
        let mut places = vec![0; self.nodes.len()];
        loop {
            let Some(head) = headers.iter().next() else { break };
            headers.remove(head);
            let id = self.intervals.len();
            is_head[head.0 as usize] = true;
            self.nodes[head.0 as usize].interval = Some(id);
            places[head.0 as usize] = 0;
            let mut nodes = vec![head];
            let mut done = 0;
            while done < nodes.len() {
                let mut to_add = Vec::new();
                for &start in &nodes[done..] {
                    for &candidate in &self.node(start).successors {
                        let (interval, count) = &mut edges[candidate.0 as usize];
                        if *interval != id {
                            (*interval, *count) = (id, 0);
                        }
                        *count += 1;
                        if *count == self.node(candidate).predecessors.len() && !is_head[candidate.0 as usize] {
                            to_add.push(candidate);
                        }
                    }
                }
                done = nodes.len();
                // The C# looks through the whole interval in each round, so a node is found at its first predecessor
                to_add.sort_by_cached_key(|&node| {
                    let first = self.node(node).predecessors.iter().min_by_key(|start| places[start.0 as usize]);
                    first.map(|&start| {
                        let successors = &self.node(start).successors;
                        (places[start.0 as usize], successors.iter().position(|&successor| successor == node))
                    })
                });
                for node in to_add {
                    self.nodes[node.0 as usize].interval = Some(id);
                    places[node.0 as usize] = nodes.len();
                    nodes.push(node);
                }
            }
            for &node in &nodes {
                for &successor in &self.node(node).successors {
                    if self.node(successor).interval != Some(id) && !is_head[successor.0 as usize] {
                        headers.insert(successor);
                    }
                }
            }
            self.intervals.push(Interval { head, nodes });
        }
    }

    /// The graph in which each interval is one node, or None if that isn't smaller
    fn get_interval_subgraph(&self, ir: &Ir) -> Result<Option<Self>> {
        if self.intervals.len() == self.nodes.len() || self.intervals.iter().all(|interval| interval.nodes.len() == 1) {
            return Ok(None);
        }
        let mut nodes: Vec<_> = self
            .intervals
            .iter()
            .map(|interval| Node {
                successors: Vec::new(),
                predecessors: Vec::new(),
                interval_graph_parent: Some(interval.head),
                interval: None,
                original_block: self.original_block(interval.head),
                reverse_postorder_number: 0,
            })
            .collect();
        let mut edges = HashSet::new();
        for entry in &self.nodes {
            let Some(from) = entry.interval else { continue };
            for &successor in &entry.successors {
                let to = self.node(successor).interval;
                let to = to.ok_or_else(|| Exception::key_not_found("LuaDecompilerCore.CFG.AbstractGraph+Node"))?;
                if from != to && edges.insert((from, to)) {
                    nodes[from].successors.push(NodeRef(to as u32));
                }
            }
        }
        for from in 0..nodes.len() {
            for i in 0..nodes[from].successors.len() {
                let to = nodes[from].successors[i];
                nodes[to.0 as usize].predecessors.push(NodeRef(from as u32));
            }
        }
        let begin_node = nodes.iter().position(|node| node.predecessors.is_empty());
        let begin_node = begin_node.ok_or_else(Exception::no_matching_element)?;
        let mut subgraph = Self::from_nodes(nodes, NodeRef(begin_node as u32));
        subgraph.label_reverse_postorder_numbers(ir);
        subgraph.calculate_intervals();
        Ok(Some(subgraph))
    }

    fn add_loop_latch(&mut self, head: NodeRef, latch: NodeRef, interval: usize) -> Result<()> {
        match self.loop_latches.get_mut(latch) {
            Some(heads) => heads.push(head),
            None => self.loop_latches.set(latch, vec![head]),
        }
        if self.loops.contains_key(head) {
            return Ok(());
        }

        // The loop is the range of nodes in reverse postorder from the head to the latch
        let range = self.number(head)..=self.number(latch);
        let is_outside =
            |node: &&NodeRef| self.node(**node).interval != Some(interval) || !range.contains(&self.number(**node));
        let first =
            |follow: NodeRef, next: NodeRef| if self.number(next) < self.number(follow) { next } else { follow };
        let follow_of = |node: NodeRef| self.node(node).successors.iter().filter(is_outside).copied().reduce(first);
        let result = if let Some(follow) = follow_of(head) {
            (LoopType::Pretested, Some(follow))
        } else if let Some(follow) = follow_of(latch) {
            (LoopType::Posttested, Some(follow))
        } else {
            let nodes = self.intervals[interval].nodes.iter().filter(|node| range.contains(&self.number(**node)));
            let follows = nodes.flat_map(|&node| &self.node(node).successors);
            (LoopType::Endless, follows.copied().filter(|&next| self.number(next) > *range.end()).reduce(first))
        };
        self.loops.set(head, result);
        Ok(())
    }

    /// `DetectLoopsPass.DetectLoopsForIntervalLevel`: finds the loops of this graph and all the graphs it is reduced to.
    pub fn detect_loops(&mut self, ir: &Ir) -> Result<()> {
        // Each reduced graph finds its loops before the graph it comes from takes them over
        let mut graphs = Vec::new();
        let mut node_count = self.nodes.len();
        self.detect_loops_in_intervals()?;
        let mut next = self.get_interval_subgraph(ir)?;
        while let Some(mut graph) = next {
            node_count += graph.nodes.len();
            if node_count > MAX_NODES {
                return Err(Exception::stopped("The loops of the function are too complex."));
            }
            graph.detect_loops_in_intervals()?;
            next = graph.get_interval_subgraph(ir)?;
            graphs.push(graph);
        }
        while let Some(subgraph) = graphs.pop() {
            graphs.last_mut().unwrap_or(self).take_loops(&subgraph)?;
        }
        Ok(())
    }

    fn detect_loops_in_intervals(&mut self) -> Result<()> {
        for id in 0..self.intervals.len() {
            let head = self.intervals[id].head;
            let predecessors = self.node(head).predecessors.iter().copied();
            let mut latches: Vec<_> = predecessors.filter(|&latch| self.node(latch).interval == Some(id)).collect();
            latches.sort_by_key(|&latch| self.number(latch));
            for latch in latches {
                self.add_loop_latch(head, latch, id)?;
            }
        }
        Ok(())
    }

    fn take_loops(&mut self, subgraph: &Self) -> Result<()> {
        for (latch, heads) in subgraph.loop_latches.iter() {
            let parent = subgraph.node(latch).interval_graph_parent.ok_or_else(Exception::plain)?;
            let parent_interval = self.node(parent).interval;
            for &head in heads {
                let head = subgraph.node(head).interval_graph_parent.ok_or_else(Exception::plain)?;
                let predecessors = self.node(head).predecessors.iter().copied();
                let latches: Vec<_> =
                    predecessors.filter(|&latch| self.node(latch).interval == parent_interval).collect();
                if let Some(interval) = self.node(head).interval {
                    for latch in latches {
                        self.add_loop_latch(head, latch, interval)?;
                    }
                }
            }
        }
        Ok(())
    }
}
