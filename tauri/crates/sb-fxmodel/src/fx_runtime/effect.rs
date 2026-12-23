use super::context::MAX_NODE_TRIES;
use super::forces::wander;
use super::node::{Node, Parent, Step};
use super::value::scalar;
use super::{FxEffectDef, FxForceVolume, FxHost, FxNodeKind, FxNodeRef, FxParticleOutput, FxRandom, FxRuntimeContext};
use crate::fx_model::ItemId;
use crate::numerics::{translate, without_translation};
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use std::sync::Arc;

/// Where the root is in the list of nodes.
const ROOT: usize = 0;

/// A running effect. The same updates with the same seed always give the same.
#[derive(Debug, Clone)]
pub struct FxEffectInstance {
    def: Arc<FxEffectDef>,
    seed: u32,
    /// How many effects it is inside of.
    depth: usize,
    world: Matrix4x4,
    time: f32,
    state: i32,
    state_time: f32,
    /// The seconds since it was terminated.
    terminated_time: Option<f32>,
    is_finished: bool,
    /// Nodes have the indices of their children. The indices in `free` aren't in use.
    nodes: Vec<Node>,
    free: Vec<usize>,
}

/// A node whose children are being updated, from the last to the first.
struct Open {
    node: usize,
    children_left: usize,
    parent: Parent,
}

impl FxEffectInstance {
    /// An effect at its start. A context is only for one effect and those that its proxies start.
    pub fn new(def: Arc<FxEffectDef>, seed: u32, context: &mut FxRuntimeContext) -> Self {
        Self::start(def, seed, 0, context)
    }

    pub(super) fn start(def: Arc<FxEffectDef>, seed: u32, depth: usize, context: &mut FxRuntimeContext) -> Self {
        let root = Node::new(&def.root, FxRandom::new(seed).next_u32(), context);
        Self {
            def,
            seed,
            depth,
            world: Matrix4x4::IDENTITY,
            time: 0.0,
            state: 0,
            state_time: 0.0,
            terminated_time: None,
            is_finished: false,
            nodes: vec![root],
            free: Vec::new(),
        }
    }

    pub fn def(&self) -> &Arc<FxEffectDef> {
        &self.def
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// How many effects it is inside of, by proxies.
    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn world(&self) -> &Matrix4x4 {
        &self.world
    }

    /// Moves the whole effect. [`FxHost::motion`] comes before it.
    pub fn set_world(&mut self, world: Matrix4x4) {
        self.world = world;
    }

    /// The seconds since it started.
    pub fn time(&self) -> f32 {
        self.time
    }

    pub fn state(&self) -> i32 {
        self.state
    }

    /// The seconds since it got to its state.
    pub fn state_time(&self) -> f32 {
        self.state_time
    }

    pub fn is_terminated(&self) -> bool {
        self.terminated_time.is_some()
    }

    /// The seconds since it was terminated.
    pub fn terminated_time(&self) -> Option<f32> {
        self.terminated_time
    }

    /// Whether it was terminated and nothing is left of it.
    pub fn is_finished(&self) -> bool {
        self.is_finished
    }

    /// Ends it, as its last state does. What is left of it depends on each node's termination.
    pub fn terminate(&mut self) {
        self.terminated_time.get_or_insert(0.0);
    }

    pub fn root(&self) -> FxNodeRef<'_> {
        FxNodeRef::new(self, ROOT)
    }

