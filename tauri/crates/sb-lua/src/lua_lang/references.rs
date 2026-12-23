use super::parser::LuaParseResult;
use super::sort::sort_by_key_dotnet;
use super::syntax::{BlockId, LuaCall, LuaExprKind, LuaStatKind, LuaTree, StatId};
use std::collections::{HashMap, HashSet, VecDeque};

/// `LuaAct.MinAnimationId`: smaller numbers in an animation's place are other things.
pub const MIN_ANIMATION_ID: i32 = 100;

/// One place a script uses an ID: the call (method or function name) and its line
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaReferenceUse {
    pub call: String,
    pub line: usize,
}

/// An ID the script uses, with every place it does, in source order
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaReference {
    pub id: i64,
    pub uses: Vec<LuaReferenceUse>,
}

/// The SpEffects and animations a script uses, read from the whole syntax tree (every function, Goal.X = function …
/// included), for the Act Outline's quick links. An argument is read as a number when it is a literal, or a local set once
/// to a literal (in the same function, else in the main chunk).
/// - SpEffects: HasSpecialEffectId(target, id), Add/DeleteObserveSpecialEffectAttribute(target, id),
///   GetSpecialEffectActivateInterruptId(id).
/// - Animations: AddSubGoal / AddTopGoal / AddSubGoal_Front(GOAL_…, life, anim, …) and SetCoolTime(ai, goal, anim, …), when
///   the number looks like an animation ID: candidates, as some goals take other numbers in that place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LuaReferences {
    /// By ID
    pub sp_effects: Vec<LuaReference>,
    /// By ID
    pub animations: Vec<LuaReference>,
}

/// The argument that holds the SpEffect ID of a method
fn sp_effect_argument(method: &str) -> Option<usize> {
    match method {
        "HasSpecialEffectId" | "AddObserveSpecialEffectAttribute" | "DeleteObserveSpecialEffectAttribute" => Some(1),
        "GetSpecialEffectActivateInterruptId" => Some(0),
        _ => None,
    }
}

/// The argument that holds the animation ID of a method
fn animation_argument(method: &str) -> Option<usize> {
    matches!(method, "AddSubGoal" | "AddTopGoal" | "AddSubGoal_Front").then_some(2)
}

/// The argument that holds the animation ID of a global function
fn animation_function_argument(function: &str) -> Option<usize> {
    (function == "SetCoolTime").then_some(2)
}

type Uses = HashMap<i64, Vec<LuaReferenceUse>>;

/// Locals set once to a number and never assigned again: their value, or `None` for a name that isn't one of these
type Constants<'a> = HashMap<&'a str, Option<f64>>;

impl LuaReferences {
    /// The references in a valid parse; empty for an invalid one
    pub fn read(parse: &LuaParseResult) -> Self {
        let Some(tree) = &parse.tree else { return Self::default() };
        let (mut sp_effects, mut animations) = (Uses::new(), Uses::new());

        // Each function body is read on its own, so its locals are its own; the main chunk's constants are the fallback
        let main = tree.main();
        let chunk_constants = constants(tree, &tree[main].stats);
        let mut pending = VecDeque::from([main]);
        while let Some(body) = pending.pop_front() {
            let statements = statements(tree, body, &mut pending);
            let own_constants = if body == main { None } else { Some(constants(tree, &statements)) };

            let number = |call: &LuaCall, argument: usize| {
                let expr = *call.arguments.get(argument)?;
                tree.as_number(expr).or_else(|| {
                    let name = tree.name(expr)?;
                    let own = own_constants.as_ref().and_then(|constants| constants.get(name));
                    *own.or_else(|| chunk_constants.get(name))?
                })
            };

            for call in statements.iter().flat_map(|&stat| tree.calls(stat)) {
                let line = parse.tokens.get(tree[call].first).map_or(0, |token| token.line);
                let Some(c) = tree.call(call) else { continue };

                // Functions passed as arguments (callbacks) are read as bodies of their own
                pending.extend(c.arguments.iter().filter_map(|&a| tree.function(a)).map(|function| function.body));

                let add = |into: &mut Uses, id: f64, call: &str| {
                    into.entry(id as i64).or_default().push(LuaReferenceUse { call: call.into(), line });
                };
                if let Some(method) = &c.method {
                    let sp_effect = sp_effect_argument(method).and_then(|argument| number(c, argument));
                    if let Some(id) = sp_effect.filter(|&id| is_id(id) && id > 0.0) {
                        add(&mut sp_effects, id, method);
                        continue;
                    }
                    let animation = animation_argument(method).and_then(|argument| number(c, argument));
                    if let Some(id) = animation.filter(|&id| is_animation_id(id)) {
                        // The goal a sub-goal call adds (GOAL_COMMON_Attack), shown as where the animation is used
                        let goal = c.arguments.first().and_then(|&goal| tree.name(goal));
                        add(&mut animations, id, goal.unwrap_or(method));
                    }
                } else if let Some(name) = tree.name(c.callee) {
                    let animation = animation_function_argument(name).and_then(|argument| number(c, argument));
                    if let Some(id) = animation.filter(|&id| is_animation_id(id)) {
                        add(&mut animations, id, name);
                    }
                }
            }
        }

        Self { sp_effects: by_id(sp_effects), animations: by_id(animations) }
    }
}

