//! Which clips a character's behavior graph plays beside an animation: every layer of a layer generator and every child
//! of a blender that sits beside the path from the root down to the animation's clip, with its weight and bone mask.
//! The selectors and state machines below those are resolved by their variables. Nothing is specific to a game:
//! whatever graph the file holds decides.
//!
//! Approximations:
//! - layers that are off by default wait for an event, and are left out
//! - a blender's normal (not additive) clip shares the blend with the child on the path alone, not with every other
//!   child
//! - the bone masks on the path itself (half-body blends) are not applied
//! - of several clips with the same animation, the first one in the order of the walk counts

use icu_collator::{Collator, CollatorBorrowed};
use sb_havok::{HavokDocument, ObjectGraph, ObjectId, Record, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock};

/// How deep the walks go.
const MAX_DEPTH: usize = 96;

/// What working out one plan may take, about as many bytes. It is enough for 200,000 nodes with labels of 200 bytes, of
/// which a character plays some dozens at once.
const MAX_WORK: usize = 64 << 20;

/// What each node on a walk counts for, besides its label and the lists it looks through.
const NODE_WORK: usize = 100;

/// The fields that lead from a node to the ones below it, in the order the walk follows them.
const CHILD_FIELDS: [&str; 6] = ["child", "generator", "generators", "layers", "children", "states"];

/// One clip that a behavior graph plays alongside another: a layer of a layer generator, or a child of a blender, on
/// the way from the root to the clip, with what those nodes and their variables give it.
#[derive(Debug, Clone, PartialEq)]
pub struct BehaviorLayer {
    /// The clip's animation, e.g. `a000_098000`.
    pub animation_name: Arc<str>,
    /// The nodes from where the layer leaves the path down to the clip, for display.
    pub label: Arc<str>,
    /// The product of the layer and blend weights down to the clip.
    pub weight: f32,
    /// For a blender's child: the weight of the child that holds the playing clip, which a normal (not additive) clip
    /// shares the blend with. 0 for a layer, which crossfades by its weight alone.
    pub blend_divisor: f32,
    /// The bone masks down to the clip, multiplied. By skeleton bone.
    pub bone_weights: Option<Arc<[f32]>>,
    /// Comes from a layer before the one that plays the clip: it only shows on bones the clip doesn't track.
    pub underlay: bool,
    /// The clip loops. Otherwise it plays once and holds.
    pub looping: bool,
}

impl BehaviorLayer {
    /// The weight to play the clip at, given whether its file is additive.
    pub fn effective_weight(&self, additive: bool) -> f32 {
        if additive || self.blend_divisor <= 0.0 {
            self.weight
        } else {
            self.weight / (self.blend_divisor + self.weight)
        }
    }
}

/// The layers a behavior graph plays with one animation, and the variables that set them.
#[derive(Debug, Clone, PartialEq)]
pub struct BehaviorLayerPlan {
    /// The named nodes from the root to the clip, for display.
    pub path: String,
    /// Underlays from the outermost in, then overlays from the innermost out: the order they apply in.
    pub layers: Vec<BehaviorLayer>,
    /// Each variable that a weight, selector or start state read, with the value it had. Sorted by name.
    pub variables: Vec<(Arc<str>, f32)>,
}

/// Values for variables by their names, in place of the ones the file starts with. Case doesn't matter in the names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VariableOverrides(HashMap<String, f32>);

impl VariableOverrides {
    /// Gives a variable another value than the file does. The file doesn't need to have one of this name.
    pub fn set(&mut self, name: &str, value: f32) {
        self.0.insert(ignoring_case(name), value);
    }

