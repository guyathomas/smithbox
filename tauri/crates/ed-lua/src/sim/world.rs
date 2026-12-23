//! What a script asks of the game: about where the characters stand, and about the character itself.

use sb_lua::lua_lang::{ExprId, LuaCall};

use super::code::Code;

/// Where the AI's character (TARGET_SELF) and its target (TARGET_ENE_0) stand, for the facing and distance checks (`ILuaScene`
/// in the C#). Angles are on the ground, in degrees, counter-clockwise (to the left) from the front, in -180..180.
pub trait LuaScene {
    /// Distance on the ground between the two
    fn distance(&self) -> f64;

    /// Where the target is, seen from the character's front
    fn target_angle_from_self(&self) -> f64;

    /// Where the character is, seen from the target's front
    fn self_angle_from_target(&self) -> f64;
}

/// What is known about the character, for the calls a battle goal asks of the game about itself (`ILuaNpc` in the C#): from its
/// param rows (`LuaNpc`), its TAE, and what the target does.
pub trait LuaNpcState {
    /// The map capsule radius (NpcParam hitRadius), or `None` without one
    fn map_hit_radius(&self) -> Option<f64>;

    /// Whether a SpEffect is on the character: resident (NpcParam spEffectID0..), or put on by its TAE
    fn has_sp_effect(&self, id: i32) -> bool;

    /// A field of the NpcThinkParam row, or `None` without the row or the field
    fn think_param(&self, field: &str) -> Option<f64>;

    /// Whether a SpEffect is on the target now (the player in First Person Mode put it on)
    fn target_has_sp_effect(&self, id: i32) -> bool;

    /// Whether the target guards now (First Person Mode), or `None` when that is the user's to set
    fn is_target_guarding(&self) -> Option<bool>;

    /// The character's role in its team now (ROLE_TYPE_: -1 none, 0 attacker, 1 surrounder, 2 spectator), which
    /// ai:GetTeamOrder(ORDER_TYPE_Role) gives; `None` when that is the user's to set
    fn team_role(&self) -> Option<f64>;
}

/// Who answers a script's questions now. What nobody answers is the user's to set (`LuaSituation::inputs`).
#[derive(Clone, Copy, Default)]
pub struct LuaWorld<'a> {
    pub scene: Option<&'a dyn LuaScene>,
    pub npc: Option<&'a dyn LuaNpcState>,
}