/// Each use in line order (bodies are read breadth first)
fn by_id(uses: Uses) -> Vec<LuaReference> {
    let mut list: Vec<_> = uses.into_iter().map(|(id, uses)| LuaReference { id, uses }).collect();
    list.sort_unstable_by_key(|reference| reference.id);
    for reference in &mut list {
        sort_by_key_dotnet(&mut reference.uses, |usage| usage.line);
    }
    list
}

fn is_id(v: f64) -> bool {
    v == v.floor() && v < i32::MAX.into()
}

fn is_animation_id(v: f64) -> bool {
    v == v.floor() && v >= MIN_ANIMATION_ID.into() && v < 1_000_000.0
}

/// A body's statements, depth first, without going into the functions it defines: those (function X … end, and function
/// values assigned or declared local) are queued as bodies of their own
fn statements(tree: &LuaTree, body: BlockId, functions: &mut VecDeque<BlockId>) -> Vec<StatId> {
    let mut list = Vec::new();
    let mut pending: Vec<StatId> = tree[body].stats.iter().rev().copied().collect();
    while let Some(stat) = pending.pop() {
        list.push(stat);
        match &tree[stat].kind {
            LuaStatKind::Assign { values, .. } | LuaStatKind::Local { values, .. } => {
                functions.extend(values.iter().filter_map(|&value| tree.function(value)).map(|function| function.body));
            }
            LuaStatKind::Function { .. } => functions.extend(tree.child_blocks(stat)),
            _ => {
                for block in tree.child_blocks(stat).into_iter().rev() {
                    pending.extend(tree[block].stats.iter().rev());
                }
            }
        }
    }
    list
}

/// Locals set once to a number and never assigned again (local anim = 3000): their value. A name declared twice has none,
/// so it isn't read as either value.
fn constants<'a>(tree: &'a LuaTree, statements: &[StatId]) -> Constants<'a> {
    let kinds = || statements.iter().map(|&stat| &tree[stat].kind);
    let assigned: HashSet<&str> = kinds()
        .filter_map(|kind| match kind {
            LuaStatKind::Assign { targets, .. } => Some(targets),
            _ => None,
        })
        .flatten()
        .filter_map(|&target| match &tree[target].kind {
            LuaExprKind::Name(name) => Some(name.as_str()),
            _ => None,
        })
        .collect();

    let mut constants = Constants::new();
    for kind in kinds() {
        let LuaStatKind::Local { names, values } = kind else { continue };
        for (i, name) in names.iter().enumerate() {
            let value = values.get(i).filter(|_| !assigned.contains(name.as_str())).and_then(|&v| tree.as_number(v));
            constants.entry(name).and_modify(|value| *value = None).or_insert(value);
        }
    }
    constants
}
