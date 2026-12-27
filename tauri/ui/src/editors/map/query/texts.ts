/** The keys for what can be chosen. Those of scopes have a tooltip under the same name with `_TT`. */
import { t } from '$lib/kit'
import type {
  MapComparison,
  MapFieldKind,
  MapMassEditAction,
  MapQueryCategory,
  MapQueryScope,
  MapStepOperator,
} from '../../../bindings/ed-maptools/query'

export const optionsOf = (names: Record<string, string>) =>
  Object.entries(names).map(([value, key]) => ({ value, label: t(key) }))

/** With their tooltips. Some are signs, which need no translation. */
const comparisons: Record<MapComparison, [label: string, tip: string]> = {
  Contains: ['MAP_SearchTool_Comparison_Contains', 'MAP_SearchTool_Comparison_Contains_TT'],
  Equals: ['=', 'MAP_SearchTool_Comparison_Equals_TT'],
  NotEquals: ['!=', 'MAP_SearchTool_Comparison_Not_Equals_TT'],
  Less: ['<', 'MAP_SearchTool_Comparison_Less_TT'],
  LessOrEqual: ['<=', 'MAP_SearchTool_Comparison_Less_Or_Equal_TT'],
  Greater: ['>', 'MAP_SearchTool_Comparison_Greater_TT'],
  GreaterOrEqual: ['>=', 'MAP_SearchTool_Comparison_Greater_Or_Equal_TT'],
  Between: ['MAP_SearchTool_Comparison_Between', 'MAP_SearchTool_Comparison_Between_TT'],
}
export const comparisonOptions = () =>
  Object.entries(comparisons).map(([value, [label]]) => ({
    value,
    label: label.startsWith('MAP_') ? t(label) : label,
  }))
export const comparisonTip = (comparison: MapComparison) => t(comparisons[comparison][1])

const operators: Record<MapStepOperator, string> = {
  Set: 'MAP_MassEditTool_Operator_Set',
  Add: 'MAP_MassEditTool_Operator_Add',
  Subtract: 'MAP_MassEditTool_Operator_Subtract',
  MultiplyBy: 'MAP_MassEditTool_Operator_Multiply',
  DivideBy: 'MAP_MassEditTool_Operator_Divide',
  AtLeast: 'MAP_MassEditTool_Operator_At_Least',
  AtMost: 'MAP_MassEditTool_Operator_At_Most',
  SetRandom: 'MAP_MassEditTool_Operator_Set_Random',
  AddRandom: 'MAP_MassEditTool_Operator_Add_Random',
  Toggle: 'MAP_MassEditTool_Operator_Toggle',
  Prefix: 'MAP_MassEditTool_Operator_Prefix',
  Suffix: 'MAP_MassEditTool_Operator_Suffix',
  Replace: 'MAP_MassEditTool_Operator_Replace',
}
export const operatorOptions = (of: MapStepOperator[]) => of.map((value) => ({ value, label: t(operators[value]) }))
export const operatorTip = (operator: MapStepOperator) => t(`${operators[operator]}_TT`)

/** What a local search can be about. */
export const searchScopes = {
  SelectedMap: 'MAP_SearchTool_Scope_Selected_Map',
  LoadedMaps: 'MAP_SearchTool_Scope_Loaded_Maps',
}

/** From the smallest to the largest. */
export const scopes: Record<MapQueryScope, string> = {
  SelectedObjects: 'MAP_MassEditTool_Scope_Selected_Objects',
  ...searchScopes,
  AllMaps: 'MAP_MassEditTool_Scope_All_Maps',
}

export const categories: Record<MapQueryCategory, string> = {
  All: 'MAP_SearchTool_Category_All',
  Parts: 'MAP_SearchTool_Category_Parts',
  Regions: 'MAP_SearchTool_Category_Regions',
  Events: 'MAP_SearchTool_Category_Events',
}

export const actions: Record<MapMassEditAction, string> = {
  Edit: 'MAP_MassEditTool_Action_Edit',
  Delete: 'MAP_MassEditTool_Action_Delete',
}

/** What the inputs for the value of a step are called, and what they take. */
export function valueTexts({ operator }: { operator: MapStepOperator }, kind: MapFieldKind) {
  if (operator === 'Replace')
    return {
      labels: ['MAP_MassEditTool_Step_Find_Hint', 'MAP_MassEditTool_Step_Replace_Hint'],
      tip: 'MAP_MassEditTool_Step_Replace_TT',
    }
  if (operator === 'SetRandom' || operator === 'AddRandom')
    return {
      labels: ['MAP_SearchTool_Value_Low_Hint', 'MAP_SearchTool_Value_High_Hint'],
      tip: 'MAP_MassEditTool_Step_Random_TT',
    }
  const isFactor = operator === 'MultiplyBy' || operator === 'DivideBy'
  return {
    labels: [isFactor ? 'MAP_MassEditTool_Step_Factor_Hint' : 'MAP_MassEditTool_Step_Value_Hint'],
    tip: kind === 'Vector' ? 'MAP_MassEditTool_Step_Vector_TT' : 'MAP_MassEditTool_Step_Value_TT',
  }
}
