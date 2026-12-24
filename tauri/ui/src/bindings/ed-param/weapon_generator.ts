// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { Choice, DocId } from '../contract'

export type ChangeGenerator = { change: GeneratorChange, };

/**
 * What becomes of a row that has the ID of a new one.
 */
export type ExistingRows = "Skip" | "Overwrite";

export type FieldsForGenerator = { param: string, };

/**
 * What was made of the selected rows.
 */
export type GeneratedRows = { added: number, overwritten: number, bases: number, 
/**
 * Null when no texts were wanted.
 */
texts: GeneratedTexts | null, 
/**
 * The rules that couldn't be applied. The other rules were.
 */
failures: Array<RuleFailure>, };

export type GeneratedTexts = { 
/**
 * The param has titles in the primary language.
 */
hasTitles: boolean, added: number, changed: number, };

/**
 * What is left out stays. `infusion`, `rule` and `group` are their ids. New ones go to the end.
 */
export type GeneratorChange = { "kind": "Options" } & GeneratorOptions | { "kind": "AddInfusion" } | { "kind": "Infusion" } & InfusionChange | { "kind": "MoveInfusion", infusion: number, up: boolean, } | { "kind": "RemoveInfusion", infusion: number, } | { "kind": "ClearInfusions" } | { "kind": "AddRule", infusion: number, } | { "kind": "Rule" } & RuleChange | { "kind": "RemoveRule", rule: number, } | { "kind": "AddGroup", rule: number, } | { "kind": "Group" } & GroupChange | { "kind": "RemoveGroup", group: number, };

export type GeneratorGroup = { id: number, key: string, value: string, };

export type GeneratorInfusion = { id: number, enabled: boolean, name: string, offset: number, 
/**
 * Patterns with `{name}` and `{infusion}`.
 */
rowName: string, title: string, rules: Array<GeneratorRule>, };

export type GeneratorOptions = { param?: string, 
/**
 * As it was typed.
 */
idBlock?: string, upgrades?: boolean, existing?: ExistingRows, texts?: boolean, otherTexts?: boolean, overwriteTexts?: boolean, learnStats?: boolean, statFields?: string, groupFields?: string, };

/**
 * What the tool shows for a view. It changes with its `docs`, with the view and with the settings.
 */
export type GeneratorPanel = { 
/**
 * Before that, `param/weapon-generator/load` has to be called.
 */
isLoaded: boolean, 
/**
 * What went wrong with the file of the settings, for the user.
 */
problem: string | null, 
/**
 * The param to add rows to, and whether the project has it.
 */
param: string, hasParam: boolean, idBlock: number, 
/**
 * Also the upgrades of a weapon, 1 to 99 behind it.
 */
upgrades: boolean, existing: ExistingRows, 
/**
 * Whether the param has titles in the primary language. Otherwise no texts can be made.
 */
hasTexts: boolean, texts: boolean, otherTexts: boolean, overwriteTexts: boolean, learnStats: boolean, statFields: string, groupFields: string, infusions: Array<GeneratorInfusion>, 
/**
 * What would be made of the selected rows. Null when the view shows another param.
 */
plan: GeneratorPlan | null, version: number, docs: Array<DocId>, };

export type GeneratorPlan = { 
/**
 * New rows, and rows that are there already.
 */
create: number, existing: number, bases: number, 
/**
 * Selected rows that are no weapons by their ID.
 */
ignored: number, };

export type GeneratorRule = { id: number, enabled: boolean, 
/**
 * Empty when none was chosen yet.
 */
field: string, op: RuleOp, value: string, sources: string, 
/**
 * Empty for a rule with one value.
 */
groupField: string, groups: Array<GeneratorGroup>, round: boolean, 
/**
 * For how many percent of the rows it was learned from it is right.
 */
fit: number | null, 
/**
 * The fields it names that the param doesn't have.
 */
unknown: Array<string>, };

export type GroupChange = { group: number, key?: string, value?: string, };

export type InfusionChange = { infusion: number, enabled?: boolean, name?: string, 
/**
 * As it was typed.
 */
offset?: string, rowName?: string, title?: string, };

/**
 * What was learned. The infusions are in the panel.
 */
export type LearnedRules = { 
/**
 * None when no weapon of the param is infused. Then the settings stay as they were.
 */
infusions: number, rules: number, bases: number, idBlock: number, 
/**
 * Distances between IDs that too few weapons have to be an infusion.
 */
ignored: Array<number>, };

export type OfView = { view: number, };

export type RuleChange = { rule: number, enabled?: boolean, field?: string, op?: RuleOp, value?: string, sources?: string, groupField?: string, round?: boolean, };

export type RuleFailure = { infusion: string, field: string, reason: string, 
/**
 * For how many rows.
 */
rows: number, };

export type RuleOp = "Set" | "Add" | "Multiply" | "ScaleFrom";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/weapon-generator/load': 'task',
  'param/weapon-generator/change': 'task',
  'param/weapon-generator/learn': 'task',
  'param/weapon-generator/panel': 'query',
  'param/weapon-generator/params': 'query',
  'param/weapon-generator/fields': 'query',
  'param/weapon-generator/generate': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/weapon-generator/panel': { args: OfView; result: GeneratorPanel }
    'param/weapon-generator/params': { args: null; result: Array<string> }
    'param/weapon-generator/fields': { args: FieldsForGenerator; result: Array<Choice> }
    'param/weapon-generator/generate': { args: OfView; result: GeneratedRows }
  }
  interface ProjectTasks {
    'param/weapon-generator/load': { args: null; result: null }
    'param/weapon-generator/change': { args: ChangeGenerator; result: null }
    'param/weapon-generator/learn': { args: null; result: LearnedRules }
  }
}