/// An answer to a question.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LuaAnswer {
    Bool(bool),
    Number(f64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Who {
    Character,
    Target,
}

pub(super) fn who(code: Code, expr: ExprId) -> Option<Who> {
    match code.name(expr)? {
        "TARGET_SELF" => Some(Who::Character),
        "TARGET_ENE_0" => Some(Who::Target),
        _ => None,
    }
}

const THINK_PARAM_PREFIX: &str = "AI_EXCEL_THINK_PARAM_TYPE__";

/// A question about the character itself or what its target does, as `is_npc_query` describes them.
#[derive(Clone, Copy)]
enum NpcQuery<'a> {
    MapHitRadius,
    HasSpEffect(Who, ExprId),
    IsTargetGuarding,
    TeamRole,
    ThinkParam(&'a str),
}

fn npc_query<'a>(code: Code<'a>, call: &'a LuaCall) -> Option<NpcQuery<'a>> {
    let method = call.method.as_deref()?;
    match (method, call.arguments.as_slice()) {
        ("GetMapHitRadius", &[target]) if who(code, target) == Some(Who::Character) => Some(NpcQuery::MapHitRadius),
        ("HasSpecialEffectId", &[target, id]) => Some(NpcQuery::HasSpEffect(who(code, target)?, id)),
        ("IsTargetGuard", &[target]) if who(code, target) == Some(Who::Target) => Some(NpcQuery::IsTargetGuarding),
        ("GetTeamOrder", &[order]) if code.is_name(order, "ORDER_TYPE_Role") => Some(NpcQuery::TeamRole),
        ("GetExcelParam", &[field]) => Some(NpcQuery::ThinkParam(code.name(field)?.strip_prefix(THINK_PARAM_PREFIX)?)),
        _ => None,
    }
}

/// Whether a call asks about the character itself, which its param rows can answer: ai:GetMapHitRadius(TARGET_SELF),
/// ai:HasSpecialEffectId(TARGET_SELF, id) and ai:GetExcelParam(AI_EXCEL_THINK_PARAM_TYPE__field); or about what the
/// target does, which First Person Mode answers: ai:HasSpecialEffectId(TARGET_ENE_0, id), ai:IsTargetGuard(TARGET_ENE_0);
/// or its team role, which the simulation's Team role setting answers: ai:GetTeamOrder(ORDER_TYPE_Role)
pub(super) fn is_npc_query(code: Code, call: &LuaCall) -> bool {
    npc_query(code, call).is_some()
}

/// The answer to such a question, or `None` when there is none: true for a SpEffect that is on (any other is the user's to
/// set, as events and the TAE give them)
pub(super) fn npc_value(
    npc: &dyn LuaNpcState,
    code: Code,
    call: &LuaCall,
    constant: impl Fn(&str) -> Option<f64>,
) -> Option<LuaAnswer> {
    match npc_query(code, call)? {
        NpcQuery::MapHitRadius => npc.map_hit_radius().map(LuaAnswer::Number),
        NpcQuery::HasSpEffect(target, id) => {
            let id = code.number(id).or_else(|| constant(code.name(id)?))? as i32;
            let is_on = match target {
                Who::Character => npc.has_sp_effect(id),
                Who::Target => npc.target_has_sp_effect(id),
            };
            is_on.then_some(LuaAnswer::Bool(true))
        }
        NpcQuery::IsTargetGuarding => npc.is_target_guarding().map(LuaAnswer::Bool),
        NpcQuery::TeamRole => npc.team_role().map(LuaAnswer::Number),
        NpcQuery::ThinkParam(field) => npc.think_param(field).map(LuaAnswer::Number),
    }
}

/// Whether a call asks where the character and its target stand, between the two of them:
/// ai:GetDist(TARGET_ENE_0); ai:IsInsideTarget(TARGET_ENE_0, dir, angle);
/// ai:IsInsideTargetCustom(from, to, dir, angle, verticalAngle, range) and ai:IsInsideTargetEx(from, to, dir,
/// angle, range) with from / to TARGET_SELF and TARGET_ENE_0; ai:GetToTargetAngle(TARGET_ENE_0) and
/// ai:GetRelativeAngleFromTarget(TARGET_ENE_0).
pub(super) fn is_scene_query(code: Code, call: &LuaCall) -> bool {
    let a = call.arguments.as_slice();
    let is_between_both = |from, to| matches!((who(code, from), who(code, to)), (Some(from), Some(to)) if from != to);
    match call.method.as_deref() {
        Some(
            "GetDist"
            | "GetDistXZ"
            | "GetOriginDist"
            | "GetDistY"
            | "GetDistYSigned"
            | "GetToTargetAngle"
            | "GetRelativeAngleFromTarget",
        ) => a.len() == 1 && who(code, a[0]) == Some(Who::Target),
        Some("IsInsideTarget") => a.len() >= 3 && who(code, a[0]) == Some(Who::Target) && code.name(a[1]).is_some(),
        Some("IsInsideTargetCustom") => a.len() >= 6 && is_between_both(a[0], a[1]) && code.name(a[2]).is_some(),
        Some("IsInsideTargetEx") => a.len() >= 5 && is_between_both(a[0], a[1]) && code.name(a[2]).is_some(),
        _ => is_navmesh_query(code, call),
    }
}

/// A navmesh line check from a character: ai:IsExistMeshOnLine(who, dir, dist), ai:GetExistMeshOnLineDist(who, dir,
/// dist), ai:GetExistMeshOnLineDistEx(who, dir, dist, …), ai:GetExistMeshOnLineDistSpecifyAngle(who, angle, dist, dirType)
/// and …SpecifyAngleEx(who, angle, dist, dirType, radius, n): is there walkable ground along that line, and how far it runs
pub(super) fn is_navmesh_query(code: Code, call: &LuaCall) -> bool {
    matches!(
        call.method.as_deref(),
        Some(
            "IsExistMeshOnLine"
                | "GetExistMeshOnLineDist"
                | "GetExistMeshOnLineDistEx"
                | "GetExistMeshOnLineDistSpecifyAngle"
                | "GetExistMeshOnLineDistSpecifyAngleEx"
        )
    ) && call.arguments.len() >= 3
        && who(code, call.arguments[0]).is_some()
}

/// The scene's answer to a navmesh query: the viewer's ground is flat and open, so the line is on the mesh all the
/// way: true, or the length asked for (its third argument, as the caller has it). `None` when that length isn't known.
pub(super) fn navmesh_value(
    code: Code,
    call: &LuaCall,
    number: impl FnOnce(ExprId) -> Option<f64>,
) -> Option<LuaAnswer> {
    if !is_navmesh_query(code, call) {
        return None;
    }
    if call.method.as_deref() == Some("IsExistMeshOnLine") {
        return Some(LuaAnswer::Bool(true));
    }
    number(call.arguments[2]).map(LuaAnswer::Number)
}

/// The scene's answer to a scene query, or `None` for one it can't answer. A facing check is true when the other one is
/// within the sector of the given width (degrees) around the direction, from the looker's front, and within the range when
/// there is one (the vertical angle is ignored: the characters are on flat ground). GetToTargetAngle and
/// GetRelativeAngleFromTarget are 0..360, clockwise from the front, as the scripts compare them (>= 90 and <= 270 is
/// behind).
pub(super) fn scene_value(scene: &dyn LuaScene, code: Code, call: &LuaCall) -> Option<LuaAnswer> {
    if !is_scene_query(code, call) {
        return None;
    }
    let a = call.arguments.as_slice();
    let number = |index: usize| code.number(*a.get(index)?);

    if let Some(navmesh) = navmesh_value(code, call, |length| code.number(length)) {
        return Some(navmesh);
    }

    let inside = |is_looker_self: bool, direction: ExprId, width: Option<f64>, range: Option<f64>| {
        let center = middle_of(code.name(direction)?)?;
        let width = width?;
        let bearing = if is_looker_self { scene.target_angle_from_self() } else { scene.self_angle_from_target() };
        let is_inside =
            wrap(bearing - center).abs() <= width / 2.0 && range.is_none_or(|range| scene.distance() <= range);
        Some(LuaAnswer::Bool(is_inside))
    };
    let is_self = |index: usize| a.get(index).is_some_and(|&from| who(code, from) == Some(Who::Character));

    match call.method.as_deref()? {
        // The characters stand on the same flat ground
        "GetDistY" | "GetDistYSigned" => Some(LuaAnswer::Number(0.0)),
        // (AC6 measures between origins, GetOriginDist; on flat ground that and the XZ distance are the distance)
        "GetDist" | "GetDistXZ" | "GetOriginDist" => Some(LuaAnswer::Number(scene.distance())),
        "GetToTargetAngle" => Some(LuaAnswer::Number((360.0 - wrap(scene.target_angle_from_self())) % 360.0)),
        "GetRelativeAngleFromTarget" => Some(LuaAnswer::Number((360.0 - wrap(scene.self_angle_from_target())) % 360.0)),
        "IsInsideTarget" => inside(true, a[1], number(2), None),
        "IsInsideTargetCustom" => inside(is_self(0), a[2], number(3), number(5)),
        "IsInsideTargetEx" => inside(is_self(0), a[2], number(3), number(4)),
        _ => None,
    }
}

/// AI_DIR_TYPE_*: the sector's middle, counter-clockwise from the front (the To* types, from the target's side, aren't
/// answered)
fn middle_of(direction: &str) -> Option<f64> {
    Some(match direction {
        "AI_DIR_TYPE_CENTER" | "AI_DIR_TYPE_F" => 0.0,
        "AI_DIR_TYPE_B" => 180.0,
        "AI_DIR_TYPE_L" => 90.0,
        "AI_DIR_TYPE_R" => -90.0,
        "AI_DIR_TYPE_FL" => 45.0,
        "AI_DIR_TYPE_FR" => -45.0,
        "AI_DIR_TYPE_BL" => 135.0,
        "AI_DIR_TYPE_BR" => -135.0,
        _ => return None,
    })
}

fn wrap(angle: f64) -> f64 {
    let angle = angle % 360.0;
    if angle > 180.0 {
        angle - 360.0
    } else if angle < -180.0 {
        angle + 360.0
    } else {
        angle
    }
}

/// The direct calls `is_scene_query` and `is_npc_query` know
pub(super) fn is_query(code: Code, call: &LuaCall) -> bool {
    is_scene_query(code, call) || is_npc_query(code, call)
}
