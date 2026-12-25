/** The keys for what can be chosen. Those of scopes have a tooltip under the same name with `_TT`. */
import { t } from '$lib/kit'
import type {
  ModelComparison,
  ModelFieldKind,
  ModelFoundKind,
  ModelMassEditAction,
  ModelScope,
  ModelStepOperator,
} from '../../../bindings/ed-model/search_massedit'
import type { ModelList } from '../../../bindings/ed-model/ui_lists'

export const optionsOf = (names: Record<string, string>) =>
  Object.entries(names).map(([value, key]) => ({ value, label: t(key) }))

/** With their tooltips. Some are signs, which need no translation. */
const comparisons: Record<ModelComparison, [label: string, tip: string]> = {
  Contains: ['MODEL_SearchTool_Comparison_Contains', 'MODEL_SearchTool_Comparison_Contains_TT'],
  Equals: ['=', 'MODEL_SearchTool_Comparison_Equals_TT'],
  NotEquals: ['!=', 'MODEL_SearchTool_Comparison_Not_Equals_TT'],
  Less: ['<', 'MODEL_SearchTool_Comparison_Number_TT'],
  LessOrEqual: ['<=', 'MODEL_SearchTool_Comparison_Number_TT'],
  Greater: ['>', 'MODEL_SearchTool_Comparison_Number_TT'],
  GreaterOrEqual: ['>=', 'MODEL_SearchTool_Comparison_Number_TT'],
  Between: ['MODEL_SearchTool_Comparison_Between', 'MODEL_SearchTool_Comparison_Between_TT'],
}

const operators: Record<ModelStepOperator, [label: string, tip: string]> = {
  Set: ['MODEL_MassEditTool_Operator_Set', 'MODEL_MassEditTool_Operator_Set_TT'],
  Add: ['+', 'MODEL_MassEditTool_Operator_Add_TT'],
  Subtract: ['-', 'MODEL_MassEditTool_Operator_Subtract_TT'],
  MultiplyBy: ['*', 'MODEL_MassEditTool_Operator_Multiply_TT'],
  DivideBy: ['/', 'MODEL_MassEditTool_Operator_Divide_TT'],
  AtLeast: ['MODEL_MassEditTool_Operator_At_Least', 'MODEL_MassEditTool_Operator_At_Least_TT'],
  AtMost: ['MODEL_MassEditTool_Operator_At_Most', 'MODEL_MassEditTool_Operator_At_Most_TT'],
  Toggle: ['MODEL_MassEditTool_Operator_Toggle', 'MODEL_MassEditTool_Operator_Toggle_TT'],
  Replace: ['MODEL_MassEditTool_Operator_Replace', 'MODEL_MassEditTool_Operator_Replace_TT'],
}

const named = (label: string) => (label.startsWith('MODEL_') ? t(label) : label)

export const comparisonOptions = () =>
  Object.entries(comparisons).map(([value, [label]]) => ({ value, label: named(label) }))
export const comparisonTip = (comparison: ModelComparison) => t(comparisons[comparison][1])

export const operatorOptions = (of: ModelStepOperator[]) =>
  of.map((value) => ({ value, label: named(operators[value][0]) }))
export const operatorTip = (operator: ModelStepOperator) => t(operators[operator][1])

/** What a local search can be about. */
export const searchScopes = {
  CurrentModel: 'MODEL_SearchTool_Scope_Current',
  CurrentFile: 'MODEL_SearchTool_Scope_All',
} satisfies Partial<Record<ModelScope, string>>
export type SearchScope = keyof typeof searchScopes

/** From the smallest to the largest. */
export const scopes: Record<ModelScope, string> = {
  SelectedObjects: 'MODEL_MassEditTool_Scope_Selected',
  CurrentModel: 'MODEL_MassEditTool_Scope_Current_Model',
  CurrentFile: 'MODEL_MassEditTool_Scope_Current_File',
  AllModels: 'MODEL_MassEditTool_Scope_All_Models',
}

export const kinds: Record<ModelFoundKind, string> = {
  Header: 'MODEL_SearchTool_Kind_Header',
  Dummy: 'MODEL_SearchTool_Kind_Dummy',
  Material: 'MODEL_SearchTool_Kind_Material',
  Node: 'MODEL_SearchTool_Kind_Node',
  Mesh: 'MODEL_SearchTool_Kind_Mesh',
}

/** Those that are searched. Collisions are no models. */
export const lists: Partial<Record<ModelList, string>> = {
  characters: 'MODEL_ENUM_ModelListType_Characters',
  assets: 'MODEL_ENUM_ModelListType_Assets',
  parts: 'MODEL_ENUM_ModelListType_Parts',
  mapPieces: 'MODEL_ENUM_ModelListType_MapPieces',
}

export const actions: Record<ModelMassEditAction, string> = {
  Edit: 'MODEL_MassEditTool_Action_Edit',
  Delete: 'MODEL_MassEditTool_Action_Delete',
}

export const valueHints: Record<ModelFieldKind, string> = {
  Number: 'MODEL_MassEditTool_Value_Hint',
  Text: 'MODEL_MassEditTool_Value_Hint',
  Enum: 'MODEL_MassEditTool_Value_Hint',
  Bool: 'MODEL_MassEditTool_Value_Bool_Hint',
  Vector: 'MODEL_MassEditTool_Value_Vector_Hint',
  Colour: 'MODEL_MassEditTool_Value_Colour_Hint',
}