    /// Every variable gets the value of the file again.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Whether every variable has the value of the file.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What a behavior file says about layers. It is a copy: the document isn't needed any more, and later changes to it
/// don't show here.
#[derive(Debug)]
pub struct BehaviorPoseGraph {
    file_name: String,
    /// Every object of the file, by its id.
    nodes: Vec<Node>,
    /// The node from which the walk first came to each one.
    parents: Vec<Option<ObjectId>>,
    /// Every animation that clips play, ignoring case, and the first of those clips that the walk reaches.
    clips: HashMap<String, Option<ObjectId>>,
}

#[derive(Debug)]
struct Variable {
    name: Arc<str>,
    /// The name ignoring case.
    key: String,
    initial: f32,
}

#[derive(Debug)]
struct Node {
    class: &'static str,
    name: Option<Arc<str>>,
    /// The only generator below a layer, a blender's child, a state, or a script or modifier generator.
    child: Option<ObjectId>,
    kind: Kind,
}

/// What each class of node adds.
#[derive(Debug)]
enum Kind {
    /// An hkbLayer or hkbBlenderGeneratorChild.
    Weighted {
        weight: Setting,
        bone_weights: Option<ObjectId>,
        /// Off by default, until an event turns it on.
        waits: bool,
    },
    LayerGenerator(Vec<Option<ObjectId>>),
    Blender(Vec<Option<ObjectId>>),
    StateMachine {
        start: Setting,
        states: Vec<Option<ObjectId>>,
    },
    State {
        id: i32,
    },
    /// Plays the generator at an index.
    Selector {
        index: Setting,
        generators: Vec<Option<ObjectId>>,
    },
    /// Plays the clip for the character's animation category.
    CategorySelector(Vec<Option<ObjectId>>),
    Clip {
        animation: Option<Arc<str>>,
        looping: bool,
    },
    BoneWeights(Arc<[f32]>),
    /// Script and modifier generators, which pass straight through to their child, and everything that isn't a
    /// generator.
    Other,
}

/// A number of a node, or the variable that is bound to it.
#[derive(Debug)]
enum Setting {
    Value(f32),
    Variable(Arc<Variable>),
}

impl BehaviorPoseGraph {
    /// Takes what it needs from a behavior file. The file name is only kept for display. A file without a behavior
    /// graph plays nothing.
    pub fn new(document: &HavokDocument, file_name: impl Into<String>) -> Self {
        let objects = &document.objects;
        let of_class = |class: &'static str| objects.iter().map(|(_, o)| o).filter(move |o| &*o.ty().name == class);

        let variables = variables(
            of_class("hkbBehaviorGraphStringData").find_map(|data| data.list("variableNames").ok()).unwrap_or_default(),
            of_class("hkbBehaviorGraphData").find_map(|data| data.list("variableInfos").ok()).unwrap_or_default(),
            (of_class("hkbBehaviorGraphData").filter_map(|data| objects.get(pointer(data, "variableInitialValues")?)))
                .find_map(|values| values.list("wordVariableValues").ok())
                .unwrap_or_default(),
        );
        let mut bindings = Bindings { objects, variables, found: HashMap::new() };
        let nodes: Vec<Node> = objects.iter().map(|(_, object)| Node::new(object, &mut bindings)).collect();
        let clips = nodes.iter().filter_map(Node::animation).map(|name| (ignoring_case(name), None)).collect();
        let parents = vec![None; nodes.len()];
        let mut graph = Self { file_name: file_name.into(), nodes, parents, clips };
        if let Some(root) = of_class("hkbBehaviorGraph").find_map(|graph| pointer(graph, "rootGenerator")) {
            graph.walk(objects, root, None, &mut vec![false; objects.len()], 0);
        }
        graph
    }