    /// All nodes, with those of the effects that proxies started. A node comes before what is below it.
    pub fn nodes(&self) -> impl Iterator<Item = FxNodeRef<'_>> {
        self.root().descendants()
    }

    /// The nodes that are seen: without those that are hidden or not in the shown level of detail, and all below them.
    /// The ids are those of the definition beside them, which is another one inside of proxies.
    pub fn visible_nodes<'a>(
        &'a self,
        is_hidden: impl Fn(&FxEffectDef, ItemId) -> bool + 'a,
    ) -> impl Iterator<Item = FxNodeRef<'a>> {
        self.root().visible_descendants(is_hidden)
    }

    /// The particles of the visible nodes.
    pub fn visible_particles<'a>(
        &'a self,
        is_hidden: impl Fn(&FxEffectDef, ItemId) -> bool + 'a,
    ) -> impl Iterator<Item = FxParticleOutput<'a>> {
        self.visible_nodes(is_hidden).filter(|node| node.config().is_some()).flat_map(FxNodeRef::particle_outputs)
    }

    /// Steps to a time after the current one. The last step can be shorter. 1/30 is a good step.
    pub fn simulate_to(&mut self, time: f32, step: f32, context: &mut FxRuntimeContext, host: &mut dyn FxHost) {
        if !time.is_finite() {
            return;
        }
        while !self.is_finished && self.time + step <= time {
            let before = self.time;
            self.update(step, context, host);
            // C# never ends for a step that is too small or negative
            if self.time == before {
                break;
            }
        }
        if time - self.time > 1e-5 {
            self.update(time - self.time, context, host);
        }
    }

    /// Does nothing unless the time is finite and more than 0.
    pub fn update(&mut self, dt: f32, context: &mut FxRuntimeContext, host: &mut dyn FxHost) {
        let advances = dt > 0.0 && dt.is_finite();
        if self.is_finished || !advances {
            return;
        }
        self.time += dt;
        if self.depth == 0 {
            self.world = host.motion(self.time).unwrap_or(self.world);
        }
        if let Some(time) = &mut self.terminated_time {
            *time += dt;
        } else {
            self.state_time += dt;
            self.change_state(context, host);
        }
        if self.depth == 0 {
            context.node_tries = MAX_NODE_TRIES;
            self.gather_forces(context, host);
        }
        self.update_nodes(&mut Step {
            dt,
            time: self.time,
            state: self.state,
            terminated_time: self.terminated_time,
            depth: self.depth,
            context,
            host,
        });
        self.is_finished = self.is_terminated() && self.nodes[ROOT].is_dead;
    }

    fn change_state(&mut self, context: &FxRuntimeContext, host: &dyn FxHost) {
        let def = Arc::clone(&self.def);
        match def.states.next_state(self, context, host) {
            Some(state) if state < 0 => self.terminate(),
            Some(state) => {
                self.state = state;
                self.state_time = 0.0;
            }
            None => {}
        }
    }

    /// The forces around the particles of the nodes that have some, as they are before the update.
    fn gather_forces(&self, context: &mut FxRuntimeContext, host: &dyn FxHost) {
        context.forces.volumes.clear();
        if context.forces.use_volumes {
            self.nodes().for_each(|node| add_forces(node, self.time, context, host));
        }
    }

    /// Without recursion, as effects can be deep.
    fn update_nodes(&mut self, step: &mut Step) {
        if self.nodes[ROOT].is_dead {
            return;
        }
        let no_parent = Parent { world: self.world, is_expired: false };
        let mut open: Vec<Open> = self.update_node(ROOT, &no_parent, step).into_iter().collect();
        while let Some(top) = open.last_mut() {
            if top.children_left == 0 {
                self.end_node(top.node, step.is_terminated());
                open.pop();
                if let Some(parent) = open.last() {
                    self.remove_dead(parent.node, parent.children_left, step.context);
                }
                continue;
            }
            top.children_left -= 1;
            let (parent, place) = (top.node, top.children_left);
            let child = self.nodes[parent].children[place];
            if self.nodes[child].is_dead {
                continue;
            }
            if self.is_shown(parent, place) {
                let child = self.update_node(child, &top.parent, step);
                if child.is_none() {
                    self.remove_dead(parent, place, step.context);
                }
                open.extend(child);
            } else if step.is_terminated() {
                // The levels of detail that aren't shown wait, but they end with the effect
                self.kill(child, step.context);
            }
        }
    }

    /// Everything but the children. None if it ended at once with all below it.
    fn update_node(&mut self, index: usize, parent: &Parent, step: &mut Step) -> Option<Open> {
        let mut new_children = Vec::new();
        if !self.nodes[index].update(parent, step, &mut new_children) {
            self.kill(index, step.context);
            return None;
        }
        for child in new_children {
            let place = self.free.pop().unwrap_or(self.nodes.len());
            match self.nodes.get_mut(place) {
                Some(free) => *free = child,
                None => self.nodes.push(child),
            }
            self.nodes[index].children.push(place);
        }
        let node = &mut self.nodes[index];
        node.shown_level = node.level_at(step.context.camera_position);
        let parent = Parent { world: node.world, is_expired: node.is_expired };
        Some(Open { node: index, children_left: node.children.len(), parent })
    }

    /// After its children. A node is dead once it has ended and nothing that it made is left.
    fn end_node(&mut self, index: usize, is_terminated: bool) {
        let node = &self.nodes[index];
        let is_dead = node.has_ended(is_terminated)
            && !node.is_busy()
            && node.children.iter().all(|&child| self.nodes[child].is_dead);
        self.nodes[index].is_dead = is_dead;
    }

    /// Emitted nodes go when they are dead. Others stay, so that they aren't made again.
    fn remove_dead(&mut self, parent: usize, place: usize, context: &mut FxRuntimeContext) {
        let child = self.nodes[parent].children[place];
        if self.nodes[child].is_dead && self.nodes[parent].def.kind == FxNodeKind::NodeEmitter {
            self.nodes[parent].children.remove(place);
            // C# only counts this one and not those below it, so that emitters stop after a while
            self.release(vec![child], context);
        }
    }

    /// Ends a node at once, with everything that it made.
    fn kill(&mut self, index: usize, context: &mut FxRuntimeContext) {
        let children = self.nodes[index].clear(context);
        self.release(children, context);
        self.nodes[index].is_dead = true;
    }

    /// Takes nodes and all below them out of the effect.
    fn release(&mut self, mut nodes: Vec<usize>, context: &mut FxRuntimeContext) {
        while let Some(index) = nodes.pop() {
            nodes.extend(self.nodes[index].clear(context));
            context.counts.nodes = context.counts.nodes.saturating_sub(1);
            self.free.push(index);
        }
    }

    /// Takes all nodes out of the effect, for a proxy that ends.
    pub(super) fn release_all(&mut self, context: &mut FxRuntimeContext) {
        self.release(vec![ROOT], context);
    }

    /// Whether a child of a node takes part, and isn't another level of detail.
    pub(super) fn is_shown(&self, parent: usize, place: usize) -> bool {
        let parent = &self.nodes[parent];
        parent.def.kind != FxNodeKind::LevelsOfDetail || parent.shown_level == place
    }

    pub(super) fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }
}

fn add_forces(node: FxNodeRef, time: f32, context: &mut FxRuntimeContext, host: &dyn FxHost) {
    let Some(config) = node.config().filter(|config| config.forces().next().is_some()) else { return };
    let rotation = without_translation(node.world());
    for at in node.particle_outputs() {
        let world = translate(&rotation, at.position);
        let Some(inverse) = world.invert() else { continue };
        let values = &at.context(host);
        for def in config.forces() {
            if context.forces.volumes.len() >= context.max_forces {
                context.counts.force_cap_hits += 1;
                continue;
            }
            let [x, y, z] = [0, 1, 2].map(|i| scalar(&def.noise_offset[i], values, 0.0));
            let random = wander(def.random_min, def.random_max, time, at.particle.seed);
            context.forces.volumes.push(FxForceVolume {
                def: Arc::clone(def),
                world,
                inverse,
                strength: scalar(&def.force, values, 1.0) * def.force_multiplier * random * node.fade_alpha(),
                noise_offset: Vector3::new(x, y, z),
            });
        }
    }
}
