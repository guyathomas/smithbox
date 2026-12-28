// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ChangeLuaBattle = { stamp: number, viewport: ViewportId | null, action: LuaBattleAction, };

export type LuaActReport = { id: number, function: string | null, line: number, percent: number, weight: number, steps: Array<LuaBattleStep>, subgoals: Array<string>, cooldowns: Array<string>, };

export type LuaBattleAction = { "kind": "Table", name: string, } | { "kind": "ResetInputs" } | { "kind": "Position", distance: number, bearing: number, } | { "kind": "ResetPositions" } | { "kind": "Npc", row: number | null, } | { "kind": "Think", row: number | null, } | { "kind": "Character", name: string | null, } | { "kind": "Target", name: string | null, } | { "kind": "Number", key: string, value: number, } | { "kind": "Boolean", key: string, value: boolean, } | { "kind": "Choice", key: string, value: string | null, } | { "kind": "Run", playing: boolean, } | { "kind": "Play", act: number, } | { "kind": "Fire", interrupt: string, effect: number | null, } | { "kind": "ClearInterrupts" } | { "kind": "ClearLog" } | { "kind": "Show", line: number, } | { "kind": "Frame" } | { "kind": "Walk", active: boolean, } | { "kind": "Capture", active: boolean, };

export type LuaBattleChoices = { stamp: number, kind: LuaBattlePicker, filter: string, limit: boolean, offset: number, };

export type LuaBattleNote = { line: number, message: string, };

export type LuaBattleOption = { uses_goal: boolean, row: number | null, character: string | null, text: string, };

export type LuaBattleOptions = { total: number, items: Array<LuaBattleOption>, };

export type LuaBattlePicker = "Character" | "Npc" | "Think";

export type LuaBattleState = { stamp: number, stale: boolean, loading: boolean, script: number | null, name: string, character: string | null, why: string | null, goal: LuaGoalReport | null, cast: LuaCastReport, running: boolean, selected: number | null, current: [number, number] | null, recent: Array<number>, history: Array<LuaInterruptHistory>, role: number | null, changes_in: number | null, status: string | null, problem: string | null, walk: LuaWalkReport | null, now: number, time: LuaTimeReport, };

export type LuaBattleStep = { line: number, goal: string, text: string, playable: boolean, };

export type LuaCastReport = { actor: string | null, target: string | null, actor_alias: string, target_alias: string, has_npc: boolean, has_think: boolean, npc: LuaNpcReport | null, think: [number, string] | null, automatic: boolean, loaded: boolean, animations: boolean, target_loaded: boolean, distance: number, bearing: number, step: LuaBattleStep | null, turning: [number, string] | null, skipped: Array<[string, string]>, };

export type LuaGoalReport = { name: string, table: string, tables: Array<string>, kind: string | null, activate: number, inputs: Array<LuaInputReport>, notes: Array<LuaBattleNote>, last_weight: number, acts: Array<LuaActReport>, interrupts: LuaInterruptOptions | null, };

export type LuaInputReport = { key: string, label: string, line: number, detail: string, live: boolean, from_npc: boolean, value: LuaSituationValue, };

export type LuaInterruptEffect = { line: number, id: number, name: string, target: string | null, reacts: boolean, };

export type LuaInterruptHistory = { at: number, kind: string, effect: number | null, by: string, handled: boolean, replans: boolean, calls: Array<string>, steps: Array<LuaBattleStep>, notes: Array<LuaBattleNote>, };

export type LuaInterruptOptions = { line: number, kinds: Array<[string, number]>, effects: Array<LuaInterruptEffect>, };

export type LuaLogCategory = "Event" | "Effect" | "Bullet" | "SpEffect" | "Problem";

export type LuaNpcReport = { row: number, label: string, model: string | null, model_alias: string | null, animations: string | null, textures: string | null, masks: Array<number> | null, offsets: Array<[number, string]>, variation: number | null, turn: number | null, radius: number | null, resident: Array<string>, };

export type LuaSituationValue = { "kind": "Boolean", value: boolean, } | { "kind": "Number", value: number, } | { "kind": "Choice", value: string | null, choices: Array<string>, };

export type LuaTimeClip = { name: string, time: number, duration: number, source: string | null, imported: string | null, fired: number, events: Array<LuaTimeEvent>, };

export type LuaTimeEvent = { name: string, start: number, end: number | null, summary: string, };

export type LuaTimeLog = { scene: number, animation: string, time: number, kind: LuaLogCategory, name: string, detail: string, };

export type LuaTimeReport = { available: boolean, effects: boolean, problem: string | null, current: LuaTimeClip | null, log_revision: number, active: Array<string>, bullets: number, running: number, };

export type LuaWalkReport = { captured: boolean, guard: boolean, effects: Array<number>, last: [string, number] | null, };

export type SyncLuaBattle = { viewport: ViewportId | null, reload: boolean, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'lua/viewport/open': 'task',
  'lua/battle/sync': 'task',
  'lua/battle/state': 'query',
  'lua/battle/log': 'query',
  'lua/battle/choices': 'query',
  'lua/battle/do': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'lua/battle/state': { args: null; result: LuaBattleState }
    'lua/battle/log': { args: number; result: Array<LuaTimeLog> }
    'lua/battle/choices': { args: LuaBattleChoices; result: LuaBattleOptions }
    'lua/battle/do': { args: ChangeLuaBattle; result: number }
  }
  interface ProjectTasks {
    'lua/viewport/open': { args: null; result: ViewportId }
    'lua/battle/sync': { args: SyncLuaBattle; result: number }
  }
}