    /// Finds the way to every node, and the first clip of every animation. Each node counts once, so a cycle ends.
    fn walk(
        &mut self,
        objects: &ObjectGraph,
        id: ObjectId,
        parent: Option<ObjectId>,
        visited: &mut [bool],
        depth: usize,
    ) {
        let index = id.0 as usize;
        let Some(object) = objects.get(id).filter(|_| depth <= MAX_DEPTH && !visited[index]) else { return };
        visited[index] = true;
        self.parents[index] = parent;
        if let Kind::Clip { animation, .. } = &self.nodes[index].kind {
            if let Some(name) = animation {
                self.clips.entry(ignoring_case(name)).or_default().get_or_insert(id);
            }
            // Most nodes are clips, and nothing is below them
            return;
        }
        for field in CHILD_FIELDS {
            match object.get(field) {
                Some(Value::Pointer(Some(child))) => self.walk(objects, *child, Some(id), visited, depth + 1),
                Some(Value::Array(_)) => {
                    for child in pointers(object, field).into_iter().flatten() {
                        self.walk(objects, child, Some(id), visited, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }

    /// The name that was given to [`Self::new`].
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// Whether a clip of the graph plays this animation (by name, e.g. `a000_000000`).
    pub fn plays(&self, animation_name: &str) -> bool {
        self.clips.contains_key(&ignoring_case(animation_name))
    }

    /// The layers played with an animation, or None if the graph doesn't reach a clip of it.
    ///
    /// A node that blends in itself or whose children are shared many times can stand for more layers than fit in
    /// memory. The plan then ends early, with some 100,000 nodes looked at. No character plays that many.
    pub fn build(&self, animation_name: &str, overrides: &VariableOverrides) -> Option<BehaviorLayerPlan> {
        let clip = (*self.clips.get(&ignoring_case(animation_name))?)?;
        let mut path: Vec<ObjectId> =
            std::iter::successors(Some(clip), |id| self.parents.get(id.0 as usize).copied().flatten()).collect();
        path.reverse();

        // The clip category of an animation name: a000 of a000_000000
        let category = animation_name.split_once('_').map_or("", |(category, _)| category);
        let mut walk = LayerWalk {
            graph: self,
            overrides,
            category,
            read: BTreeMap::new(),
            layers: Vec::new(),
            work_left: MAX_WORK,
        };

        // Outermost first for the underlays, innermost first for the overlays: an inner node's result is what the outer
        // one layers over
        // The path came through these lists, so the next node is in them
        let on_path = |nodes: &[Option<ObjectId>], next| nodes.iter().position(|node| *node == Some(next));
        for step in path.windows(2) {
            if let Kind::LayerGenerator(layers) = &self.node(step[0])?.kind {
                for layer in layers[..on_path(layers, step[1])?].iter().flatten() {
                    walk.collect_beside(*layer, 0.0, true);
                }
            }
        }
        for step in path.windows(2).rev() {
            match &self.node(step[0])?.kind {
                Kind::LayerGenerator(layers) => {
                    for layer in layers[on_path(layers, step[1])? + 1..].iter().flatten() {
                        walk.collect_beside(*layer, 0.0, false);
                    }
                }
                Kind::Blender(children) => {
                    let on_path = on_path(children, step[1])?;
                    let weight = walk.weight(step[1]);
                    // Math.Max: NaN stays, and -0 becomes 0
                    let divisor = if weight <= 0.0 { 0.0 } else { weight };
                    let beside = children.iter().enumerate().filter(|(index, _)| *index != on_path);
                    for child in beside.filter_map(|(_, child)| *child) {
                        walk.collect_beside(child, divisor, false);
                    }
                }
                _ => {}
            }
        }

        let names = path.iter().filter_map(|id| self.node(*id)?.name.as_deref()).filter(|name| !name.is_empty());
        Some(BehaviorLayerPlan {
            path: names.collect::<Vec<_>>().join(" › "),
            layers: walk.layers,
            variables: sorted(walk.read.into_values().collect()),
        })
    }

    fn node(&self, id: ObjectId) -> Option<&Node> {
        self.nodes.get(id.0 as usize)
    }

    /// The name of a layer or a blender's child: that of its generator, as neither class has one.
    fn label(&self, id: ObjectId) -> &str {
        let Some(node) = self.node(id) else { return "" };
        node.child.and_then(|generator| self.node(generator)?.name.as_deref()).unwrap_or(node.class)
    }
}

impl Node {
    fn new(object: &Record, bindings: &mut Bindings) -> Self {
        let mut setting = |field, fallback| bindings.setting(object, field, number(object.get(field), fallback));
        let class: &'static str = &object.ty().data().name;
        let kind = match class {
            // Before hk_2016 a layer has its weight and event itself. They aren't read, as in the C# program
            "hkbLayer" => {
                let blending = object.record("blendingControlData").ok();
                let field = |name| blending.and_then(|blending| blending.get(name));
                let weight = number(field("weight"), 1.0);
                Kind::Weighted {
                    weight: bindings.setting(object, "blendingControlData/weight", weight),
                    bone_weights: pointer(object, "boneWeights"),
                    waits: field("onByDefault") == Some(&Value::Bool(false)) && number(field("onEventId"), -1.0) >= 0.0,
                }
            }
            "hkbBlenderGeneratorChild" => Kind::Weighted {
                weight: setting("weight", 1.0),
                bone_weights: pointer(object, "boneWeights"),
                waits: false,
            },
            "hkbLayerGenerator" => Kind::LayerGenerator(pointers(object, "layers")),
            "hkbBlenderGenerator" => Kind::Blender(pointers(object, "children")),
            "hkbStateMachine" => {
                Kind::StateMachine { start: setting("startStateId", 0.0), states: pointers(object, "states") }
            }
            "hkbStateMachine::StateInfo" => Kind::State { id: number(object.get("stateId"), -1.0) as i32 },
            "hkbManualSelectorGenerator" => Kind::Selector {
                index: setting("selectedGeneratorIndex", 0.0),
                generators: pointers(object, "generators"),
            },
            "CustomManualSelectorGenerator" => Kind::CategorySelector(pointers(object, "generators")),
            "hkbClipGenerator" => {
                Kind::Clip { animation: text(object, "animationName"), looping: number(object.get("mode"), 0.0) == 1.0 }
            }
            "hkbBoneWeightArray" => Kind::BoneWeights(object.list::<f32>("boneWeights").unwrap_or_default().into()),
            _ => Kind::Other,
        };
        let child = pointer(object, "child").or_else(|| pointer(object, "generator"));
        Self { class, name: text(object, "name"), child, kind }
    }

    /// The animation a clip plays.
    fn animation(&self) -> Option<&Arc<str>> {
        match &self.kind {
            Kind::Clip { animation, .. } => animation.as_ref(),
            _ => None,
        }
    }
}

/// Resolves what is beside the path into clips, and notes the variables on the way.
struct LayerWalk<'a> {
    graph: &'a BehaviorPoseGraph,
    overrides: &'a VariableOverrides,
    category: &'a str,
    /// By name, ignoring case. Of two names that only differ in case, the one that was read first is shown.
    read: BTreeMap<&'a str, (Arc<str>, f32)>,
    layers: Vec<BehaviorLayer>,
    work_left: usize,
}

/// What the nodes down to some node give its clips.
#[derive(Clone)]
struct Branch {
    label: Arc<str>,
    weight: f32,
    blend_divisor: f32,
    bone_weights: Option<Arc<[f32]>>,
    underlay: bool,
}

impl<'a> LayerWalk<'a> {
    /// Adds the clips of a layer or blender's child that is beside the path.
    fn collect_beside(&mut self, id: ObjectId, blend_divisor: f32, underlay: bool) {
        if self.work_left == 0 {
            return;
        }
        let label = self.graph.label(id).into();
        self.collect(Some(id), &Branch { label, weight: 1.0, blend_divisor, bone_weights: None, underlay }, 0);
    }

    fn collect(&mut self, id: Option<ObjectId>, branch: &Branch, depth: usize) {
        let graph = self.graph;
        let Some(node) = id.and_then(|id| graph.node(id)) else { return };
        // The label was made before it shows that a node adds nothing, so that counts as well
        if !self.spend(Self::work(node, branch)) || branch.weight <= 0.0 || depth > MAX_DEPTH {
            return;
        }
        let depth = depth + 1;
        match &node.kind {
            Kind::Weighted { waits: true, .. } => {}
            Kind::Weighted { weight, bone_weights, .. } => {
                let weight = branch.weight * self.value(weight);
                let bone_weights = self.masked(branch.bone_weights.as_ref(), *bone_weights);
                self.collect(node.child, &Branch { weight, bone_weights, ..branch.clone() }, depth);
            }
            Kind::LayerGenerator(parts) | Kind::Blender(parts) => {
                for part in parts.iter().flatten() {
                    if self.work_left == 0 {
                        return;
                    }
                    let label = format!("{} › {}", branch.label, graph.label(*part)).into();
                    self.collect(Some(*part), &Branch { label, ..branch.clone() }, depth);
                }
            }
            Kind::StateMachine { start, states } => {
                let start = self.value(start) as i32;
                let mut states = states.iter().flatten().filter_map(|id| graph.node(*id));
                let first = states.clone().next();
                let state = states.find(|state| matches!(state.kind, Kind::State { id } if id == start)).or(first);
                self.collect(state.and_then(|state| state.child), branch, depth);
            }
            Kind::Selector { index, generators } => {
                let index = usize::try_from(self.value(index) as i32).ok();
                self.collect(index.and_then(|index| *generators.get(index)?), branch, depth);
            }
            Kind::CategorySelector(generators) => self.collect(self.pick_clip(generators), branch, depth),
            Kind::Clip { animation, looping } => {
                if let Some(animation) = animation.as_ref().filter(|name| !name.is_empty()) {
                    self.layers.push(BehaviorLayer {
                        animation_name: animation.clone(),
                        label: branch.label.clone(),
                        weight: branch.weight,
                        blend_divisor: branch.blend_divisor,
                        bone_weights: branch.bone_weights.clone(),
                        underlay: branch.underlay,
                        looping: *looping,
                    });
                }
            }
            Kind::State { .. } | Kind::BoneWeights(_) | Kind::Other => self.collect(node.child, branch, depth),
        }
    }

    /// How much a visit of a node takes.
    fn work(node: &Node, branch: &Branch) -> usize {
        let looks_through = match &node.kind {
            Kind::LayerGenerator(list) | Kind::Blender(list) | Kind::CategorySelector(list) => list,
            Kind::StateMachine { states, .. } => states,
            _ => return NODE_WORK + branch.label.len(),
        };
        NODE_WORK + branch.label.len() + size_of_val(&**looks_through)
    }

    /// Whether there is work left after this. If not, the walk ends and the plan has the layers found so far.
    fn spend(&mut self, work: usize) -> bool {
        self.work_left = self.work_left.saturating_sub(work);
        self.work_left > 0
    }

    /// The clip for the playing animation's category, else the base category's, else the first.
    fn pick_clip(&self, generators: &[Option<ObjectId>]) -> Option<ObjectId> {
        let in_category = |category: &str| {
            let is_in = |id: &ObjectId| {
                let name = self.graph.node(*id).and_then(Node::animation);
                name.is_some_and(|name| starts_with_ignoring_case(name, category, '_'))
            };
            generators.iter().flatten().copied().find(is_in)
        };
        (Some(self.category).filter(|category| !category.is_empty()).and_then(in_category))
            .or_else(|| in_category("a000"))
            .or_else(|| generators.iter().flatten().copied().next())
    }

    /// A mask with that of a node on top, cut to the shorter one.
    fn masked(&mut self, mask: Option<&Arc<[f32]>>, bone_weights: Option<ObjectId>) -> Option<Arc<[f32]>> {
        let weights = match bone_weights.and_then(|id| self.graph.node(id)) {
            Some(Node { kind: Kind::BoneWeights(weights), .. }) if !weights.is_empty() => weights,
            _ => return mask.cloned(),
        };
        let Some(mask) = mask else { return Some(weights.clone()) };
        self.spend(weights.len().min(mask.len()) * size_of::<f32>());
        Some(weights.iter().zip(&**mask).map(|(weight, mask)| weight * mask).collect())
    }

    /// The weight of a blender's child.
    fn weight(&mut self, id: ObjectId) -> f32 {
        match self.graph.node(id) {
            Some(Node { kind: Kind::Weighted { weight, .. }, .. }) => self.value(weight),
            _ => 1.0,
        }
    }

    fn value(&mut self, setting: &'a Setting) -> f32 {
        match setting {
            Setting::Value(value) => *value,
            Setting::Variable(variable) => {
                let value = self.overrides.0.get(&variable.key).copied().unwrap_or(variable.initial);
                self.read.entry(&variable.key).or_insert_with(|| (variable.name.clone(), value)).1 = value;
                value
            }
        }
    }
}

/// The variables of a graph, from the three lists that describe them.
fn variables(names: &[Value], infos: &[Record], values: &[Record]) -> Vec<Option<Arc<Variable>>> {
    /// VARIABLE_TYPE_REAL, in every SDK.
    const REAL: f32 = 4.0;
    let variable = |(index, name): (usize, &Value)| {
        let Value::String(Some(name)) = name else { return None };
        // A word is the bits of a real variable, and the number itself of every other. It passes through a float as in
        // the C# program, which rounds it to 24 bits: 0.4 becomes 0.39999962
        let word = values.get(index).map_or(0.0, |value| number(value.get("value"), 0.0)) as i32;
        let is_real = infos.get(index).is_some_and(|info| number(info.get("type"), 0.0) == REAL);
        let initial = if is_real { f32::from_bits(word as u32) } else { word as f32 };
        Some(Arc::new(Variable { name: name.clone(), key: ignoring_case(name), initial }))
    };
    names.iter().enumerate().map(variable).collect()
}

/// Finds the variables that are bound to members of nodes.
struct Bindings<'a> {
    objects: &'a ObjectGraph,
    variables: Vec<Option<Arc<Variable>>>,
    /// By the set and the member. Any number of nodes can share a set, however long it is.
    found: HashMap<(ObjectId, &'static str), Option<Arc<Variable>>>,
}

impl Bindings<'_> {
    /// The variable that is bound to a member of a node, else the value the member has.
    fn setting(&mut self, node: &Record, member_path: &'static str, value: f32) -> Setting {
        let Some(set) = pointer(node, "variableBindingSet") else { return Setting::Value(value) };
        let Self { objects, variables, found } = self;
        let variable =
            found.entry((set, member_path)).or_insert_with(|| bound(objects.get(set)?, member_path, variables));
        variable.clone().map_or(Setting::Value(value), Setting::Variable)
    }
}

/// The variable that a set of bindings binds to a member.
fn bound(set: &Record, member_path: &str, variables: &[Option<Arc<Variable>>]) -> Option<Arc<Variable>> {
    let is_bound = |binding: &&Record| match binding.get("memberPath") {
        Some(Value::String(Some(path))) => path.eq_ignore_ascii_case(member_path),
        _ => false,
    };
    let binding = set.list::<Record>("bindings").ok()?.iter().find(is_bound)?;
    // Binding type 1 reads a character property, which the game sets
    if number(binding.get("bindingType"), 0.0) != 0.0 {
        return None;
    }
    let index = usize::try_from(number(binding.get("variableIndex"), -1.0) as i32).ok()?;
    variables.get(index)?.clone()
}

fn pointer(object: &Record, field: &str) -> Option<ObjectId> {
    match object.get(field) {
        Some(Value::Pointer(pointer)) => *pointer,
        _ => None,
    }
}

/// The pointers of an array, null ones included.
fn pointers(object: &Record, field: &str) -> Vec<Option<ObjectId>> {
    let pointer = |value: &Value| match value {
        Value::Pointer(pointer) => *pointer,
        _ => None,
    };
    object.list::<Value>(field).map(|values| values.iter().map(pointer).collect()).unwrap_or_default()
}

fn text(object: &Record, field: &str) -> Option<Arc<str>> {
    match object.get(field) {
        Some(Value::String(text)) => text.clone(),
        _ => None,
    }
}

/// A number or enum value. The C# program calculates with all of them as floats.
fn number(value: Option<&Value>, fallback: f32) -> f32 {
    match value {
        Some(Value::Float(value)) => *value,
        Some(Value::Int(value)) => *value as f32,
        Some(Value::UInt(value)) => *value as f32,
        _ => fallback,
    }
}

/// In the order .NET sorts texts. Equal ones stay as they are.
fn sorted(mut variables: Vec<(Arc<str>, f32)>) -> Vec<(Arc<str>, f32)> {
    static COLLATOR: LazyLock<CollatorBorrowed<'static>> = LazyLock::new(|| {
        Collator::try_new(Default::default(), Default::default()).expect("the root collation is compiled in")
    });
    variables.sort_by(|(a, _), (b, _)| COLLATOR.compare(a, b));
    variables
}

/// A name in the form in which .NET compares names that may differ in case (OrdinalIgnoreCase).
fn ignoring_case(name: &str) -> String {
    name.chars().map(to_upper).collect()
}

/// Whether a name starts with a prefix and a character after it.
fn starts_with_ignoring_case(name: &str, prefix: &str, then: char) -> bool {
    let mut name = name.chars().map(to_upper);
    prefix.chars().chain([then]).all(|c| name.next() == Some(to_upper(c)))
}

/// Each character on its own: 'ß' has no upper case of one character.
fn to_upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        // .NET doesn't take 'ı' for an 'I' or 'ſ' for an 'S'
        (Some(upper), None) if !matches!(c, 'ı' | 'ſ') => upper,
        _ => c,
    }
}
